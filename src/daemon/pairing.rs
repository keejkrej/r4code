use crate::controlplane::{
    Client as ControlPlaneClient, ClientInfo, DeviceIdentity, DeviceState, StartPairingRequest,
    StartPairingResponse, TailscaleInfo, format_user_code,
};
use crate::daemon::{DaemonError, device_key_path, device_state_path};
use std::path::PathBuf;
use std::time::Duration;

#[derive(Debug, Clone)]
pub struct PairDeviceOptions {
    pub control_plane_url: String,
    pub state_dir: PathBuf,
    pub name: Option<String>,
    pub hostname: Option<String>,
    pub port: u16,
    pub tailscale: TailscaleInfo,
    pub capabilities: Vec<String>,
}

impl PairDeviceOptions {
    pub fn new(control_plane_url: impl Into<String>, state_dir: PathBuf, port: u16) -> Self {
        Self {
            control_plane_url: control_plane_url.into(),
            state_dir,
            name: None,
            hostname: None,
            port,
            tailscale: TailscaleInfo::default(),
            capabilities: vec!["orchestration".to_string()],
        }
    }
}

pub struct PendingPairing {
    pub start: StartPairingResponse,
    pub formatted_code: String,
    pub fingerprint: String,
    pub identity: DeviceIdentity,
    pub client: ControlPlaneClient,
    pub state_dir: PathBuf,
}

impl PendingPairing {
    /// Polls the control plane until pairing is approved, then persists `DeviceState`.
    pub fn complete(&self) -> Result<DeviceState, DaemonError> {
        let creds = self.client.poll_pairing(&self.start, &self.identity)?;
        let state = DeviceState::from_pairing(&self.client.endpoints().base_url, &creds);
        state.save(device_state_path(&self.state_dir))?;
        Ok(state)
    }

    /// Replaces the polling sleep function (primarily useful in tests).
    pub fn with_sleeper(
        mut self,
        sleeper: impl Fn(Duration) + Send + Sync + 'static,
    ) -> Self {
        self.client = self.client.with_sleeper(sleeper);
        self
    }
}

/// Starts device pairing: loads/generates the Ed25519 device key, discovers endpoints,
/// and initiates a pairing request with the control plane.
pub fn start_device_pairing(options: &PairDeviceOptions) -> Result<PendingPairing, DaemonError> {
    if options.control_plane_url.trim().is_empty() {
        return Err(DaemonError::InvalidConfig(
            "control_plane_url must not be empty".to_string(),
        ));
    }
    let identity = DeviceIdentity::load_or_generate(device_key_path(&options.state_dir))?;
    let client = ControlPlaneClient::connect(&options.control_plane_url)
        .unwrap_or_else(|_| ControlPlaneClient::new(&options.control_plane_url));

    let hostname = options
        .hostname
        .clone()
        .filter(|h| !h.trim().is_empty())
        .unwrap_or_else(detect_hostname);

    let req = StartPairingRequest {
        public_key: identity.public_key_base64url(),
        name: options.name.clone(),
        hostname,
        platform: protocol_platform().to_string(),
        arch: std::env::consts::ARCH.to_string(),
        client: ClientInfo {
            kind: "r4code".to_string(),
            version: env!("CARGO_PKG_VERSION").to_string(),
        },
        tailscale: options.tailscale.clone(),
        port: options.port,
        capabilities: options.capabilities.clone(),
    };

    let start = client.start_pairing(&req)?;
    let formatted_code = format_user_code(&start.code);
    let fingerprint = identity.fingerprint();

    Ok(PendingPairing {
        start,
        formatted_code,
        fingerprint,
        identity,
        client,
        state_dir: options.state_dir.clone(),
    })
}

/// Complete one-call pairing workflow: starts pairing, passes the user code & verification URI
/// to `on_prompt`, polls until approved, and persists `DeviceState` to `state_dir/device.json`.
pub fn pair_device<F>(options: &PairDeviceOptions, on_prompt: F) -> Result<DeviceState, DaemonError>
where
    F: FnOnce(&StartPairingResponse, &str),
{
    let pending = start_device_pairing(options)?;
    on_prompt(&pending.start, &pending.formatted_code);
    pending.complete()
}

fn detect_hostname() -> String {
    std::env::var("COMPUTERNAME")
        .or_else(|_| std::env::var("HOSTNAME"))
        .ok()
        .filter(|h| !h.trim().is_empty())
        .unwrap_or_else(|| "r4code-host".to_string())
}

fn protocol_platform() -> &'static str {
    match std::env::consts::OS {
        "macos" => "darwin",
        "windows" => "windows",
        _ => "linux",
    }
}
