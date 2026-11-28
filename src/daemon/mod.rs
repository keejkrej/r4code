//! Local/remote device daemon and control-plane session bridge.

pub mod heartbeat;
pub mod pairing;
pub mod remote_client;
pub mod server;

#[cfg(test)]
mod tests;

pub use crate::controlplane::Client as ControlPlaneClient;
pub use heartbeat::{HeartbeatConfig, HeartbeatHandle};
pub use pairing::{PairDeviceOptions, PendingPairing, pair_device, start_device_pairing};
pub use remote_client::RemoteEnvironmentClient;
pub use server::DeviceHttpServer;

use crate::controlplane::{ClientError, DeviceAuthorizer, DeviceIdentity, DeviceState, JwksCache};
use crate::orchestration::Orchestrator;
use crate::orchestration::cli::Executor;
use crate::orchestration::command::Command;
use crate::orchestration::store::EventFilter;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::fmt;
use std::net::SocketAddr;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, RwLock};

pub const DEVICE_KEY_FILENAME: &str = "device.key";
pub const DEVICE_STATE_FILENAME: &str = "device.json";

pub fn device_key_path(state_dir: &Path) -> PathBuf {
    state_dir.join(DEVICE_KEY_FILENAME)
}

pub fn device_state_path(state_dir: &Path) -> PathBuf {
    state_dir.join(DEVICE_STATE_FILENAME)
}

#[derive(Debug, Clone)]
pub struct DaemonConfig {
    pub control_plane_url: String,
    pub state_dir: PathBuf,
    pub bind_addr: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum DaemonStatus {
    Stopped,
    Unpaired,
    Running {
        device_id: String,
        bind_addr: String,
    },
    Revoked,
    Error(String),
}

#[derive(Debug)]
pub enum DaemonError {
    Io(std::io::Error),
    ControlPlane(ClientError),
    Unauthorized {
        status: u16,
        error: String,
        message: String,
    },
    Rpc {
        code: i32,
        message: String,
    },
    Transport(String),
    Protocol(String),
    InvalidConfig(String),
    NotPaired,
    Revoked(String),
}

impl fmt::Display for DaemonError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            DaemonError::Io(e) => write!(f, "daemon I/O error: {e}"),
            DaemonError::ControlPlane(e) => write!(f, "control-plane error: {e}"),
            DaemonError::Unauthorized {
                status,
                error,
                message,
            } => write!(f, "unauthorized ({status} {error}): {message}"),
            DaemonError::Rpc { code, message } => write!(f, "RPC error {code}: {message}"),
            DaemonError::Transport(m) => write!(f, "daemon transport error: {m}"),
            DaemonError::Protocol(m) => write!(f, "daemon protocol error: {m}"),
            DaemonError::InvalidConfig(m) => write!(f, "invalid daemon config: {m}"),
            DaemonError::NotPaired => write!(f, "device is not paired"),
            DaemonError::Revoked(m) => write!(f, "device revoked: {m}"),
        }
    }
}

impl std::error::Error for DaemonError {}

impl From<std::io::Error> for DaemonError {
    fn from(value: std::io::Error) -> Self {
        Self::Io(value)
    }
}

impl From<ClientError> for DaemonError {
    fn from(value: ClientError) -> Self {
        Self::ControlPlane(value)
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DaemonHealth {
    pub ok: bool,
    pub device_id: String,
    pub status: String,
    pub revocation_epoch: i64,
    pub version: String,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RpcEventFilter {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub after_sequence: Option<u64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub through_sequence: Option<u64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub thread_id: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub event_type: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub command_id: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub raw_event_id: Option<String>,
    #[serde(default)]
    pub limit: usize,
}

impl From<RpcEventFilter> for EventFilter {
    fn from(v: RpcEventFilter) -> Self {
        Self {
            after_sequence: v.after_sequence,
            through_sequence: v.through_sequence,
            thread_id: v.thread_id,
            event_type: v.event_type,
            command_id: v.command_id,
            raw_event_id: v.raw_event_id,
            limit: v.limit,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RpcCommand {
    pub command_type: String,
    pub command_id: String,
    pub thread_id: String,
    #[serde(default)]
    pub payload: Value,
}

impl RpcCommand {
    pub fn from_command(command: &Command) -> Result<Self, String> {
        let payload = server::encode_command_payload(command)?;
        Ok(Self {
            command_type: command.command_type.clone(),
            command_id: command.command_id.clone(),
            thread_id: command.thread_id.clone(),
            payload,
        })
    }

    pub fn into_command(self) -> Result<Command, String> {
        let payload = server::decode_command_payload(&self.command_type, self.payload)?;
        Ok(Command {
            command_type: self.command_type,
            command_id: self.command_id,
            thread_id: self.thread_id,
            payload,
        })
    }
}

pub struct DeviceDaemon {
    status: Arc<RwLock<DaemonStatus>>,
    authorizer: Option<Arc<DeviceAuthorizer>>,
    server: Mutex<Option<DeviceHttpServer>>,
    heartbeat: Mutex<Option<HeartbeatHandle>>,
    bound_addr: Option<SocketAddr>,
}

impl DeviceDaemon {
    /// Starts the device daemon from persisted state in `config.state_dir`.
    ///
    /// If no `device.json` pairing state exists yet, ensures the Ed25519 identity key exists
    /// and returns a running handle in [`DaemonStatus::Unpaired`].
    pub fn start(
        config: DaemonConfig,
        orchestrator: Arc<Orchestrator>,
        executor: Arc<Executor>,
    ) -> Result<Self, DaemonError> {
        if config.bind_addr.trim().is_empty() {
            return Err(DaemonError::InvalidConfig(
                "bind_addr must not be empty".to_string(),
            ));
        }

        // Ensure device key exists even before pairing.
        let _identity = DeviceIdentity::load_or_generate(device_key_path(&config.state_dir))?;
        let state_path = device_state_path(&config.state_dir);

        let state = match DeviceState::load(&state_path) {
            Ok(state) => state,
            Err(err) if err.kind() == std::io::ErrorKind::NotFound => {
                return Ok(Self {
                    status: Arc::new(RwLock::new(DaemonStatus::Unpaired)),
                    authorizer: None,
                    server: Mutex::new(None),
                    heartbeat: Mutex::new(None),
                    bound_addr: None,
                });
            }
            Err(err) => return Err(DaemonError::Io(err)),
        };

        let cp_url = if config.control_plane_url.trim().is_empty() {
            state.control_plane_url.clone()
        } else {
            config.control_plane_url.clone()
        };

        let cp_client = ControlPlaneClient::connect(&cp_url)
            .unwrap_or_else(|_| ControlPlaneClient::new(&cp_url));
        let jwks_uri = state
            .jwks_uri
            .clone()
            .unwrap_or_else(|| cp_client.endpoints().jwks_uri.clone());
        let jwks_cache = JwksCache::http(jwks_uri);
        let _ = jwks_cache.refresh();

        let authorizer = Arc::new(DeviceAuthorizer::from_device_state(&state, jwks_cache));
        let status = Arc::new(RwLock::new(DaemonStatus::Stopped));

        let http_server = DeviceHttpServer::start(
            &config.bind_addr,
            Arc::clone(&authorizer),
            orchestrator,
            executor,
            Arc::clone(&status),
        )?;
        let bound_addr = http_server.bound_addr();

        {
            let mut guard = status.write().unwrap_or_else(|e| e.into_inner());
            *guard = DaemonStatus::Running {
                device_id: state.device_id.clone(),
                bind_addr: bound_addr.to_string(),
            };
        }

        let hb_config = HeartbeatConfig::new(cp_client, state_path, state, bound_addr.port());
        let heartbeat =
            HeartbeatHandle::spawn(hb_config, Arc::clone(&authorizer), Arc::clone(&status));

        Ok(Self {
            status,
            authorizer: Some(authorizer),
            server: Mutex::new(Some(http_server)),
            heartbeat: Mutex::new(Some(heartbeat)),
            bound_addr: Some(bound_addr),
        })
    }

    /// Starts the authenticated HTTP/JSON-RPC listener with an explicit [`DeviceAuthorizer`]
    /// (useful for embedded tests or custom JWKS / clock injection without a live control plane).
    pub fn start_with_authorizer(
        bind_addr: &str,
        authorizer: Arc<DeviceAuthorizer>,
        orchestrator: Arc<Orchestrator>,
        executor: Arc<Executor>,
    ) -> Result<Self, DaemonError> {
        let status = Arc::new(RwLock::new(DaemonStatus::Stopped));
        let http_server = DeviceHttpServer::start(
            bind_addr,
            Arc::clone(&authorizer),
            orchestrator,
            executor,
            Arc::clone(&status),
        )?;
        let bound_addr = http_server.bound_addr();
        let device_id = authorizer.state().device_id;
        {
            let mut guard = status.write().unwrap_or_else(|e| e.into_inner());
            *guard = DaemonStatus::Running {
                device_id,
                bind_addr: bound_addr.to_string(),
            };
        }
        Ok(Self {
            status,
            authorizer: Some(authorizer),
            server: Mutex::new(Some(http_server)),
            heartbeat: Mutex::new(None),
            bound_addr: Some(bound_addr),
        })
    }

    pub fn status(&self) -> DaemonStatus {
        self.status.read().unwrap_or_else(|e| e.into_inner()).clone()
    }

    pub fn bound_addr(&self) -> Option<SocketAddr> {
        self.bound_addr
    }

    pub fn base_url(&self) -> Option<String> {
        self.bound_addr.map(|addr| format!("http://{addr}"))
    }

    pub fn authorizer(&self) -> Option<Arc<DeviceAuthorizer>> {
        self.authorizer.clone()
    }

    pub fn stop(&self) {
        if let Some(hb) = self
            .heartbeat
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .take()
        {
            hb.stop();
        }
        if let Some(srv) = self.server.lock().unwrap_or_else(|e| e.into_inner()).take() {
            srv.stop();
        }
        let mut guard = self.status.write().unwrap_or_else(|e| e.into_inner());
        if !matches!(*guard, DaemonStatus::Revoked) {
            *guard = DaemonStatus::Stopped;
        }
    }
}

impl Drop for DeviceDaemon {
    fn drop(&mut self) {
        self.stop();
    }
}
