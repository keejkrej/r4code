use super::*;
use crate::controlplane::crypto::b64url_encode;
use crate::controlplane::{DeviceIdentity, Jwk, Jwks, JwksCache};
use crate::orchestration::command::{
    COMMAND_MESSAGE_DISPATCH, COMMAND_THREAD_CREATE, Command, CommandPayload, CreateThread,
    DISPATCH_DEFER_START, DispatchMessage, DispatchMode,
};
use crate::orchestration::types::ModelSelection;
use serde_json::json;
use std::io::{BufRead, BufReader, Read, Write};
use std::net::TcpListener;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

struct TestAuthFixture {
    signer: DeviceIdentity,
    kid: String,
    jwks: Jwks,
    issuer: String,
    device_id: String,
    now: i64,
}

impl TestAuthFixture {
    fn new() -> Self {
        let signer = DeviceIdentity::from_seed([7u8; 32]);
        let kid = "kid_test_1".to_string();
        let jwks = Jwks {
            keys: vec![Jwk {
                kty: Some("OKP".to_string()),
                crv: Some("Ed25519".to_string()),
                x: Some(signer.public_key_base64url()),
                kid: Some(kid.clone()),
                alg: Some("EdDSA".to_string()),
                use_: Some("sig".to_string()),
            }],
        };
        Self {
            signer,
            kid,
            jwks,
            issuer: "https://cp.test".to_string(),
            device_id: "dev_loopback_1".to_string(),
            now: 1_800_000_000,
        }
    }

    fn mint_token(&self, scope: &str, exp_offset: i64, epoch: i64) -> String {
        let header = json!({
            "alg": "EdDSA",
            "typ": "JWT",
            "kid": self.kid,
        });
        let claims = json!({
            "iss": self.issuer,
            "sub": "usr_test",
            "aud": self.device_id,
            "iat": self.now - 10,
            "nbf": self.now - 10,
            "exp": self.now + exp_offset,
            "jti": "ctk_loopback",
            "scope": scope,
            "t3cp_epoch": epoch,
            "t3cp_ver": 1,
        });
        let h = b64url_encode(header.to_string().as_bytes());
        let p = b64url_encode(claims.to_string().as_bytes());
        let sig = self.signer.sign_base64url(format!("{h}.{p}").as_bytes());
        format!("{h}.{p}.{sig}")
    }

    fn authorizer(&self) -> Arc<DeviceAuthorizer> {
        let jwks = self.jwks.clone();
        let cache = JwksCache::new("https://cp.test/.well-known/jwks.json", move |_: &str| {
            Ok(jwks.clone())
        });
        let now = self.now;
        Arc::new(
            DeviceAuthorizer::new(self.issuer.clone(), self.device_id.clone(), 1, cache)
                .with_clock(move || now),
        )
    }
}

#[test]
fn loopback_daemon_auth_gating_and_orchestrator_rpc() {
    let fixture = TestAuthFixture::new();
    let authorizer = fixture.authorizer();
    let orchestrator = Arc::new(Orchestrator::new_in_memory());
    let executor = Arc::new(Executor::new(Arc::clone(&orchestrator)));

    let daemon = DeviceDaemon::start_with_authorizer(
        "127.0.0.1:0",
        Arc::clone(&authorizer),
        Arc::clone(&orchestrator),
        executor,
    )
    .expect("start loopback daemon");

    let base_url = daemon.base_url().expect("base url");
    assert!(matches!(daemon.status(), DaemonStatus::Running { .. }));

    // 1. Unauthenticated caller -> 401 invalid_token
    let unauth_client = RemoteEnvironmentClient::new(&base_url, "");
    let err = unauth_client.health().unwrap_err();
    assert!(
        matches!(err, DaemonError::Unauthorized { status: 401, ref error, .. } if error == "invalid_token"),
        "expected 401 invalid_token, got {err:?}"
    );
    let err = unauth_client.list_threads().unwrap_err();
    assert!(matches!(err, DaemonError::Unauthorized { status: 401, .. }));

    // 2. Expired token -> 401 token_expired
    let expired_token = fixture.mint_token("orchestration:read", -100, 1);
    let expired_client = RemoteEnvironmentClient::new(&base_url, expired_token);
    let err = expired_client.health().unwrap_err();
    assert!(
        matches!(err, DaemonError::Unauthorized { status: 401, ref error, .. } if error == "token_expired"),
        "expected 401 token_expired, got {err:?}"
    );

    // 3. Read-only token -> /health & list_threads succeed, dispatch rejected with 403 insufficient_scope
    let read_token = fixture.mint_token("orchestration:read", 300, 1);
    let client = RemoteEnvironmentClient::new(&base_url, read_token);

    let health = client.health().expect("health with read token");
    assert!(health.ok);
    assert_eq!(health.device_id, fixture.device_id);
    assert_eq!(health.revocation_epoch, 1);
    assert!(client.list_threads().expect("list empty").is_empty());

    let create_cmd = Command {
        command_type: COMMAND_THREAD_CREATE.to_string(),
        command_id: "cmd_create_1".to_string(),
        thread_id: "thread_remote_1".to_string(),
        payload: CommandPayload::CreateThread(CreateThread {
            project_id: "proj_1".to_string(),
            title: "Remote Daemon Thread".to_string(),
            model_selection: ModelSelection {
                instance_id: "claude".to_string(),
                model: "claude-sonnet-4".to_string(),
                ..Default::default()
            },
            ..Default::default()
        }),
    };
    let err = client.dispatch(&create_cmd).unwrap_err();
    assert!(
        matches!(err, DaemonError::Unauthorized { status: 403, ref error, .. } if error == "insufficient_scope"),
        "expected 403 insufficient_scope for write with read token, got {err:?}"
    );

    // 4. Write token -> dispatch thread.create & message.dispatch, then verify snapshot/list/events
    let write_token = fixture.mint_token("orchestration:read orchestration:write", 300, 1);
    client.set_connect_token(write_token);

    let created = client.dispatch(&create_cmd).expect("dispatch thread.create");
    assert_eq!(created.sequence, 1);
    assert_eq!(created.stored_events.len(), 1);

    let msg_cmd = Command {
        command_type: COMMAND_MESSAGE_DISPATCH.to_string(),
        command_id: "cmd_msg_1".to_string(),
        thread_id: "thread_remote_1".to_string(),
        payload: CommandPayload::DispatchMessage(DispatchMessage {
            message_id: "msg_1".to_string(),
            text: "hello over remote rpc".to_string(),
            dispatch_mode: DispatchMode {
                mode_type: DISPATCH_DEFER_START.to_string(),
                ..Default::default()
            },
            ..Default::default()
        }),
    };
    let dispatched = client.dispatch(&msg_cmd).expect("dispatch message");
    assert!(dispatched.sequence > created.sequence);

    let threads = client.list_threads().expect("list threads");
    assert_eq!(threads.len(), 1);
    assert_eq!(threads[0].projection.thread.id, "thread_remote_1");
    assert_eq!(threads[0].projection.thread.title, "Remote Daemon Thread");

    let snap = client.snapshot("thread_remote_1").expect("snapshot");
    assert_eq!(snap.projection.messages.len(), 1);
    assert_eq!(snap.projection.messages[0].text, "hello over remote rpc");

    let events = client
        .events(&RpcEventFilter {
            thread_id: Some("thread_remote_1".to_string()),
            ..Default::default()
        })
        .expect("events");
    assert!(events.len() >= 2);

    // 5. Revoking the device immediately rejects previously valid tokens.
    authorizer.mark_revoked();
    let err = client.health().unwrap_err();
    assert!(
        matches!(err, DaemonError::Unauthorized { status: 401, ref error, .. } if error == "device_revoked"),
        "expected 401 device_revoked, got {err:?}"
    );

    daemon.stop();
    assert_eq!(daemon.status(), DaemonStatus::Stopped);
}

#[test]
fn unpaired_daemon_starts_in_unpaired_status_and_creates_identity() {
    let dir = tempfile::tempdir().expect("tempdir");
    let orchestrator = Arc::new(Orchestrator::new_in_memory());
    let executor = Arc::new(Executor::new(Arc::clone(&orchestrator)));
    let daemon = DeviceDaemon::start(
        DaemonConfig {
            control_plane_url: "https://cp.test".to_string(),
            state_dir: dir.path().to_path_buf(),
            bind_addr: "127.0.0.1:0".to_string(),
        },
        orchestrator,
        executor,
    )
    .expect("start unpaired daemon");

    assert_eq!(daemon.status(), DaemonStatus::Unpaired);
    assert!(daemon.bound_addr().is_none());
    assert!(device_key_path(dir.path()).exists());
}

struct MockControlPlane {
    addr: SocketAddr,
    stop: Arc<AtomicBool>,
    join: Option<std::thread::JoinHandle<()>>,
}

impl MockControlPlane {
    fn start<F>(handler: F) -> Self
    where
        F: Fn(&str, &str, &str) -> (u16, String) + Send + Sync + 'static,
    {
        let listener = TcpListener::bind("127.0.0.1:0").expect("bind mock cp");
        let addr = listener.local_addr().expect("mock cp addr");
        let stop = Arc::new(AtomicBool::new(false));
        let stop_clone = Arc::clone(&stop);
        let handler = Arc::new(handler);

        let join = std::thread::spawn(move || {
            for stream in listener.incoming() {
                if stop_clone.load(Ordering::SeqCst) {
                    break;
                }
                let Ok(mut stream) = stream else { break };
                let _ = stream.set_read_timeout(Some(Duration::from_secs(2)));
                let mut reader = BufReader::new(stream.try_clone().expect("clone stream"));
                let mut req_line = String::new();
                if reader.read_line(&mut req_line).unwrap_or(0) == 0 {
                    continue;
                }
                let parts: Vec<&str> = req_line.split_whitespace().collect();
                if parts.len() < 2 {
                    continue;
                }
                let method = parts[0].to_string();
                let path = parts[1].to_string();
                let mut content_len = 0usize;
                loop {
                    let mut line = String::new();
                    if reader.read_line(&mut line).unwrap_or(0) == 0 {
                        break;
                    }
                    let trimmed = line.trim();
                    if trimmed.is_empty() {
                        break;
                    }
                    if let Some((k, v)) = trimmed.split_once(':')
                        && k.eq_ignore_ascii_case("content-length")
                    {
                        content_len = v.trim().parse().unwrap_or(0);
                    }
                }
                let mut body = vec![0u8; content_len];
                if content_len > 0 {
                    let _ = reader.read_exact(&mut body);
                }
                let body_str = String::from_utf8_lossy(&body).to_string();
                let (status, resp_body) = handler(&method, &path, &body_str);
                let resp = format!(
                    "HTTP/1.1 {status} OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{}",
                    resp_body.len(),
                    resp_body
                );
                let _ = stream.write_all(resp.as_bytes());
                let _ = stream.flush();
            }
        });

        Self {
            addr,
            stop,
            join: Some(join),
        }
    }

    fn base_url(&self) -> String {
        format!("http://{}", self.addr)
    }
}

impl Drop for MockControlPlane {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::SeqCst);
        let _ = std::net::TcpStream::connect_timeout(&self.addr, Duration::from_millis(100));
        if let Some(j) = self.join.take() {
            let _ = j.join();
        }
    }
}

#[test]
fn pairing_and_heartbeat_revocation_flow() {
    let dir = tempfile::tempdir().expect("tempdir");
    let hb_calls = Arc::new(AtomicUsize::new(0));
    let hb_calls_srv = Arc::clone(&hb_calls);
    let last_base = Arc::new(Mutex::new(String::new()));
    let last_base_srv = Arc::clone(&last_base);

    let mock_cp = MockControlPlane::start(move |method, path, _body| {
        let base = last_base_srv.lock().unwrap().clone();
        match (method, path) {
            ("GET", "/.well-known/t3code-control-plane") => (
                200,
                json!({
                    "protocolVersion": 1,
                    "issuer": base,
                    "jwksUri": format!("{base}/.well-known/jwks.json"),
                    "devicePairingEndpoint": format!("{base}/v1/device-pairings"),
                    "clientAuthorizationEndpoint": format!("{base}/v1/client-authorizations"),
                    "clientTokenEndpoint": format!("{base}/v1/client-authorizations/token"),
                    "devicesEndpoint": format!("{base}/v1/devices"),
                    "scopesSupported": ["orchestration:read", "orchestration:write"]
                })
                .to_string(),
            ),
            ("POST", "/v1/device-pairings") => (
                201,
                json!({
                    "pairingId": "pair_1",
                    "code": "BCDFGHJK",
                    "verificationUri": format!("{base}/pair"),
                    "verificationUriComplete": format!("{base}/pair?code=BCDF-GHJK"),
                    "expiresAt": "2099-01-01T00:00:00.000Z",
                    "interval": 1
                })
                .to_string(),
            ),
            ("POST", "/v1/device-pairings/BCDFGHJK/exchange") => (
                200,
                json!({
                    "deviceId": "dev_paired_1",
                    "deviceCredential": "t3cpd_secret_token",
                    "ownerUserId": "usr_owner_1",
                    "issuer": base,
                    "jwksUri": format!("{base}/.well-known/jwks.json"),
                    "revocationEpoch": 1,
                    "heartbeatIntervalSeconds": 1
                })
                .to_string(),
            ),
            ("POST", "/v1/devices/dev_paired_1/heartbeat") => {
                let n = hb_calls_srv.fetch_add(1, Ordering::SeqCst);
                if n == 0 {
                    // First heartbeat bumps epoch to 2
                    (
                        200,
                        json!({
                            "deviceId": "dev_paired_1",
                            "status": "active",
                            "revocationEpoch": 2,
                            "issuer": base,
                            "jwksUri": format!("{base}/.well-known/jwks.json"),
                            "heartbeatIntervalSeconds": 1,
                            "serverTime": "2026-11-28T12:00:00.000Z"
                        })
                        .to_string(),
                    )
                } else {
                    // Second heartbeat revokes the device
                    (
                        403,
                        json!({
                            "error": "device_revoked",
                            "message": "revoked by owner"
                        })
                        .to_string(),
                    )
                }
            }
            _ => (404, json!({"error": "not_found", "message": path}).to_string()),
        }
    });
    *last_base.lock().unwrap() = mock_cp.base_url();

    // 1. Pair device (with zero-delay sleeper so test finishes instantaneously).
    let opts = PairDeviceOptions::new(mock_cp.base_url(), dir.path().to_path_buf(), 7420);
    let pending = start_device_pairing(&opts)
        .expect("start pairing")
        .with_sleeper(|_| {});
    assert_eq!(pending.formatted_code, "BCDF-GHJK");
    let state = pending.complete().expect("complete pairing");
    assert_eq!(state.device_id, "dev_paired_1");
    assert!(device_state_path(dir.path()).exists());

    // 2. Run heartbeat loop against mock control plane: epoch bumps to 2, then 403 revokes & deletes state.
    let authorizer = Arc::new(DeviceAuthorizer::from_device_state(
        &state,
        JwksCache::new("http://unused", |_: &str| Ok(Jwks::default())),
    ));
    let status = Arc::new(RwLock::new(DaemonStatus::Running {
        device_id: state.device_id.clone(),
        bind_addr: "127.0.0.1:7420".to_string(),
    }));
    let mut hb_cfg = HeartbeatConfig::new(
        ControlPlaneClient::new(&mock_cp.base_url()),
        device_state_path(dir.path()),
        state,
        7420,
    );
    hb_cfg.initial_backoff = Duration::from_millis(20);

    let hb = HeartbeatHandle::spawn(hb_cfg, Arc::clone(&authorizer), Arc::clone(&status));

    let deadline = Instant::now() + Duration::from_secs(5);
    loop {
        if *status.read().unwrap() == DaemonStatus::Revoked {
            break;
        }
        assert!(
            Instant::now() < deadline,
            "timed out waiting for heartbeat revocation; calls={}",
            hb_calls.load(Ordering::SeqCst)
        );
        std::thread::sleep(Duration::from_millis(25));
    }

    assert!(authorizer.state().revoked);
    assert_eq!(authorizer.state().revocation_epoch, 2);
    assert!(!device_state_path(dir.path()).exists());
    hb.stop();
}
