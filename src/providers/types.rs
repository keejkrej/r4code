use std::collections::BTreeMap;
use std::fmt;

use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::orchestration::cli::ModelOption;

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum ProviderKind {
    Codex,
    Claude,
    Pi,
    Antigravity,
    Fx,
    Cursor,
    OpenCode,
    Grok,
    Kiro,
    Muse,
    AcpRegistry,
}

impl ProviderKind {
    pub const ALL: &'static [ProviderKind] = &[
        ProviderKind::Codex,
        ProviderKind::Claude,
        ProviderKind::Pi,
        ProviderKind::Antigravity,
        ProviderKind::Fx,
        ProviderKind::Cursor,
        ProviderKind::OpenCode,
        ProviderKind::Grok,
        ProviderKind::Kiro,
        ProviderKind::Muse,
        ProviderKind::AcpRegistry,
    ];

    pub fn as_instance_id(self) -> &'static str {
        match self {
            Self::Codex => "codex",
            Self::Claude => "claude",
            Self::Pi => "pi",
            Self::Antigravity => "agy",
            Self::Fx => "fx",
            Self::Cursor => "cursor",
            Self::OpenCode => "opencode",
            Self::Grok => "grok",
            Self::Kiro => "kiro",
            Self::Muse => "muse",
            Self::AcpRegistry => "acp-registry",
        }
    }

    /// Corresponding instance/driver ID used by `t3code` caches and settings.
    pub fn t3code_id(self) -> &'static str {
        match self {
            Self::Codex => "codex",
            Self::Claude => "claudeAgent",
            Self::Pi => "pi",
            Self::Antigravity => "antigravity",
            Self::Fx => "fx",
            Self::Cursor => "cursor",
            Self::OpenCode => "opencode",
            Self::Grok => "grok",
            Self::Kiro => "kiro",
            Self::Muse => "muse",
            Self::AcpRegistry => "acp-registry",
        }
    }

    pub fn display_name(self) -> &'static str {
        match self {
            Self::Codex => "Codex",
            Self::Claude => "Claude Code",
            Self::Pi => "Pi",
            Self::Antigravity => "Antigravity",
            Self::Fx => "Fx",
            Self::Cursor => "Cursor",
            Self::OpenCode => "OpenCode",
            Self::Grok => "Grok",
            Self::Kiro => "Kiro",
            Self::Muse => "Muse",
            Self::AcpRegistry => "ACP Registry",
        }
    }

    pub fn default_binary(self) -> Option<&'static str> {
        match self {
            Self::Codex => Some("codex"),
            Self::Claude => Some("claude"),
            Self::Pi => Some("pi"),
            Self::Antigravity => Some("agy"),
            Self::Fx => Some("fx"),
            Self::Cursor => Some("cursor-agent"),
            Self::OpenCode => Some("opencode"),
            Self::Grok => Some("grok"),
            Self::Kiro => Some("kiro-cli"),
            Self::Muse => Some("muse"),
            Self::AcpRegistry => None,
        }
    }

    pub fn from_instance_id(id: &str) -> Option<Self> {
        match id {
            "codex" => Some(Self::Codex),
            "claude" | "claudeAgent" | "claude-code" => Some(Self::Claude),
            "pi" => Some(Self::Pi),
            "agy" | "antigravity" => Some(Self::Antigravity),
            "fx" => Some(Self::Fx),
            "cursor" => Some(Self::Cursor),
            "opencode" => Some(Self::OpenCode),
            "grok" => Some(Self::Grok),
            "kiro" => Some(Self::Kiro),
            "muse" => Some(Self::Muse),
            "acp-registry" | "acp" => Some(Self::AcpRegistry),
            _ => None,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub enum ProviderHealthState {
    Ready,
    Warning,
    Error,
    #[default]
    Disabled,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub enum ProviderAuthStatus {
    Authenticated,
    Unauthenticated,
    #[default]
    Unknown,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct ProviderAuthInfo {
    #[serde(default)]
    pub status: ProviderAuthStatus,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub method: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub label: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub email: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub endpoint: Option<String>,
    #[serde(default)]
    pub can_logout: bool,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct ModelCapabilitiesInfo {
    #[serde(default)]
    pub reasoning_efforts: Vec<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub default_effort: Option<String>,
    /// Legacy alias kept in sync with `supports_fast`.
    #[serde(default)]
    pub supports_fast_mode: bool,
    #[serde(default)]
    pub supports_fast: bool,
    #[serde(default)]
    pub supports_thinking: bool,
    #[serde(default)]
    pub supports_images: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub context_window: Option<u64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub max_output_tokens: Option<u64>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ProviderModelInfo {
    pub slug: String,
    pub name: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub short_name: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub sub_provider: Option<String>,
    #[serde(default)]
    pub is_default: bool,
    #[serde(default)]
    pub is_custom: bool,
    #[serde(default)]
    pub is_legacy: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub badge: Option<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub aliases: Vec<String>,
    #[serde(default)]
    pub capabilities: ModelCapabilitiesInfo,
    #[serde(default)]
    pub options: Vec<ModelOption>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ProviderSlashCommand {
    pub name: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub description: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub input_hint: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ProviderInstanceConfig {
    pub instance_id: String,
    pub kind: ProviderKind,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub display_name: Option<String>,
    #[serde(default = "default_enabled")]
    pub enabled: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub binary_override: Option<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub extra_args: Vec<String>,
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub env: BTreeMap<String, String>,
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub settings: BTreeMap<String, Value>,
}

fn default_enabled() -> bool {
    true
}

impl ProviderInstanceConfig {
    pub fn default_for(kind: ProviderKind) -> Self {
        Self {
            instance_id: kind.as_instance_id().to_string(),
            kind,
            display_name: None,
            enabled: kind != ProviderKind::AcpRegistry,
            binary_override: None,
            extra_args: Vec::new(),
            env: BTreeMap::new(),
            settings: BTreeMap::new(),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ProviderSnapshot {
    pub instance_id: String,
    pub kind: ProviderKind,
    pub display_name: String,
    #[serde(default = "default_enabled")]
    pub enabled: bool,
    pub state: ProviderHealthState,
    pub installed: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub binary_path: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub version: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub status_message: Option<String>,
    #[serde(default)]
    pub auth: ProviderAuthInfo,
    #[serde(default)]
    pub models: Vec<ProviderModelInfo>,
    #[serde(default)]
    pub slash_commands: Vec<ProviderSlashCommand>,
    #[serde(default)]
    pub supported_runtime_modes: Vec<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub usage_limits: Vec<UsageLimitWindow>,
    pub checked_at: DateTime<Utc>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct UsageLimitWindow {
    pub label: String,
    pub used_percent: f32,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub resets_at: Option<DateTime<Utc>>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, Default)]
#[serde(rename_all = "kebab-case")]
pub enum UsagePeriodFilter {
    Hours24,
    Days7,
    #[default]
    Days30,
    Days90,
    All,
}

impl UsagePeriodFilter {
    pub fn cutoff(&self, now: DateTime<Utc>) -> Option<DateTime<Utc>> {
        match self {
            Self::Hours24 => Some(now - chrono::Duration::hours(24)),
            Self::Days7 => Some(now - chrono::Duration::days(7)),
            Self::Days30 => Some(now - chrono::Duration::days(30)),
            Self::Days90 => Some(now - chrono::Duration::days(90)),
            Self::All => None,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct ModelUsageBreakdown {
    pub model: String,
    pub input_tokens: u64,
    pub cached_input_tokens: u64,
    pub cache_creation_tokens: u64,
    pub output_tokens: u64,
    pub reasoning_tokens: u64,
    pub estimated_cost_usd: f64,
    pub session_count: u32,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct DailyUsageBreakdown {
    pub date: String,
    pub input_tokens: u64,
    pub cached_input_tokens: u64,
    pub cache_creation_tokens: u64,
    pub output_tokens: u64,
    pub estimated_cost_usd: f64,
    pub sessions: u32,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ProviderUsageSnapshot {
    pub instance_id: String,
    pub kind: ProviderKind,
    #[serde(default)]
    pub windows: Vec<UsageLimitWindow>,
    pub total_input_tokens: u64,
    pub total_output_tokens: u64,
    pub estimated_cost_usd: f64,
    #[serde(default)]
    pub cached_input_tokens: u64,
    #[serde(default)]
    pub cache_creation_tokens: u64,
    #[serde(default)]
    pub reasoning_tokens: u64,
    #[serde(default)]
    pub session_count: u32,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub models: Vec<ModelUsageBreakdown>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub daily: Vec<DailyUsageBreakdown>,
    pub updated_at: DateTime<Utc>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ProviderRegistryError {
    NotFound(String),
    ProbeFailed(String),
    AuthFailed(String),
}

impl fmt::Display for ProviderRegistryError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::NotFound(id) => write!(f, "provider instance {id:?} not found"),
            Self::ProbeFailed(msg) => write!(f, "provider probe failed: {msg}"),
            Self::AuthFailed(msg) => write!(f, "provider auth failed: {msg}"),
        }
    }
}

impl std::error::Error for ProviderRegistryError {}
