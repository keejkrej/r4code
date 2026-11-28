//! Configuration, persisted settings, keybindings, and UI state store.

pub mod app_state;
pub mod keybindings;
pub mod settings;

use std::fmt;
use std::fs;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};

pub use app_state::{
    AppStateStore, NavigationEntry, PersistedAppState, PersistedRightPanelTab, RightPanelTabKind,
};
pub use keybindings::{
    KeybindingRule, KeybindingsStore, ParsedShortcut, WhenExpr, eval_when, eval_when_with_values,
    parse_shortcut, parse_when,
};
pub use settings::{
    AppearanceMode, ChatWidth, DiffColorScheme, DiffLayout, EffortDisplay, EnvironmentEntry,
    FollowUpBehavior, ModelFavorite, ProjectSettingsOverride, ProviderSettingsOverride,
    SendShortcut, Settings, SettingsStore, SidebarGroupingMode, SidebarViewMode, ThemeId,
    TimestampFormat, ToolCallVisibility,
};

#[derive(Debug)]
pub enum ConfigError {
    Io(std::io::Error),
    Json(serde_json::Error),
    Invalid(String),
}

impl fmt::Display for ConfigError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Io(err) => write!(f, "config I/O error: {err}"),
            Self::Json(err) => write!(f, "config JSON error: {err}"),
            Self::Invalid(msg) => write!(f, "invalid config: {msg}"),
        }
    }
}

impl std::error::Error for ConfigError {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match self {
            Self::Io(err) => Some(err),
            Self::Json(err) => Some(err),
            Self::Invalid(_) => None,
        }
    }
}

impl From<std::io::Error> for ConfigError {
    fn from(value: std::io::Error) -> Self {
        Self::Io(value)
    }
}

impl From<serde_json::Error> for ConfigError {
    fn from(value: serde_json::Error) -> Self {
        Self::Json(value)
    }
}

/// Resolves the default `r4code` state directory (`$R4CODE_HOME` or `~/.r4code`).
pub fn default_state_dir() -> PathBuf {
    if let Ok(home) = std::env::var("R4CODE_HOME") {
        let trimmed = home.trim();
        if !trimmed.is_empty() {
            return PathBuf::from(trimmed);
        }
    }
    if let Some(home) = dirs::home_dir() {
        return home.join(".r4code");
    }
    PathBuf::from(".r4code")
}

static TMP_COUNTER: AtomicU64 = AtomicU64::new(0);

/// Atomically writes a JSON value to `path` via a sibling temp file + rename.
pub fn atomic_write_json<T: serde::Serialize>(path: &Path, value: &T) -> Result<(), ConfigError> {
    if let Some(parent) = path.parent()
        && !parent.as_os_str().is_empty()
    {
        fs::create_dir_all(parent)?;
    }

    let bytes = serde_json::to_vec_pretty(value)?;
    let pid = std::process::id();
    let seq = TMP_COUNTER.fetch_add(1, Ordering::Relaxed);
    let file_name = path
        .file_name()
        .and_then(|n| n.to_str())
        .unwrap_or("config.json");
    let tmp_path = path.with_file_name(format!("{file_name}.tmp.{pid}.{seq}"));

    {
        let mut file = fs::File::create(&tmp_path)?;
        file.write_all(&bytes)?;
        file.write_all(b"\n")?;
        file.sync_all()?;
    }

    if let Err(err) = fs::rename(&tmp_path, path) {
        let _ = fs::remove_file(&tmp_path);
        return Err(ConfigError::Io(err));
    }

    Ok(())
}

/// Reads and deserializes a JSON file if it exists; returns `Ok(None)` if missing.
pub fn read_json_if_exists<T: serde::de::DeserializeOwned>(
    path: &Path,
) -> Result<Option<T>, ConfigError> {
    match fs::read(path) {
        Ok(bytes) => {
            if bytes.iter().all(|b| b.is_ascii_whitespace()) {
                return Ok(None);
            }
            let parsed = serde_json::from_slice(&bytes)?;
            Ok(Some(parsed))
        }
        Err(err) if err.kind() == std::io::ErrorKind::NotFound => Ok(None),
        Err(err) => Err(ConfigError::Io(err)),
    }
}
