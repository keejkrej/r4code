use crate::controlplane::{Client as ControlPlaneClient, ErrorBody, Scope};
use crate::daemon::{DaemonError, DaemonHealth, RpcCommand, RpcEventFilter};
use crate::orchestration::command::{Command, DispatchResult};
use crate::orchestration::event::StoredEvent;
use crate::orchestration::types::ThreadSnapshot;
use serde::de::DeserializeOwned;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::sync::RwLock;
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::Duration;

/// HTTP/JSON-RPC client for connecting the GUI to a remote paired `DeviceDaemon`.
pub struct RemoteEnvironmentClient {
    base_url: String,
    connect_token: RwLock<String>,
    agent: ureq::Agent,
    next_rpc_id: AtomicU64,
}

impl RemoteEnvironmentClient {
    pub fn new(base_url: impl Into<String>, connect_token: impl Into<String>) -> Self {
        Self {
            base_url: base_url.into().trim_end_matches('/').to_string(),
            connect_token: RwLock::new(connect_token.into()),
            agent: build_agent(Duration::from_secs(15)),
            next_rpc_id: AtomicU64::new(1),
        }
    }

    pub fn with_timeout(mut self, timeout: Duration) -> Self {
        self.agent = build_agent(timeout);
        self
    }

    /// Mints a connect token from the control plane for `device_id` and returns a configured client.
    pub fn from_control_plane(
        cp_client: &ControlPlaneClient,
        client_token: &str,
        device_id: &str,
        scopes: Option<&[Scope]>,
    ) -> Result<Self, DaemonError> {
        let minted = cp_client.mint_connect_token(client_token, device_id, scopes)?;
        let endpoint = minted.endpoint.ok_or_else(|| {
            DaemonError::InvalidConfig(format!(
                "control plane returned no endpoint for device {device_id}"
            ))
        })?;
        Ok(Self::new(endpoint, minted.token))
    }

    pub fn base_url(&self) -> &str {
        &self.base_url
    }

    pub fn set_connect_token(&self, token: impl Into<String>) {
        let mut guard = self.connect_token.write().unwrap_or_else(|e| e.into_inner());
        *guard = token.into();
    }

    pub fn health(&self) -> Result<DaemonHealth, DaemonError> {
        let url = format!("{}/health", self.base_url);
        let token = self.token();
        let mut req = self.agent.get(&url).header("Accept", "application/json");
        if !token.is_empty() {
            req = req.header("Authorization", format!("Bearer {token}"));
        }
        let (status, body) = read_response(req.call())?;
        check_http_status(status, &body)?;
        serde_json::from_str(&body)
            .map_err(|e| DaemonError::Protocol(format!("decode /health response: {e}")))
    }

    pub fn list_threads(&self) -> Result<Vec<ThreadSnapshot>, DaemonError> {
        self.rpc_call("orchestration.list", &json!({}))
    }

    pub fn snapshot(&self, thread_id: &str) -> Result<ThreadSnapshot, DaemonError> {
        self.rpc_call("orchestration.snapshot", &json!({ "threadId": thread_id }))
    }

    pub fn events(&self, filter: &RpcEventFilter) -> Result<Vec<StoredEvent>, DaemonError> {
        self.rpc_call("orchestration.events", filter)
    }

    pub fn dispatch(&self, command: &Command) -> Result<DispatchResult, DaemonError> {
        let wire = RpcCommand::from_command(command).map_err(DaemonError::Protocol)?;
        self.rpc_call("orchestration.dispatch", &wire)
    }

    pub fn rpc_call<P: Serialize, R: DeserializeOwned>(
        &self,
        method: &str,
        params: &P,
    ) -> Result<R, DaemonError> {
        let id = self.next_rpc_id.fetch_add(1, Ordering::Relaxed);
        let url = format!("{}/rpc", self.base_url);
        let token = self.token();
        let payload = json!({
            "jsonrpc": "2.0",
            "id": id,
            "method": method,
            "params": params,
        });

        let mut req = self.agent.post(&url).header("Accept", "application/json");
        if !token.is_empty() {
            req = req.header("Authorization", format!("Bearer {token}"));
        }
        let (status, body) = read_response(req.send_json(&payload))?;
        check_http_status(status, &body)?;

        #[derive(Deserialize)]
        struct RpcEnvelope {
            #[serde(default)]
            result: Option<Value>,
            #[serde(default)]
            error: Option<RpcErrBody>,
        }
        #[derive(Deserialize)]
        struct RpcErrBody {
            code: i32,
            message: String,
        }

        let envelope: RpcEnvelope = serde_json::from_str(&body)
            .map_err(|e| DaemonError::Protocol(format!("decode JSON-RPC envelope: {e}")))?;

        if let Some(err) = envelope.error {
            return Err(DaemonError::Rpc {
                code: err.code,
                message: err.message,
            });
        }
        let result = envelope.result.unwrap_or(Value::Null);
        serde_json::from_value(result)
            .map_err(|e| DaemonError::Protocol(format!("decode JSON-RPC result for {method}: {e}")))
    }

    fn token(&self) -> String {
        self.connect_token
            .read()
            .unwrap_or_else(|e| e.into_inner())
            .clone()
    }
}

fn build_agent(timeout: Duration) -> ureq::Agent {
    ureq::Agent::config_builder()
        .http_status_as_error(false)
        .timeout_global(Some(timeout))
        .user_agent(concat!("r4code/", env!("CARGO_PKG_VERSION")))
        .build()
        .into()
}

fn read_response(
    response: Result<ureq::http::Response<ureq::Body>, ureq::Error>,
) -> Result<(u16, String), DaemonError> {
    let mut response = response.map_err(|e| DaemonError::Transport(e.to_string()))?;
    let status = response.status().as_u16();
    let body = response
        .body_mut()
        .read_to_string()
        .map_err(|e| DaemonError::Transport(e.to_string()))?;
    Ok((status, body))
}

fn check_http_status(status: u16, body: &str) -> Result<(), DaemonError> {
    if (200..300).contains(&status) {
        return Ok(());
    }
    if status == 401 || status == 403 {
        if let Ok(err) = serde_json::from_str::<ErrorBody>(body) {
            return Err(DaemonError::Unauthorized {
                status,
                error: err.error,
                message: err.message,
            });
        }
        return Err(DaemonError::Unauthorized {
            status,
            error: format!("http_{status}"),
            message: body.chars().take(200).collect(),
        });
    }
    Err(DaemonError::Protocol(format!(
        "remote daemon returned HTTP {status}: {}",
        body.chars().take(200).collect::<String>()
    )))
}
