use crate::controlplane::{
    Client as ControlPlaneClient, ClientError, ClientInfo, DeviceAuthorizer, DeviceState,
    HEARTBEAT_INTERVAL_SECONDS, HeartbeatRequest, TailscaleInfo,
};
use crate::daemon::DaemonStatus;
use std::path::PathBuf;
use std::sync::{Arc, Condvar, Mutex, RwLock};
use std::thread::{self, JoinHandle};
use std::time::Duration;

const INITIAL_BACKOFF: Duration = Duration::from_secs(2);
const MAX_BACKOFF: Duration = Duration::from_secs(60);

#[derive(Clone)]
pub struct HeartbeatConfig {
    pub client: ControlPlaneClient,
    pub state_path: PathBuf,
    pub initial_state: DeviceState,
    pub port: u16,
    pub tailscale: Option<TailscaleInfo>,
    pub capabilities: Vec<String>,
    pub initial_backoff: Duration,
    pub max_backoff: Duration,
}

impl HeartbeatConfig {
    pub fn new(
        client: ControlPlaneClient,
        state_path: PathBuf,
        initial_state: DeviceState,
        port: u16,
    ) -> Self {
        Self {
            client,
            state_path,
            initial_state,
            port,
            tailscale: None,
            capabilities: vec!["orchestration".to_string()],
            initial_backoff: INITIAL_BACKOFF,
            max_backoff: MAX_BACKOFF,
        }
    }
}

pub struct HeartbeatHandle {
    stop_signal: Arc<(Mutex<bool>, Condvar)>,
    join: Mutex<Option<JoinHandle<()>>>,
}

impl HeartbeatHandle {
    pub fn spawn(
        config: HeartbeatConfig,
        authorizer: Arc<DeviceAuthorizer>,
        status: Arc<RwLock<DaemonStatus>>,
    ) -> Self {
        let stop_signal = Arc::new((Mutex::new(false), Condvar::new()));
        let signal_clone = Arc::clone(&stop_signal);

        let handle = thread::Builder::new()
            .name("r4code-daemon-heartbeat".to_string())
            .spawn(move || {
                run_heartbeat_loop(config, authorizer, status, signal_clone);
            })
            .expect("spawn daemon heartbeat thread");

        Self {
            stop_signal,
            join: Mutex::new(Some(handle)),
        }
    }

    pub fn stop(&self) {
        {
            let (lock, cvar) = &*self.stop_signal;
            let mut stopped = lock.lock().unwrap_or_else(|e| e.into_inner());
            *stopped = true;
            cvar.notify_all();
        }
        if let Some(handle) = self.join.lock().unwrap_or_else(|e| e.into_inner()).take() {
            let _ = handle.join();
        }
    }
}

impl Drop for HeartbeatHandle {
    fn drop(&mut self) {
        self.stop();
    }
}

fn run_heartbeat_loop(
    config: HeartbeatConfig,
    authorizer: Arc<DeviceAuthorizer>,
    status: Arc<RwLock<DaemonStatus>>,
    stop_signal: Arc<(Mutex<bool>, Condvar)>,
) {
    let mut state = config.initial_state.clone();
    let mut backoff = config.initial_backoff.max(Duration::from_millis(10));
    let max_backoff = config.max_backoff.max(backoff);

    let request = HeartbeatRequest {
        tailscale: config.tailscale.clone(),
        port: Some(config.port),
        client: Some(ClientInfo {
            kind: "r4code".to_string(),
            version: env!("CARGO_PKG_VERSION").to_string(),
        }),
        capabilities: if config.capabilities.is_empty() {
            None
        } else {
            Some(config.capabilities.clone())
        },
    };

    loop {
        if is_stopped(&stop_signal) {
            break;
        }

        let wait_duration = match config.client.heartbeat(
            &state.device_id,
            &state.device_credential,
            &request,
        ) {
            Ok(resp) => {
                backoff = config.initial_backoff.max(Duration::from_millis(10));
                authorizer.apply_heartbeat(&resp);

                let next_epoch = state.revocation_epoch.max(resp.revocation_epoch);
                let jwks_changed = state.jwks_uri.as_deref() != Some(resp.jwks_uri.as_str());
                if next_epoch != state.revocation_epoch || jwks_changed {
                    state.revocation_epoch = next_epoch;
                    state.jwks_uri = Some(resp.jwks_uri.clone());
                    let _ = state.save(&config.state_path);
                }

                if resp.status == "revoked" {
                    authorizer.mark_revoked();
                    let _ = DeviceState::delete(&config.state_path);
                    set_status(&status, DaemonStatus::Revoked);
                    break;
                }

                let secs = if resp.heartbeat_interval_seconds == 0 {
                    HEARTBEAT_INTERVAL_SECONDS
                } else {
                    resp.heartbeat_interval_seconds
                };
                Duration::from_secs(secs)
            }
            Err(ClientError::DeviceRevoked(_)) => {
                authorizer.mark_revoked();
                let _ = DeviceState::delete(&config.state_path);
                set_status(&status, DaemonStatus::Revoked);
                break;
            }
            Err(_) => {
                let sleep = backoff;
                backoff = (backoff.saturating_mul(2)).min(max_backoff);
                sleep
            }
        };

        if wait_or_stop(&stop_signal, wait_duration) {
            break;
        }
    }
}

fn is_stopped(stop_signal: &(Mutex<bool>, Condvar)) -> bool {
    let (lock, _) = stop_signal;
    *lock.lock().unwrap_or_else(|e| e.into_inner())
}

fn wait_or_stop(stop_signal: &(Mutex<bool>, Condvar), duration: Duration) -> bool {
    let (lock, cvar) = stop_signal;
    let guard = lock.lock().unwrap_or_else(|e| e.into_inner());
    if *guard {
        return true;
    }
    let (guard, _) = cvar
        .wait_timeout(guard, duration)
        .unwrap_or_else(|e| e.into_inner());
    *guard
}

fn set_status(status: &RwLock<DaemonStatus>, next: DaemonStatus) {
    let mut guard = status.write().unwrap_or_else(|e| e.into_inner());
    *guard = next;
}
