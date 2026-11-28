//! All 13 deterministic `--scene <name>` fixtures aligned apples-to-apples with
//! `.agents/ui-replication/scripts/capture-t3code.mjs`
//! (zero network, zero external CLI calls, fixed timestamp `2026-11-28T13:38:00Z`).

use crate::ui::theme::{AppearanceMode, ThemePreset};

use super::app_state::UiState;
use super::view_models::{
    AgentTaskStatus, AgentTaskVm, ApprovalOptionVm, ApprovalRequestVm, AssistantMessageVm,
    CommandPaletteItemVm, CommandPaletteMode, DiffFileStatus, DiffFileVm, DiffHunkVm,
    DiffLineKind, DiffLineVm, FileNodeVm, FilePreviewKind, FilePreviewVm, InteractionMode,
    KeybindingRowVm, ModelCapabilitiesVm, ModelVm, PermissionMode, ProjectScriptVm, ProjectVm,
    ProposedPlanVm, ProviderHealthStatus, ProviderVm, ReasoningEffort, RightPanelTabKind,
    RightPanelTabVm, SettingsCategory, SidebarMode, TerminalCellVm, TerminalColorVm,
    TerminalGridVm, TerminalPaneVm, TerminalTabVm, ThreadDetailsVm, ThreadStatus, ThreadVm,
    TimelineEntryVm, ToolKind, UsageDailyPointVm, UsageLimitVm, UsageMetric, UsageModelRowVm,
    UsagePeriod, UsageProviderShareVm, UsageVm, UserMessageVm, WorkLogGroupVm, WorkLogItemVm,
    WorkStatus, WorkspaceEnvMode,
};

pub const FIXED_TIMESTAMP: &str = "2026-11-28T13:38:00Z";

pub const SCENE_NAMES: &[&str] = &[
    "empty-welcome",
    "active-chat-dark",
    "active-chat-light",
    "approval-and-plan",
    "diff-and-details",
    "files-and-terminal",
    "command-palette",
    "model-picker",
    "settings-appearance",
    "usage-view",
    "sidebar-folders",
    "settings-providers",
    "usage-tokens",
];

/// Static scene table ready for `rune::AppSpec::scenes`.
pub fn rune_scenes() -> &'static [(&'static str, fn(&mut UiState))] {
    &[
        ("empty-welcome", apply_empty_welcome),
        ("active-chat-dark", apply_active_chat_dark),
        ("active-chat-light", apply_active_chat_light),
        ("approval-and-plan", apply_approval_and_plan),
        ("diff-and-details", apply_diff_and_details),
        ("files-and-terminal", apply_files_and_terminal),
        ("command-palette", apply_command_palette),
        ("model-picker", apply_model_picker),
        ("settings-appearance", apply_settings_appearance),
        ("usage-view", apply_usage_view),
        ("sidebar-folders", apply_sidebar_folders),
        ("settings-providers", apply_settings_providers),
        ("usage-tokens", apply_usage_tokens),
    ]
}

/// Apply one of the 13 named scenes to an existing `UiState`. Returns `false` if unknown.
pub fn apply_scene(state: &mut UiState, name: &str) -> bool {
    for &(scene_name, apply_fn) in rune_scenes() {
        if scene_name == name {
            apply_fn(state);
            return true;
        }
    }
    false
}

/// Construct a fresh `UiState` populated for `name`.
pub fn state_for_scene(name: &str) -> Option<UiState> {
    let mut state = UiState::default();
    apply_scene(&mut state, name).then_some(state)
}

// --- Shared Fixture Builders (1:1 with capture-t3code.mjs) ---

fn sample_providers() -> Vec<ProviderVm> {
    let codex_efforts = vec![
        "low".to_string(),
        "medium".to_string(),
        "high".to_string(),
        "xhigh".to_string(),
    ];
    let claude_efforts = vec![
        "low".to_string(),
        "medium".to_string(),
        "high".to_string(),
        "max".to_string(),
    ];
    let std_efforts = vec![
        "low".to_string(),
        "medium".to_string(),
        "high".to_string(),
    ];

    vec![
        ProviderVm {
            id: "codex".into(),
            name: "Codex".into(),
            kind: "codex".into(),
            status: ProviderHealthStatus::Ready,
            binary_path: "C:/Users/ctyja/.local/bin/codex.exe".into(),
            home_dir: "C:/Users/ctyja/.codex".into(),
            shadow_home: String::new(),
            launch_args: String::new(),
            env_vars: Vec::new(),
            last_checked: "25m ago".into(),
            version: Some("0.104.0".into()),
            auth_label: "Authenticated".into(),
            auth_detail: "ChatGPT Plus subscription".into(),
            installed: true,
            enabled: true,
            default_model: Some("gpt-5.4".into()),
            models: vec![
                ModelVm {
                    id: "gpt-5.4".into(),
                    label: "GPT-5.4".into(),
                    short_label: "GPT-5.4".into(),
                    provider_id: "codex".into(),
                    favorite: true,
                    visible: true,
                    capabilities: ModelCapabilitiesVm {
                        supports_effort: true,
                        supports_fast: true,
                        supports_vision: true,
                        context_window: 256_000,
                        reasoning_efforts: codex_efforts.clone(),
                        default_effort: Some("high".into()),
                    },
                    reasoning_efforts: codex_efforts.clone(),
                    default_effort: Some("high".into()),
                    supports_fast: true,
                    sub_provider: Some("OpenAI".into()),
                    is_default: true,
                    is_legacy: false,
                    enabled: true,
                },
                ModelVm {
                    id: "gpt-5.3-codex".into(),
                    label: "GPT-5.3 Codex".into(),
                    short_label: "GPT-5.3 Codex".into(),
                    provider_id: "codex".into(),
                    favorite: false,
                    visible: true,
                    capabilities: ModelCapabilitiesVm {
                        supports_effort: true,
                        supports_fast: true,
                        supports_vision: true,
                        context_window: 256_000,
                        reasoning_efforts: codex_efforts.clone(),
                        default_effort: Some("high".into()),
                    },
                    reasoning_efforts: codex_efforts,
                    default_effort: Some("high".into()),
                    supports_fast: true,
                    sub_provider: Some("OpenAI".into()),
                    is_default: false,
                    is_legacy: false,
                    enabled: true,
                },
                ModelVm {
                    id: "o3".into(),
                    label: "o3".into(),
                    short_label: "o3".into(),
                    provider_id: "codex".into(),
                    favorite: false,
                    visible: true,
                    capabilities: ModelCapabilitiesVm {
                        supports_effort: true,
                        supports_fast: false,
                        supports_vision: true,
                        context_window: 200_000,
                        reasoning_efforts: std_efforts.clone(),
                        default_effort: Some("medium".into()),
                    },
                    reasoning_efforts: std_efforts.clone(),
                    default_effort: Some("medium".into()),
                    supports_fast: false,
                    sub_provider: Some("OpenAI".into()),
                    is_default: false,
                    is_legacy: true,
                    enabled: true,
                },
            ],
        },
        ProviderVm {
            id: "claude".into(),
            name: "Claude Code".into(),
            kind: "claude".into(),
            status: ProviderHealthStatus::Ready,
            binary_path: "C:/Users/ctyja/.local/bin/claude.exe".into(),
            home_dir: "C:/Users/ctyja/.claude".into(),
            shadow_home: String::new(),
            launch_args: String::new(),
            env_vars: Vec::new(),
            last_checked: "25m ago".into(),
            version: Some("2.1.40".into()),
            auth_label: "Authenticated".into(),
            auth_detail: "Claude Max subscription".into(),
            installed: true,
            enabled: true,
            default_model: Some("claude-sonnet-4-6".into()),
            models: vec![
                ModelVm {
                    id: "claude-opus-4-6".into(),
                    label: "Claude Opus 4.6".into(),
                    short_label: "Opus 4.6".into(),
                    provider_id: "claude".into(),
                    favorite: true,
                    visible: true,
                    capabilities: ModelCapabilitiesVm {
                        supports_effort: true,
                        supports_fast: false,
                        supports_vision: true,
                        context_window: 200_000,
                        reasoning_efforts: claude_efforts.clone(),
                        default_effort: Some("high".into()),
                    },
                    reasoning_efforts: claude_efforts.clone(),
                    default_effort: Some("high".into()),
                    supports_fast: false,
                    sub_provider: Some("Anthropic".into()),
                    is_default: false,
                    is_legacy: false,
                    enabled: true,
                },
                ModelVm {
                    id: "claude-sonnet-4-6".into(),
                    label: "Claude Sonnet 4.6".into(),
                    short_label: "Sonnet 4.6".into(),
                    provider_id: "claude".into(),
                    favorite: true,
                    visible: true,
                    capabilities: ModelCapabilitiesVm {
                        supports_effort: true,
                        supports_fast: true,
                        supports_vision: true,
                        context_window: 200_000,
                        reasoning_efforts: claude_efforts.clone(),
                        default_effort: Some("high".into()),
                    },
                    reasoning_efforts: claude_efforts,
                    default_effort: Some("high".into()),
                    supports_fast: true,
                    sub_provider: Some("Anthropic".into()),
                    is_default: true,
                    is_legacy: false,
                    enabled: true,
                },
                ModelVm {
                    id: "claude-haiku-4-5".into(),
                    label: "Claude Haiku 4.5".into(),
                    short_label: "Haiku 4.5".into(),
                    provider_id: "claude".into(),
                    favorite: false,
                    visible: true,
                    capabilities: ModelCapabilitiesVm {
                        supports_effort: false,
                        supports_fast: true,
                        supports_vision: true,
                        context_window: 200_000,
                        reasoning_efforts: Vec::new(),
                        default_effort: None,
                    },
                    reasoning_efforts: Vec::new(),
                    default_effort: None,
                    supports_fast: true,
                    sub_provider: Some("Anthropic".into()),
                    is_default: false,
                    is_legacy: false,
                    enabled: true,
                },
            ],
        },
        ProviderVm {
            id: "antigravity".into(),
            name: "Antigravity".into(),
            kind: "antigravity".into(),
            status: ProviderHealthStatus::Ready,
            binary_path: "C:/Users/ctyja/.local/bin/agy.exe".into(),
            home_dir: "C:/Users/ctyja/.gemini/antigravity-cli".into(),
            shadow_home: String::new(),
            launch_args: String::new(),
            env_vars: Vec::new(),
            last_checked: "25m ago".into(),
            version: Some("2.0.14".into()),
            auth_label: "Authenticated".into(),
            auth_detail: "Google OAuth".into(),
            installed: true,
            enabled: true,
            default_model: Some("gemini-2.5-pro".into()),
            models: vec![
                ModelVm {
                    id: "gemini-2.5-pro".into(),
                    label: "Gemini 2.5 Pro".into(),
                    short_label: "Gemini 2.5 Pro".into(),
                    provider_id: "antigravity".into(),
                    favorite: false,
                    visible: true,
                    capabilities: ModelCapabilitiesVm {
                        supports_effort: true,
                        supports_fast: false,
                        supports_vision: true,
                        context_window: 1_000_000,
                        reasoning_efforts: std_efforts.clone(),
                        default_effort: Some("medium".into()),
                    },
                    reasoning_efforts: std_efforts.clone(),
                    default_effort: Some("medium".into()),
                    supports_fast: false,
                    sub_provider: Some("Google".into()),
                    is_default: true,
                    is_legacy: false,
                    enabled: true,
                },
                ModelVm {
                    id: "gemini-2.5-flash".into(),
                    label: "Gemini 2.5 Flash".into(),
                    short_label: "Gemini 2.5 Flash".into(),
                    provider_id: "antigravity".into(),
                    favorite: false,
                    visible: true,
                    capabilities: ModelCapabilitiesVm {
                        supports_effort: false,
                        supports_fast: true,
                        supports_vision: true,
                        context_window: 1_000_000,
                        reasoning_efforts: Vec::new(),
                        default_effort: None,
                    },
                    reasoning_efforts: Vec::new(),
                    default_effort: None,
                    supports_fast: true,
                    sub_provider: Some("Google".into()),
                    is_default: false,
                    is_legacy: false,
                    enabled: true,
                },
            ],
        },
        ProviderVm {
            id: "cursor".into(),
            name: "Cursor".into(),
            kind: "cursor".into(),
            status: ProviderHealthStatus::Ready,
            binary_path: "C:/Users/ctyja/.local/bin/cursor-agent.exe".into(),
            home_dir: "C:/Users/ctyja/.cursor".into(),
            shadow_home: String::new(),
            launch_args: String::new(),
            env_vars: Vec::new(),
            last_checked: "25m ago".into(),
            version: Some("0.49.2".into()),
            auth_label: "Authenticated".into(),
            auth_detail: "Cursor Pro".into(),
            installed: true,
            enabled: true,
            default_model: Some("cursor-auto".into()),
            models: vec![ModelVm {
                id: "cursor-auto".into(),
                label: "Auto".into(),
                short_label: "Auto".into(),
                provider_id: "cursor".into(),
                favorite: false,
                visible: true,
                capabilities: ModelCapabilitiesVm {
                    supports_effort: false,
                    supports_fast: true,
                    supports_vision: true,
                    context_window: 200_000,
                    reasoning_efforts: Vec::new(),
                    default_effort: None,
                },
                reasoning_efforts: Vec::new(),
                default_effort: None,
                supports_fast: true,
                sub_provider: Some("Cursor".into()),
                is_default: true,
                is_legacy: false,
                enabled: true,
            }],
        },
        ProviderVm {
            id: "opencode".into(),
            name: "OpenCode".into(),
            kind: "opencode".into(),
            status: ProviderHealthStatus::Ready,
            binary_path: "C:/Users/ctyja/.local/bin/opencode.exe".into(),
            home_dir: "C:/Users/ctyja/.opencode".into(),
            shadow_home: String::new(),
            launch_args: String::new(),
            env_vars: Vec::new(),
            last_checked: "25m ago".into(),
            version: Some("0.4.18".into()),
            auth_label: "Authenticated".into(),
            auth_detail: "Local config".into(),
            installed: true,
            enabled: true,
            default_model: Some("opencode/gpt-5.4".into()),
            models: vec![ModelVm {
                id: "opencode/gpt-5.4".into(),
                label: "GPT-5.4".into(),
                short_label: "GPT-5.4".into(),
                provider_id: "opencode".into(),
                favorite: false,
                visible: true,
                capabilities: ModelCapabilitiesVm {
                    supports_effort: true,
                    supports_fast: false,
                    supports_vision: true,
                    context_window: 256_000,
                    reasoning_efforts: std_efforts,
                    default_effort: Some("medium".into()),
                },
                reasoning_efforts: vec![
                    "low".to_string(),
                    "medium".to_string(),
                    "high".to_string(),
                ],
                default_effort: Some("medium".into()),
                supports_fast: false,
                sub_provider: Some("OpenAI".into()),
                is_default: true,
                is_legacy: false,
                enabled: true,
            }],
        },
        ProviderVm {
            id: "copilot".into(),
            name: "GitHub Copilot".into(),
            kind: "copilot".into(),
            status: ProviderHealthStatus::NotInstalled,
            binary_path: String::new(),
            home_dir: String::new(),
            shadow_home: String::new(),
            launch_args: String::new(),
            env_vars: Vec::new(),
            last_checked: "25m ago".into(),
            version: None,
            auth_label: "Not installed".into(),
            auth_detail: "Install `copilot` CLI to enable".into(),
            installed: false,
            enabled: false,
            default_model: None,
            models: Vec::new(),
        },
    ]
}

fn sample_projects() -> Vec<ProjectVm> {
    vec![
        ProjectVm {
            id: "project-r4code".into(),
            name: "r4code".into(),
            path: "C:/Users/ctyja/workspace/r4code".into(),
            monogram: "R4".into(),
            color_hue: 150,
            default_branch: "main".into(),
            default_env_mode: WorkspaceEnvMode::Local,
            pinned: true,
            archived: false,
            expanded: true,
            environment_id: "local".into(),
            scripts: vec![
                ProjectScriptVm {
                    id: "script-test".into(),
                    name: "Test".into(),
                    command: "cargo test".into(),
                    run_on_worktree_create: false,
                    running: false,
                },
                ProjectScriptVm {
                    id: "script-dev".into(),
                    name: "Run".into(),
                    command: "cargo run".into(),
                    run_on_worktree_create: false,
                    running: false,
                },
                ProjectScriptVm {
                    id: "script-lint".into(),
                    name: "Clippy".into(),
                    command: "cargo clippy".into(),
                    run_on_worktree_create: false,
                    running: false,
                },
            ],
        },
        ProjectVm {
            id: "project-api-service".into(),
            name: "api-service".into(),
            path: "C:/Users/ctyja/workspace/api-service".into(),
            monogram: "AS".into(),
            color_hue: 38,
            default_branch: "main".into(),
            default_env_mode: WorkspaceEnvMode::Local,
            pinned: false,
            archived: false,
            expanded: true,
            environment_id: "local".into(),
            scripts: Vec::new(),
        },
        ProjectVm {
            id: "project-docs-site".into(),
            name: "docs-site".into(),
            path: "C:/Users/ctyja/workspace/docs-site".into(),
            monogram: "DS".into(),
            color_hue: 162,
            default_branch: "main".into(),
            default_env_mode: WorkspaceEnvMode::Local,
            pinned: false,
            archived: false,
            expanded: true,
            environment_id: "local".into(),
            scripts: Vec::new(),
        },
    ]
}

fn sample_diff_files() -> Vec<DiffFileVm> {
    vec![
        DiffFileVm {
            path: "src/ui/sidebar/mod.rs".into(),
            old_path: None,
            status: DiffFileStatus::Modified,
            additions: 14,
            deletions: 4,
            staged: false,
            collapsed: false,
            is_test_file: false,
            raw_patch: "@@ -12,8 +12,14 @@ pub const DEFAULT_SIDEBAR_WIDTH: f32 = 256.0;\n pub const MIN_SIDEBAR_WIDTH: f32 = 220.0;\n pub const MAX_SIDEBAR_WIDTH: f32 = 420.0;\n-pub fn apply_drag(raw: f32) -> f32 {\n-    raw\n+pub fn clamp_sidebar_width(raw: f32) -> f32 {\n+    raw.clamp(MIN_SIDEBAR_WIDTH, MAX_SIDEBAR_WIDTH)\n }\n+\n+pub fn persist_sidebar_width(cfg: &mut AppConfig, width: f32) {\n+    cfg.sidebar_width = clamp_sidebar_width(width);\n+    let _ = cfg.save();\n+}\n".into(),
            hunks: vec![DiffHunkVm {
                header: "@@ -12,8 +12,14 @@ pub const DEFAULT_SIDEBAR_WIDTH: f32 = 256.0;".into(),
                lines: vec![
                    DiffLineVm {
                        kind: DiffLineKind::Context,
                        old_line: Some(12),
                        new_line: Some(12),
                        text: "pub const MIN_SIDEBAR_WIDTH: f32 = 220.0;".into(),
                    },
                    DiffLineVm {
                        kind: DiffLineKind::Context,
                        old_line: Some(13),
                        new_line: Some(13),
                        text: "pub const MAX_SIDEBAR_WIDTH: f32 = 420.0;".into(),
                    },
                    DiffLineVm {
                        kind: DiffLineKind::Removed,
                        old_line: Some(15),
                        new_line: None,
                        text: "pub fn apply_drag(raw: f32) -> f32 {".into(),
                    },
                    DiffLineVm {
                        kind: DiffLineKind::Removed,
                        old_line: Some(16),
                        new_line: None,
                        text: "    raw".into(),
                    },
                    DiffLineVm {
                        kind: DiffLineKind::Added,
                        old_line: None,
                        new_line: Some(15),
                        text: "pub fn clamp_sidebar_width(raw: f32) -> f32 {".into(),
                    },
                    DiffLineVm {
                        kind: DiffLineKind::Added,
                        old_line: None,
                        new_line: Some(16),
                        text: "    raw.clamp(MIN_SIDEBAR_WIDTH, MAX_SIDEBAR_WIDTH)".into(),
                    },
                    DiffLineVm {
                        kind: DiffLineKind::Context,
                        old_line: Some(17),
                        new_line: Some(17),
                        text: "}".into(),
                    },
                    DiffLineVm {
                        kind: DiffLineKind::Added,
                        old_line: None,
                        new_line: Some(18),
                        text: "".into(),
                    },
                    DiffLineVm {
                        kind: DiffLineKind::Added,
                        old_line: None,
                        new_line: Some(19),
                        text: "pub fn persist_sidebar_width(cfg: &mut AppConfig, width: f32) {".into(),
                    },
                    DiffLineVm {
                        kind: DiffLineKind::Added,
                        old_line: None,
                        new_line: Some(20),
                        text: "    cfg.sidebar_width = clamp_sidebar_width(width);".into(),
                    },
                    DiffLineVm {
                        kind: DiffLineKind::Added,
                        old_line: None,
                        new_line: Some(21),
                        text: "    let _ = cfg.save();".into(),
                    },
                    DiffLineVm {
                        kind: DiffLineKind::Added,
                        old_line: None,
                        new_line: Some(22),
                        text: "}".into(),
                    },
                ],
            }],
        },
        DiffFileVm {
            path: "src/ui/shell.rs".into(),
            old_path: None,
            status: DiffFileStatus::Modified,
            additions: 3,
            deletions: 0,
            staged: false,
            collapsed: false,
            is_test_file: false,
            raw_patch: "@@ -40,6 +40,9 @@ impl ShellState {\n     pub fn handle_key(&mut self, key: KeyEvent) {\n+        if key.cmd && key.code == KeyCode::B {\n+            self.sidebar_collapsed = !self.sidebar_collapsed;\n+        }\n     }\n }\n".into(),
            hunks: vec![DiffHunkVm {
                header: "@@ -40,6 +40,9 @@ impl ShellState {".into(),
                lines: vec![
                    DiffLineVm {
                        kind: DiffLineKind::Context,
                        old_line: Some(41),
                        new_line: Some(41),
                        text: "    pub fn handle_key(&mut self, key: KeyEvent) {".into(),
                    },
                    DiffLineVm {
                        kind: DiffLineKind::Added,
                        old_line: None,
                        new_line: Some(42),
                        text: "        if key.cmd && key.code == KeyCode::B {".into(),
                    },
                    DiffLineVm {
                        kind: DiffLineKind::Added,
                        old_line: None,
                        new_line: Some(43),
                        text: "            self.sidebar_collapsed = !self.sidebar_collapsed;".into(),
                    },
                    DiffLineVm {
                        kind: DiffLineKind::Added,
                        old_line: None,
                        new_line: Some(44),
                        text: "        }".into(),
                    },
                    DiffLineVm {
                        kind: DiffLineKind::Context,
                        old_line: Some(42),
                        new_line: Some(45),
                        text: "    }".into(),
                    },
                    DiffLineVm {
                        kind: DiffLineKind::Context,
                        old_line: Some(43),
                        new_line: Some(46),
                        text: "}".into(),
                    },
                ],
            }],
        },
    ]
}

fn build_active_chat_base(state: &mut UiState, appearance: AppearanceMode, scene_name: &str) {
    *state = UiState::default();
    state.active_scene = scene_name.to_string();
    state.settings.theme_preset = ThemePreset::Stock;
    state.settings.appearance = appearance;
    state.providers = sample_providers();
    state.projects = sample_projects();
    state.sidebar_pane.set_open(true);
    state.thread_details_open = true;
    state.right_panel_open = false;

    let active_id = "thread-active".to_string();
    state.threads = vec![
        ThreadVm {
            id: active_id.clone(),
            project_id: Some("project-r4code".into()),
            parent_thread_id: None,
            title: "Sidebar resize handle & Cmd+B shortcut".into(),
            provider_id: "claude".into(),
            model_label: "Sonnet 4.6".into(),
            branch: Some("feat/sidebar-resize".into()),
            worktree_path: None,
            environment_label: Some("Local".into()),
            relative_time: "now".into(),
            elapsed_working: None,
            unread: false,
            pinned: false,
            settled: false,
            archived: false,
            is_draft: false,
            is_subagent: false,
            snoozed_until: None,
            has_running_terminal: false,
            pr_badge: None,
            status: ThreadStatus::Idle,
            search_snippet: None,
        },
        ThreadVm {
            id: "thread-approval".into(),
            project_id: Some("project-r4code".into()),
            parent_thread_id: None,
            title: "WebSocket RPC transport migration".into(),
            provider_id: "codex".into(),
            model_label: "GPT-5.4".into(),
            branch: Some("feat/ws-rpc".into()),
            worktree_path: None,
            environment_label: Some("Local".into()),
            relative_time: "now".into(),
            elapsed_working: None,
            unread: false,
            pinned: false,
            settled: false,
            archived: false,
            is_draft: false,
            is_subagent: false,
            snoozed_until: None,
            has_running_terminal: false,
            pr_badge: None,
            status: ThreadStatus::PendingApproval,
            search_snippet: None,
        },
        ThreadVm {
            id: "thread-auth".into(),
            project_id: Some("project-api-service".into()),
            parent_thread_id: None,
            title: "Audit bearer token rotation".into(),
            provider_id: "codex".into(),
            model_label: "GPT-5.4".into(),
            branch: Some("fix/token-rotation".into()),
            worktree_path: None,
            environment_label: Some("Local".into()),
            relative_time: "32m".into(),
            elapsed_working: None,
            unread: false,
            pinned: false,
            settled: false,
            archived: false,
            is_draft: false,
            is_subagent: false,
            snoozed_until: None,
            has_running_terminal: false,
            pr_badge: None,
            status: ThreadStatus::Idle,
            search_snippet: None,
        },
        ThreadVm {
            id: "thread-docs".into(),
            project_id: Some("project-docs-site".into()),
            parent_thread_id: None,
            title: "Windows quickstart guide".into(),
            provider_id: "claude".into(),
            model_label: "Sonnet 4.6".into(),
            branch: Some("docs/windows".into()),
            worktree_path: None,
            environment_label: Some("Local".into()),
            relative_time: "2h".into(),
            elapsed_working: None,
            unread: false,
            pinned: false,
            settled: false,
            archived: false,
            is_draft: false,
            is_subagent: false,
            snoozed_until: None,
            has_running_terminal: false,
            pr_badge: None,
            status: ThreadStatus::Idle,
            search_snippet: None,
        },
    ];

    state.active_thread_id = Some(active_id.clone());

    let timeline = vec![
        TimelineEntryVm::UserMessage(UserMessageVm {
            id: "msg-u1".into(),
            text: "Refactor the sidebar resize handle to clamp widths between 220px and 420px and persist to settings.".into(),
            timestamp: "13:38".into(),
            chips: Vec::new(),
            images: Vec::new(),
            checkpoint_id: Some("chk-001".into()),
            automation_source: None,
        }),
        TimelineEntryVm::WorkLogGroup(WorkLogGroupVm {
            id: "wl-1".into(),
            thinking_label: Some("Worked for 1ms".into()),
            reasoning_text: Some(
                "Checking `src/ui/sidebar/mod.rs` and `src/config/mod.rs` to find where sidebar width is persisted and clamped during pointer drag events.".into(),
            ),
            reasoning_expanded: false,
            collapsed: true,
            items: vec![
                WorkLogItemVm {
                    id: "item-cmd-1".into(),
                    kind: ToolKind::Shell,
                    summary: "cargo test --lib sidebar".into(),
                    status: WorkStatus::Succeeded,
                    duration_label: "1ms".into(),
                    command_or_path: Some("cargo test --lib sidebar".into()),
                    output: Some("running 6 tests\ntest ui::sidebar::tests::clamps_width ... ok\ntest result: ok. 6 passed; 0 failed".into()),
                    has_diff: false,
                    expanded: false,
                },
                WorkLogItemVm {
                    id: "item-fc-1".into(),
                    kind: ToolKind::Edit,
                    summary: "src/ui/sidebar/mod.rs (+14 -4)".into(),
                    status: WorkStatus::Succeeded,
                    duration_label: "1ms".into(),
                    command_or_path: Some("src/ui/sidebar/mod.rs".into()),
                    output: None,
                    has_diff: true,
                    expanded: false,
                },
            ],
        }),
        TimelineEntryVm::AssistantMessage(AssistantMessageVm {
            id: "msg-a1".into(),
            markdown: "I updated the sidebar resize logic and added persistence:\n\n- Clamped drag width using `width.clamp(220.0, 420.0)` in `src/ui/sidebar/mod.rs`\n- Persisted `sidebar_width` via `AppConfig::save()` on pointer release\n- Added unit tests covering min/max clamping bounds\n\n```rust\npub fn clamp_sidebar_width(raw: f32) -> f32 {\n    raw.clamp(MIN_SIDEBAR_WIDTH, MAX_SIDEBAR_WIDTH)\n}\n```\n\nAll 6 sidebar unit tests pass.".into(),
            provider_label: "Claude Code".into(),
            model_label: "Sonnet 4.6".into(),
            duration_label: "1ms".into(),
            tokens_label: "1.2k tokens".into(),
            timestamp: "13:38".into(),
            streaming: false,
        }),
        TimelineEntryVm::UserMessage(UserMessageVm {
            id: "msg-u2".into(),
            text: "Also add keyboard shortcut Cmd+B to toggle the sidebar cleanly.".into(),
            timestamp: "13:38".into(),
            chips: Vec::new(),
            images: Vec::new(),
            checkpoint_id: Some("chk-002".into()),
            automation_source: None,
        }),
        TimelineEntryVm::AssistantMessage(AssistantMessageVm {
            id: "msg-a2".into(),
            markdown: "Done! `Cmd+B` / `Ctrl+B` now toggles `sidebar_collapsed` in the root keybinding dispatcher while preserving the last non-collapsed width.".into(),
            provider_label: "Claude Code".into(),
            model_label: "Sonnet 4.6".into(),
            duration_label: "1ms".into(),
            tokens_label: "0.4k tokens".into(),
            timestamp: "13:38".into(),
            streaming: false,
        }),
    ];
    state.timeline_by_thread.insert(active_id, timeline);

    state.composer.provider_id = "claude".into();
    state.composer.model_id = "claude-sonnet-4-6".into();
    state.composer.model_label = "Sonnet 4.6".into();
    state.composer.effort = ReasoningEffort::High;
    state.composer.permission_mode = PermissionMode::ApprovalRequired;
    state.composer.interaction_mode = InteractionMode::Default;
    state.composer.env_mode = WorkspaceEnvMode::Local;
    state.composer.environment_label = "Local".into();
    state.composer.branch = "feat/sidebar-resize".into();
    state.composer.available_branches = vec![
        "feat/sidebar-resize".into(),
        "main".into(),
        "feat/ws-rpc".into(),
    ];
    state.composer.prompt.clear();

    state.thread_details = ThreadDetailsVm {
        workspace_path: "C:/Users/ctyja/workspace/r4code".into(),
        favorite_editor: "VS Code".into(),
        branch: "feat/sidebar-resize".into(),
        linked_prs: Vec::new(),
        git_changed_files: 2,
        git_additions: 17,
        git_deletions: 4,
        git_ahead: 2,
        git_behind: 0,
        scripts: state.projects[0].scripts.clone(),
        tasks: Vec::new(),
        parent_thread: None,
        child_threads: Vec::new(),
        session_tokens: 48_000,
        session_cost_usd: 0.14,
        context_used: 48_000,
        context_max: 200_000,
        cpu_pct: 14.0,
        ram_used_gb: 12.1,
        ram_total_gb: 32.0,
        disk_free_gb: 184.0,
        host_pressure: None,
    };
}

// --- The 11 Parity Scenes ---

/// Scene 1: `empty-welcome`
pub fn apply_empty_welcome(state: &mut UiState) {
    *state = UiState::default();
    state.active_scene = "empty-welcome".into();
    state.settings.theme_preset = ThemePreset::Stock;
    state.settings.appearance = AppearanceMode::Dark;
    state.sidebar_pane.set_open(true);
    state.providers = sample_providers();
    state.projects.clear();
    state.threads.clear();
    state.active_thread_id = None;
}

/// Scene 2: `active-chat-dark`
pub fn apply_active_chat_dark(state: &mut UiState) {
    build_active_chat_base(state, AppearanceMode::Dark, "active-chat-dark");
}

/// Scene 3: `active-chat-light`
pub fn apply_active_chat_light(state: &mut UiState) {
    build_active_chat_base(state, AppearanceMode::Light, "active-chat-light");
}

/// Scene 4: `approval-and-plan`
pub fn apply_approval_and_plan(state: &mut UiState) {
    build_active_chat_base(state, AppearanceMode::Dark, "approval-and-plan");
    let thread_id = "thread-approval".to_string();
    state.active_thread_id = Some(thread_id.clone());
    state.composer.provider_id = "codex".into();
    state.composer.model_id = "gpt-5.4".into();
    state.composer.model_label = "GPT-5.4".into();
    state.composer.interaction_mode = InteractionMode::Plan;
    state.composer.branch = "feat/ws-rpc".into();
    state.thread_details.branch = "feat/ws-rpc".into();
    state.thread_details.tasks = vec![
        AgentTaskVm {
            id: "step-1".into(),
            title: "Define WsRpcFrame schema and codec".into(),
            status: AgentTaskStatus::Completed,
        },
        AgentTaskVm {
            id: "step-2".into(),
            title: "Implement sequence cursor resumption".into(),
            status: AgentTaskStatus::InProgress,
        },
        AgentTaskVm {
            id: "step-3".into(),
            title: "Run integration test suite".into(),
            status: AgentTaskStatus::Pending,
        },
    ];

    state.timeline_by_thread.insert(
        thread_id,
        vec![
            TimelineEntryVm::UserMessage(UserMessageVm {
                id: "msg-app-u1".into(),
                text: "Plan the WebSocket RPC transport migration and run the integration test suite.".into(),
                timestamp: "13:38".into(),
                chips: Vec::new(),
                images: Vec::new(),
                checkpoint_id: None,
                automation_source: None,
            }),
            TimelineEntryVm::ProposedPlan(ProposedPlanVm {
                id: "plan-1".into(),
                title: "RPC Transport Migration Plan".into(),
                markdown: "1. Replace ad-hoc JSON-RPC framing with typed `WsRpcFrame` envelopes\n2. Add reconnect backoff with sequence cursor resumption\n3. Verify stream backpressure under 10k events/sec\n4. Run full end-to-end parity suite".into(),
                expanded: true,
                implemented: false,
            }),
            TimelineEntryVm::PendingApproval(ApprovalRequestVm {
                id: "req-approve-cmd".into(),
                tool_kind: ToolKind::Shell,
                title: "Waiting for approval".into(),
                command_or_path: "cargo test --workspace -- --nocapture".into(),
                detail: "Run workspace integration tests to validate RPC reconnect behavior".into(),
                options: vec![
                    ApprovalOptionVm {
                        id: "decline".into(),
                        label: "Decline".into(),
                        primary: false,
                        destructive: true,
                    },
                    ApprovalOptionVm {
                        id: "accept".into(),
                        label: "Approve".into(),
                        primary: true,
                        destructive: false,
                    },
                    ApprovalOptionVm {
                        id: "accept_session".into(),
                        label: "More".into(),
                        primary: false,
                        destructive: false,
                    },
                ],
                process_exited: false,
            }),
        ],
    );
    state.composer.prompt.clear();
    state.composer.pending_user_input = None;
}

/// Scene 5: `diff-and-details`
pub fn apply_diff_and_details(state: &mut UiState) {
    build_active_chat_base(state, AppearanceMode::Dark, "diff-and-details");
    // Auto-hide Thread Details when Right Panel opens (exact t3code behavior).
    state.thread_details_open = false;
    state.right_panel_open = true;
    state.diff_show_tree = false;
    state.right_panel_tabs = vec![RightPanelTabVm {
        id: "tab-changes".into(),
        kind: RightPanelTabKind::Changes,
        title: "Diff".into(),
        icon_name: "git-branch".into(),
        target_ref: None,
    }];
    state.active_right_tab_id = Some("tab-changes".into());
    state.diff_files = sample_diff_files();
}

fn ansi_line(segments: &[(&str, TerminalColorVm, bool)]) -> Vec<TerminalCellVm> {
    let mut out = Vec::new();
    for &(text, fg, bold) in segments {
        for ch in text.chars() {
            out.push(TerminalCellVm {
                ch,
                fg,
                bg: TerminalColorVm::Default,
                bold,
                italic: false,
                underline: false,
                inverse: false,
            });
        }
    }
    out
}

/// Scene 6: `files-and-terminal`
pub fn apply_files_and_terminal(state: &mut UiState) {
    build_active_chat_base(state, AppearanceMode::Dark, "files-and-terminal");
    state.thread_details_open = false;
    state.right_panel_open = true;
    state.right_panel_tabs = vec![
        RightPanelTabVm {
            id: "tab-files".into(),
            kind: RightPanelTabKind::Files,
            title: "Files".into(),
            icon_name: "folder-tree".into(),
            target_ref: None,
        },
        RightPanelTabVm {
            id: "tab-sidebar-mod-rs".into(),
            kind: RightPanelTabKind::FilePreview,
            title: "mod.rs".into(),
            icon_name: "rust-file".into(),
            target_ref: Some("src/ui/sidebar/mod.rs".into()),
        },
    ];
    state.active_right_tab_id = Some("tab-sidebar-mod-rs".into());
    state.file_tree = vec![
        FileNodeVm {
            path: "Cargo.toml".into(),
            name: "Cargo.toml".into(),
            depth: 0,
            is_dir: false,
            expanded: false,
            ignored: false,
            git_status: None,
        },
        FileNodeVm {
            path: "README.md".into(),
            name: "README.md".into(),
            depth: 0,
            is_dir: false,
            expanded: false,
            ignored: false,
            git_status: None,
        },
        FileNodeVm {
            path: "src".into(),
            name: "src".into(),
            depth: 0,
            is_dir: true,
            expanded: true,
            ignored: false,
            git_status: None,
        },
        FileNodeVm {
            path: "src/main.rs".into(),
            name: "main.rs".into(),
            depth: 1,
            is_dir: false,
            expanded: false,
            ignored: false,
            git_status: None,
        },
        FileNodeVm {
            path: "src/ui".into(),
            name: "ui".into(),
            depth: 1,
            is_dir: true,
            expanded: true,
            ignored: false,
            git_status: None,
        },
        FileNodeVm {
            path: "src/ui/shell.rs".into(),
            name: "shell.rs".into(),
            depth: 2,
            is_dir: false,
            expanded: false,
            ignored: false,
            git_status: Some(DiffFileStatus::Modified),
        },
        FileNodeVm {
            path: "src/ui/sidebar".into(),
            name: "sidebar".into(),
            depth: 2,
            is_dir: true,
            expanded: true,
            ignored: false,
            git_status: None,
        },
        FileNodeVm {
            path: "src/ui/sidebar/mod.rs".into(),
            name: "mod.rs".into(),
            depth: 3,
            is_dir: false,
            expanded: false,
            ignored: false,
            git_status: Some(DiffFileStatus::Modified),
        },
        FileNodeVm {
            path: "src/ui/timeline.rs".into(),
            name: "timeline.rs".into(),
            depth: 2,
            is_dir: false,
            expanded: false,
            ignored: false,
            git_status: None,
        },
        FileNodeVm {
            path: "src/ui/composer.rs".into(),
            name: "composer.rs".into(),
            depth: 2,
            is_dir: false,
            expanded: false,
            ignored: false,
            git_status: None,
        },
    ];
    state.file_preview = Some(FilePreviewVm {
        path: "src/ui/sidebar/mod.rs".into(),
        language: Some("rust".into()),
        kind: FilePreviewKind::Code,
        content: "pub const DEFAULT_SIDEBAR_WIDTH: f32 = 256.0;\npub const MIN_SIDEBAR_WIDTH: f32 = 220.0;\npub const MAX_SIDEBAR_WIDTH: f32 = 420.0;\n\npub fn clamp_sidebar_width(raw: f32) -> f32 {\n    raw.clamp(MIN_SIDEBAR_WIDTH, MAX_SIDEBAR_WIDTH)\n}\n".into(),
        highlight_line: Some(5),
        render_markdown_preview: false,
        size_bytes: 214,
    });

    state.terminal_open = true;
    state.terminal_tabs = vec![TerminalTabVm {
        id: "default".into(),
        title: "Terminal".into(),
        running: true,
        split_vertical: false,
        panes: vec![TerminalPaneVm {
            id: "pane-default".into(),
            title: "pwsh".into(),
            cwd: "C:/Users/ctyja/workspace/r4code".into(),
            running: true,
            grid: TerminalGridVm {
                rows: 10,
                cols: 96,
                cursor_row: 3,
                cursor_col: 2,
                cursor_visible: true,
                lines: vec![
                    ansi_line(&[
                        ("$ ", TerminalColorVm::Ansi(6), true),
                        ("cargo test --lib", TerminalColorVm::Default, false),
                    ]),
                    ansi_line(&[("running 141 tests", TerminalColorVm::Default, false)]),
                    ansi_line(&[
                        ("test result: ", TerminalColorVm::Default, false),
                        ("ok", TerminalColorVm::Ansi(10), true),
                        (". 141 passed; 0 failed", TerminalColorVm::Default, false),
                    ]),
                    ansi_line(&[("$ ", TerminalColorVm::Ansi(6), true)]),
                ],
            },
        }],
    }];
    state.active_terminal_tab_id = Some("default".into());
}

/// Scene 7: `command-palette`
pub fn apply_command_palette(state: &mut UiState) {
    build_active_chat_base(state, AppearanceMode::Dark, "command-palette");
    state.command_palette.open = true;
    state.command_palette.mode = CommandPaletteMode::Commands;
    state.command_palette.query.clear();
    state.command_palette.selected_index = 0;
    state.command_palette.items = vec![
        CommandPaletteItemVm {
            id: "cmd-new-thread".into(),
            group: "Commands".into(),
            label: "New Thread".into(),
            detail: None,
            icon_name: "square-pen".into(),
            shortcut: Some("Ctrl+Shift+N".into()),
        },
        CommandPaletteItemVm {
            id: "cmd-toggle-diff".into(),
            group: "Commands".into(),
            label: "Toggle Diff Panel".into(),
            detail: None,
            icon_name: "git-branch".into(),
            shortcut: Some("Ctrl+D".into()),
        },
        CommandPaletteItemVm {
            id: "cmd-toggle-terminal".into(),
            group: "Commands".into(),
            label: "Toggle Terminal".into(),
            detail: None,
            icon_name: "terminal".into(),
            shortcut: Some("Ctrl+J".into()),
        },
        CommandPaletteItemVm {
            id: "cmd-open-settings".into(),
            group: "Commands".into(),
            label: "Open Settings".into(),
            detail: None,
            icon_name: "settings".into(),
            shortcut: Some("Ctrl+,".into()),
        },
        CommandPaletteItemVm {
            id: "cmd-change-theme".into(),
            group: "Commands".into(),
            label: "Change Theme".into(),
            detail: None,
            icon_name: "paintbrush".into(),
            shortcut: Some("Ctrl+Alt+A".into()),
        },
        CommandPaletteItemVm {
            id: "thread-active".into(),
            group: "Threads".into(),
            label: "Sidebar resize handle & Cmd+B shortcut".into(),
            detail: Some("r4code".into()),
            icon_name: "messages-square".into(),
            shortcut: None,
        },
        CommandPaletteItemVm {
            id: "thread-approval".into(),
            group: "Threads".into(),
            label: "WebSocket RPC transport migration".into(),
            detail: Some("r4code".into()),
            icon_name: "messages-square".into(),
            shortcut: None,
        },
    ];
}

/// Scene 8: `model-picker`
pub fn apply_model_picker(state: &mut UiState) {
    build_active_chat_base(state, AppearanceMode::Dark, "model-picker");
    state.composer.provider_id = "codex".into();
    state.composer.model_id = "gpt-5.4".into();
    state.composer.model_label = "GPT-5.4".into();
    state.composer.effort = ReasoningEffort::High;
    state.composer_effort_id = "high".into();
    state.composer.model_picker_open = true;
    state.composer.model_picker_search.clear();
    state.composer.model_picker_provider_filter = Some("codex".into());
}

/// Scene 9: `settings-appearance`
pub fn apply_settings_appearance(state: &mut UiState) {
    build_active_chat_base(state, AppearanceMode::Dark, "settings-appearance");
    state.settings_open = true;
    state.settings.active_category = SettingsCategory::Appearance;
    state.settings.appearance = AppearanceMode::Dark;
    state.settings.theme_preset = ThemePreset::Stock;
    state.settings.keybindings = vec![
        KeybindingRowVm {
            command: "commandPalette.toggle".into(),
            label: "Open command palette".into(),
            chord: "Ctrl+K".into(),
            when_clause: None,
            customized: false,
        },
        KeybindingRowVm {
            command: "terminal.toggle".into(),
            label: "Toggle terminal drawer".into(),
            chord: "Ctrl+J".into(),
            when_clause: None,
            customized: false,
        },
        KeybindingRowVm {
            command: "sidebar.toggle".into(),
            label: "Toggle sidebar".into(),
            chord: "Ctrl+B".into(),
            when_clause: None,
            customized: false,
        },
    ];
}

/// Scene 10: `usage-view`
pub fn apply_usage_view(state: &mut UiState) {
    build_active_chat_base(state, AppearanceMode::Dark, "usage-view");
    state.usage_open = true;
    state.usage = UsageVm {
        metric: UsageMetric::Cost,
        period: UsagePeriod::Month,
        total_cost_usd: 8.87,
        total_sessions: 15,
        total_tokens: 3_521_000,
        input_tokens: 3_257_000,
        cache_read_tokens: 2_720_000,
        cache_write_tokens: 107_000,
        output_tokens: 154_000,
        cached_input_tokens: 2_720_000,
        uncached_input_tokens: 537_000,
        input_cost_usd: 1.92,
        cache_read_cost_usd: 2.45,
        cache_write_cost_usd: 0.68,
        output_cost_usd: 3.82,
        cache_savings_usd: 8.93,
        cached_pct: 83.5,
        env_filter: None,
        provider_filter: None,
        provider_shares: vec![
            UsageProviderShareVm {
                provider_id: "claude".into(),
                label: "Claude Code".into(),
                cost_usd: 6.22,
                tokens: 2_326_000,
                share_pct: 70.1,
                sessions: 9,
            },
            UsageProviderShareVm {
                provider_id: "codex".into(),
                label: "Codex".into(),
                cost_usd: 2.65,
                tokens: 1_194_000,
                share_pct: 29.9,
                sessions: 6,
            },
        ],
        daily_points: vec![
            UsageDailyPointVm { label: "Oct 30".into(), cost_usd: 0.0, tokens: 0, claude_cost_usd: 0.0, codex_cost_usd: 0.0 },
            UsageDailyPointVm { label: "Nov 06".into(), cost_usd: 0.0, tokens: 0, claude_cost_usd: 0.0, codex_cost_usd: 0.0 },
            UsageDailyPointVm { label: "Nov 14".into(), cost_usd: 0.0, tokens: 0, claude_cost_usd: 0.0, codex_cost_usd: 0.0 },
            UsageDailyPointVm { label: "Nov 22".into(), cost_usd: 0.0, tokens: 0, claude_cost_usd: 0.0, codex_cost_usd: 0.0 },
            UsageDailyPointVm { label: "Nov 25".into(), cost_usd: 0.0, tokens: 0, claude_cost_usd: 0.0, codex_cost_usd: 0.0 },
            UsageDailyPointVm { label: "Nov 26".into(), cost_usd: 1.84, tokens: 905_000, claude_cost_usd: 1.84, codex_cost_usd: 0.0 },
            UsageDailyPointVm { label: "Nov 27".into(), cost_usd: 2.65, tokens: 1_194_000, claude_cost_usd: 0.0, codex_cost_usd: 2.65 },
            UsageDailyPointVm { label: "Nov 28".into(), cost_usd: 4.38, tokens: 1_419_000, claude_cost_usd: 4.38, codex_cost_usd: 0.0 },
        ],
        model_rows: vec![
            UsageModelRowVm {
                provider_id: "claude".into(),
                model_label: "claude-opus-4-6".into(),
                input_tokens: 1_305_000,
                output_tokens: 52_000,
                cached_tokens: 1_120_000,
                cost_usd: 4.38,
            },
            UsageModelRowVm {
                provider_id: "codex".into(),
                model_label: "gpt-5.4".into(),
                input_tokens: 1_130_000,
                output_tokens: 64_000,
                cached_tokens: 920_000,
                cost_usd: 2.65,
            },
            UsageModelRowVm {
                provider_id: "claude".into(),
                model_label: "claude-sonnet-4-6".into(),
                input_tokens: 822_000,
                output_tokens: 38_000,
                cached_tokens: 680_000,
                cost_usd: 1.84,
            },
        ],
        limits: vec![
            UsageLimitVm {
                provider_label: "Claude Pro (5h window)".into(),
                window_label: "68% used".into(),
                used_pct: 68.0,
                resets_in: "Resets in 1h 42m".into(),
            },
            UsageLimitVm {
                provider_label: "Codex Weekly".into(),
                window_label: "34% used".into(),
                used_pct: 34.0,
                resets_in: "Resets Mon 00:00".into(),
            },
        ],
    };
}

/// Scene 11: `sidebar-folders`
pub fn apply_sidebar_folders(state: &mut UiState) {
    build_active_chat_base(state, AppearanceMode::Dark, "sidebar-folders");
    state.settings.sidebar_mode = SidebarMode::ProjectFolders;
    state.sidebar_search.clear();
    state.composer.model_picker_open = false;
}

/// Scene 12: `settings-providers`
pub fn apply_settings_providers(state: &mut UiState) {
    build_active_chat_base(state, AppearanceMode::Dark, "settings-providers");
    state.settings_open = true;
    state.settings.active_category = SettingsCategory::Providers;
    state.selected_settings_provider_id = Some("codex".into());
    state.load_settings_provider_edits("codex");
}

/// Scene 13: `usage-tokens`
pub fn apply_usage_tokens(state: &mut UiState) {
    apply_usage_view(state);
    state.active_scene = "usage-tokens".into();
    state.usage.metric = UsageMetric::Tokens;
}
