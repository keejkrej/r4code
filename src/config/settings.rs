//! Persisted user settings store (`~/.r4code/settings.json`).

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::sync::RwLock;

use serde::{Deserialize, Serialize};

use crate::config::{ConfigError, atomic_write_json, read_json_if_exists};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, Default)]
#[serde(rename_all = "kebab-case")]
pub enum ThemeId {
    #[default]
    #[serde(alias = "t3-code")]
    Stock,
    T3Chat,
    Grove,
    Ocean,
    Ember,
    Iris,
}

impl ThemeId {
    pub const ALL: [ThemeId; 6] = [
        ThemeId::Stock,
        ThemeId::T3Chat,
        ThemeId::Grove,
        ThemeId::Ocean,
        ThemeId::Ember,
        ThemeId::Iris,
    ];
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, Default)]
#[serde(rename_all = "kebab-case")]
pub enum AppearanceMode {
    #[default]
    System,
    Dark,
    Light,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, Default)]
#[serde(rename_all = "kebab-case")]
pub enum DiffLayout {
    #[default]
    Stacked,
    Split,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, Default)]
#[serde(rename_all = "kebab-case")]
pub enum DiffColorScheme {
    #[default]
    RedGreen,
    BlueOrange,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, Default)]
#[serde(rename_all = "kebab-case")]
pub enum ChatWidth {
    #[default]
    Comfortable,
    Wide,
    Full,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub enum ToolCallVisibility {
    #[default]
    ShowAll,
    HideSuccessful,
    HideAll,
    Zen,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum SidebarGroupingMode {
    #[default]
    Repository,
    RepositoryPath,
    Separate,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, Default)]
#[serde(rename_all = "kebab-case")]
pub enum SidebarViewMode {
    #[default]
    Inbox,
    Folders,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, Default)]
#[serde(rename_all = "kebab-case")]
pub enum SendShortcut {
    #[default]
    Enter,
    ModEnter,
    ModEnterMultiline,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, Default)]
#[serde(rename_all = "kebab-case")]
pub enum FollowUpBehavior {
    #[default]
    Queue,
    Steer,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, Default)]
#[serde(rename_all = "kebab-case")]
pub enum EffortDisplay {
    #[default]
    Label,
    Bars,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, Default)]
pub enum TimestampFormat {
    #[default]
    #[serde(rename = "locale")]
    Locale,
    #[serde(rename = "12-hour")]
    TwelveHour,
    #[serde(rename = "24-hour")]
    TwentyFourHour,
}

#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ModelFavorite {
    pub provider: String,
    pub model: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct ProviderSettingsOverride {
    #[serde(default = "default_true")]
    pub enabled: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub default_model: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub binary_path: Option<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub extra_args: Vec<String>,
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub env: BTreeMap<String, String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub hidden_models: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct ProjectSettingsOverride {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub default_model: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub default_provider: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub default_thread_env_mode: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub runtime_mode: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub auto_pull: Option<bool>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct EnvironmentEntry {
    pub id: String,
    pub name: String,
    #[serde(default)]
    pub is_local: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub endpoint_url: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub device_id: Option<String>,
}

fn default_true() -> bool {
    true
}
fn default_100() -> u8 {
    100
}
fn default_80() -> u8 {
    80
}
fn default_16() -> u8 {
    16
}
fn default_14() -> u8 {
    14
}
fn default_13() -> u8 {
    13
}
fn default_12() -> u8 {
    12
}
fn default_7() -> u16 {
    7
}
fn default_runtime_mode() -> String {
    "approval-required".to_string()
}
fn default_thread_env_mode() -> String {
    "local".to_string()
}
fn default_favorite_editor() -> String {
    "vs-code".to_string()
}
fn default_environments() -> Vec<EnvironmentEntry> {
    vec![EnvironmentEntry {
        id: "local".to_string(),
        name: "Local".to_string(),
        is_local: true,
        endpoint_url: None,
        device_id: None,
    }]
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Settings {
    #[serde(default)]
    pub theme: ThemeId,
    #[serde(default)]
    pub appearance: AppearanceMode,
    #[serde(default = "default_100")]
    pub contrast: u8,
    #[serde(default = "default_80")]
    pub glass_opacity: u8,
    #[serde(default = "default_16")]
    pub interface_font_size: u8,
    #[serde(default = "default_14")]
    pub prompt_font_size: u8,
    #[serde(default = "default_13")]
    pub code_font_size: u8,
    #[serde(default = "default_12")]
    pub terminal_font_size: u8,
    #[serde(default)]
    pub font_family: Option<String>,
    #[serde(default)]
    pub mono_font_family: Option<String>,
    #[serde(default = "default_true")]
    pub font_smoothing: bool,
    #[serde(default)]
    pub chat_width: ChatWidth,
    #[serde(default)]
    pub diff_layout: DiffLayout,
    #[serde(default)]
    pub diff_color_scheme: DiffColorScheme,
    #[serde(default)]
    pub diff_hide_test_files: bool,
    #[serde(default)]
    pub diff_wrap_lines: bool,
    #[serde(default)]
    pub tool_call_visibility: ToolCallVisibility,
    #[serde(default)]
    pub effort_display: EffortDisplay,
    #[serde(default)]
    pub send_shortcut: SendShortcut,
    #[serde(default)]
    pub follow_up_behavior: FollowUpBehavior,
    #[serde(default)]
    pub timestamp_format: TimestampFormat,
    #[serde(default)]
    pub sidebar_grouping: SidebarGroupingMode,
    #[serde(default)]
    pub sidebar_view_mode: SidebarViewMode,
    #[serde(default = "default_7")]
    pub auto_settle_after_days: u16,
    #[serde(default = "default_runtime_mode")]
    pub default_runtime_mode: String,
    #[serde(default = "default_thread_env_mode")]
    pub default_thread_env_mode: String,
    #[serde(default = "default_favorite_editor")]
    pub favorite_editor: String,
    #[serde(default)]
    pub model_favorites: Vec<ModelFavorite>,
    #[serde(default)]
    pub disabled_providers: Vec<String>,
    #[serde(default)]
    pub provider_configs: BTreeMap<String, ProviderSettingsOverride>,
    #[serde(default)]
    pub project_overrides: BTreeMap<String, ProjectSettingsOverride>,
    #[serde(default = "default_environments")]
    pub environments: Vec<EnvironmentEntry>,
    #[serde(flatten)]
    pub extra: BTreeMap<String, serde_json::Value>,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            theme: ThemeId::default(),
            appearance: AppearanceMode::default(),
            contrast: default_100(),
            glass_opacity: default_80(),
            interface_font_size: default_16(),
            prompt_font_size: default_14(),
            code_font_size: default_13(),
            terminal_font_size: default_12(),
            font_family: None,
            mono_font_family: None,
            font_smoothing: true,
            chat_width: ChatWidth::default(),
            diff_layout: DiffLayout::default(),
            diff_color_scheme: DiffColorScheme::default(),
            diff_hide_test_files: false,
            diff_wrap_lines: false,
            tool_call_visibility: ToolCallVisibility::default(),
            effort_display: EffortDisplay::default(),
            send_shortcut: SendShortcut::default(),
            follow_up_behavior: FollowUpBehavior::default(),
            timestamp_format: TimestampFormat::default(),
            sidebar_grouping: SidebarGroupingMode::default(),
            sidebar_view_mode: SidebarViewMode::default(),
            auto_settle_after_days: default_7(),
            default_runtime_mode: default_runtime_mode(),
            default_thread_env_mode: default_thread_env_mode(),
            favorite_editor: default_favorite_editor(),
            model_favorites: Vec::new(),
            disabled_providers: Vec::new(),
            provider_configs: BTreeMap::new(),
            project_overrides: BTreeMap::new(),
            environments: default_environments(),
            extra: BTreeMap::new(),
        }
    }
}

impl Settings {
    /// Clamps numeric settings to valid t3code bounds.
    pub fn normalize(&mut self) {
        self.contrast = self.contrast.clamp(50, 200);
        self.glass_opacity = self.glass_opacity.clamp(40, 100);
        self.interface_font_size = self.interface_font_size.clamp(12, 20);
        self.prompt_font_size = self.prompt_font_size.clamp(12, 20);
        self.code_font_size = self.code_font_size.clamp(10, 18);
        self.terminal_font_size = self.terminal_font_size.clamp(8, 20);
        self.auto_settle_after_days = self.auto_settle_after_days.clamp(1, 90);
        if self.default_thread_env_mode != "local" && self.default_thread_env_mode != "worktree" {
            self.default_thread_env_mode = "local".to_string();
        }
        if !matches!(
            self.default_runtime_mode.as_str(),
            "approval-required" | "auto-accept-edits" | "auto" | "full-access"
        ) {
            self.default_runtime_mode = default_runtime_mode();
        }
        if self.environments.is_empty() {
            self.environments = default_environments();
        }
    }
}

pub struct SettingsStore {
    path: Option<PathBuf>,
    state: RwLock<Settings>,
}

impl SettingsStore {
    /// Opens or creates a settings store backed by `path`.
    pub fn open(path: &Path) -> Result<Self, ConfigError> {
        let mut settings = read_json_if_exists::<Settings>(path)?.unwrap_or_default();
        settings.normalize();
        Ok(Self {
            path: Some(path.to_path_buf()),
            state: RwLock::new(settings),
        })
    }

    /// Creates an ephemeral in-memory settings store for tests.
    pub fn in_memory(mut initial: Settings) -> Self {
        initial.normalize();
        Self {
            path: None,
            state: RwLock::new(initial),
        }
    }

    pub fn path(&self) -> Option<&Path> {
        self.path.as_deref()
    }

    pub fn get(&self) -> Settings {
        self.state.read().expect("settings lock poisoned").clone()
    }

    pub fn update<F: FnOnce(&mut Settings)>(&self, f: F) -> Result<Settings, ConfigError> {
        let mut guard = self.state.write().expect("settings lock poisoned");
        let mut next = guard.clone();
        f(&mut next);
        next.normalize();
        if let Some(path) = &self.path {
            atomic_write_json(path, &next)?;
        }
        *guard = next.clone();
        Ok(next)
    }

    pub fn reset_defaults(&self) -> Result<Settings, ConfigError> {
        self.update(|s| *s = Settings::default())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use tempfile::TempDir;

    #[test]
    fn settings_atomic_save_reload_and_clamp() {
        let dir = TempDir::new().unwrap();
        let path = dir.path().join("settings.json");

        let store = SettingsStore::open(&path).unwrap();
        assert_eq!(store.get().theme, ThemeId::Stock);
        assert_eq!(store.get().interface_font_size, 16);

        let updated = store
            .update(|s| {
                s.theme = ThemeId::T3Chat;
                s.appearance = AppearanceMode::Dark;
                s.contrast = 250; // clamped to 200
                s.glass_opacity = 10; // clamped to 40
                s.code_font_size = 5; // clamped to 10
                s.diff_layout = DiffLayout::Split;
                s.diff_color_scheme = DiffColorScheme::BlueOrange;
                s.diff_hide_test_files = true;
                s.diff_wrap_lines = true;
                s.tool_call_visibility = ToolCallVisibility::Zen;
                s.sidebar_view_mode = SidebarViewMode::Folders;
                s.chat_width = ChatWidth::Wide;
                s.model_favorites.push(ModelFavorite {
                    provider: "claude".into(),
                    model: "claude-sonnet-4-6".into(),
                });
                s.project_overrides.insert(
                    "proj-1".into(),
                    ProjectSettingsOverride {
                        default_thread_env_mode: Some("worktree".into()),
                        ..Default::default()
                    },
                );
            })
            .unwrap();

        assert_eq!(updated.contrast, 200);
        assert_eq!(updated.glass_opacity, 40);
        assert_eq!(updated.code_font_size, 10);

        let reopened = SettingsStore::open(&path).unwrap();
        let loaded = reopened.get();
        assert_eq!(loaded, updated);
        assert_eq!(loaded.theme, ThemeId::T3Chat);
        assert_eq!(loaded.diff_layout, DiffLayout::Split);
        assert_eq!(loaded.diff_color_scheme, DiffColorScheme::BlueOrange);
        assert_eq!(loaded.sidebar_view_mode, SidebarViewMode::Folders);

        let reset = reopened.reset_defaults().unwrap();
        assert_eq!(reset.theme, ThemeId::Stock);
        assert_eq!(reset.contrast, 100);
    }

    #[test]
    fn settings_deserializes_t3_code_alias_and_preserves_unknown_defaults() {
        let parsed: Settings = serde_json::from_str(
            r#"{"theme":"t3-code","chatWidth":"full","futureExperimentalFlag":true}"#,
        )
        .unwrap();
        assert_eq!(parsed.theme, ThemeId::Stock);
        assert_eq!(parsed.chat_width, ChatWidth::Full);
        assert_eq!(parsed.auto_settle_after_days, 7);
        assert_eq!(
            parsed.extra.get("futureExperimentalFlag"),
            Some(&serde_json::json!(true))
        );
        let serialized = serde_json::to_string(&parsed).unwrap();
        let roundtripped: Settings = serde_json::from_str(&serialized).unwrap();
        assert_eq!(
            roundtripped.extra.get("futureExperimentalFlag"),
            Some(&serde_json::json!(true))
        );
    }
}
