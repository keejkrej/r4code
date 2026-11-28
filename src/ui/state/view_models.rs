//! View-model structs and enums consumed by all Wave 3 Rune UI modules
//! (`shell`, `sidebar`, `timeline`, `composer`, `right_panel`, `terminal`, `overlays`).

use rune::TextEdit;
use serde::{Deserialize, Serialize};

use crate::ui::theme::{
    AppearanceMode, ChatWidth, DiffColorScheme, ThemePreset, ThreadStatusInputs, ThreadStatusKind,
    TypographyConfig, resolve_thread_status_pill,
};

/// Re-export `ThreadStatusKind` as `ThreadStatus` for ergonomic UI consumption.
pub type ThreadStatus = ThreadStatusKind;

// --- Projects & Environments ---

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct EnvironmentVm {
    pub id: String,
    pub label: String,
    pub is_local: bool,
    pub online: bool,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ProjectScriptVm {
    pub id: String,
    pub name: String,
    pub command: String,
    pub run_on_worktree_create: bool,
    pub running: bool,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ProjectVm {
    pub id: String,
    pub name: String,
    pub path: String,
    pub monogram: String,
    /// Accent hue in degrees (0..360) for project monogram badge.
    pub color_hue: u16,
    pub default_branch: String,
    pub default_env_mode: WorkspaceEnvMode,
    pub pinned: bool,
    pub archived: bool,
    pub expanded: bool,
    pub environment_id: String,
    pub scripts: Vec<ProjectScriptVm>,
}

// --- Sidebar & Threads ---

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum SidebarSectionKind {
    Drafts,
    Pinned,
    Active,
    Working,
    Snoozed,
    Settled,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct PrBadgeVm {
    pub number: u32,
    pub title: String,
    pub state: PrStateVm,
    pub checks_passed: bool,
    pub stack_count: u8,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum PrStateVm {
    Open,
    Draft,
    Merged,
    Closed,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ThreadVm {
    pub id: String,
    pub project_id: Option<String>,
    pub parent_thread_id: Option<String>,
    pub title: String,
    pub provider_id: String,
    pub model_label: String,
    pub branch: Option<String>,
    pub worktree_path: Option<String>,
    pub environment_label: Option<String>,
    pub relative_time: String,
    pub elapsed_working: Option<String>,
    pub unread: bool,
    pub pinned: bool,
    pub settled: bool,
    pub archived: bool,
    pub is_draft: bool,
    pub is_subagent: bool,
    pub snoozed_until: Option<String>,
    pub has_running_terminal: bool,
    pub pr_badge: Option<PrBadgeVm>,
    pub status: ThreadStatus,
    pub search_snippet: Option<String>,
}

impl ThreadVm {
    /// Compute status pill from raw boolean inputs in strict priority order.
    pub fn recompute_status(&mut self, inputs: ThreadStatusInputs) {
        self.status = resolve_thread_status_pill(inputs).unwrap_or(ThreadStatus::Idle);
    }

    /// Which Inbox section this thread belongs to.
    pub fn inbox_section(&self) -> SidebarSectionKind {
        if self.is_draft {
            SidebarSectionKind::Drafts
        } else if self.pinned {
            SidebarSectionKind::Pinned
        } else if self.snoozed_until.is_some() {
            SidebarSectionKind::Snoozed
        } else if self.settled {
            SidebarSectionKind::Settled
        } else if self.status == ThreadStatus::Working {
            SidebarSectionKind::Working
        } else {
            SidebarSectionKind::Active
        }
    }
}

// --- Conversation Timeline ---

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum ToolKind {
    Shell,
    Edit,
    Write,
    Read,
    Search,
    Web,
    Subagent,
    Mcp,
}

impl ToolKind {
    pub const fn icon_name(self) -> &'static str {
        match self {
            ToolKind::Shell => "terminal",
            ToolKind::Edit => "file-pen",
            ToolKind::Write => "file-plus",
            ToolKind::Read => "eye",
            ToolKind::Search => "search",
            ToolKind::Web => "globe",
            ToolKind::Subagent => "bot",
            ToolKind::Mcp => "wrench",
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum WorkStatus {
    Running,
    Succeeded,
    Failed,
    Declined,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ContextChipVm {
    pub kind: String,
    pub label: String,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ImageAttachmentVm {
    pub id: String,
    pub filename: String,
    pub path: String,
    pub width: u32,
    pub height: u32,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct UserMessageVm {
    pub id: String,
    pub text: String,
    pub timestamp: String,
    pub chips: Vec<ContextChipVm>,
    pub images: Vec<ImageAttachmentVm>,
    pub checkpoint_id: Option<String>,
    pub automation_source: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct AssistantMessageVm {
    pub id: String,
    pub markdown: String,
    pub provider_label: String,
    pub model_label: String,
    pub duration_label: String,
    pub tokens_label: String,
    pub timestamp: String,
    pub streaming: bool,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct WorkLogItemVm {
    pub id: String,
    pub kind: ToolKind,
    pub summary: String,
    pub status: WorkStatus,
    pub duration_label: String,
    pub command_or_path: Option<String>,
    pub output: Option<String>,
    pub has_diff: bool,
    pub expanded: bool,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct WorkLogGroupVm {
    pub id: String,
    pub thinking_label: Option<String>,
    pub reasoning_text: Option<String>,
    pub reasoning_expanded: bool,
    pub items: Vec<WorkLogItemVm>,
    pub collapsed: bool,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ApprovalOptionVm {
    pub id: String,
    pub label: String,
    pub primary: bool,
    pub destructive: bool,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ApprovalRequestVm {
    pub id: String,
    pub tool_kind: ToolKind,
    pub title: String,
    pub command_or_path: String,
    pub detail: String,
    pub options: Vec<ApprovalOptionVm>,
    pub process_exited: bool,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ProposedPlanVm {
    pub id: String,
    pub title: String,
    pub markdown: String,
    pub expanded: bool,
    pub implemented: bool,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct SubagentNodeVm {
    pub thread_id: String,
    pub title: String,
    pub provider_id: String,
    pub model_label: String,
    pub status: ThreadStatus,
    pub elapsed_label: String,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct LifecycleDividerVm {
    pub id: String,
    pub icon_name: String,
    pub label: String,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct WorktreeSetupVm {
    pub id: String,
    pub branch: String,
    pub script_name: String,
    pub status: WorkStatus,
    pub output: String,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum TimelineEntryVm {
    UserMessage(UserMessageVm),
    AssistantMessage(AssistantMessageVm),
    WorkLogGroup(WorkLogGroupVm),
    PendingApproval(ApprovalRequestVm),
    ProposedPlan(ProposedPlanVm),
    SubagentCard(SubagentNodeVm),
    LifecycleDivider(LifecycleDividerVm),
    WorktreeSetup(WorktreeSetupVm),
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct QueuedRunVm {
    pub id: String,
    pub text: String,
    pub attachments_count: usize,
    pub created_at: String,
}

// --- Pending User Input Questions (Composer Banner) ---

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct UserInputOptionVm {
    pub id: String,
    pub label: String,
    pub description: Option<String>,
    pub selected: bool,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct UserInputQuestionVm {
    pub id: String,
    pub prompt_markdown: String,
    pub multi_select: bool,
    pub options: Vec<UserInputOptionVm>,
    pub custom_answer: String,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct PendingUserInputVm {
    pub request_id: String,
    pub active_index: usize,
    pub questions: Vec<UserInputQuestionVm>,
}

// --- Composer ---

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum PermissionMode {
    ApprovalRequired,
    #[default]
    AutoAcceptEdits,
    Auto,
    FullAccess,
}

impl PermissionMode {
    pub const ALL: [PermissionMode; 4] = [
        PermissionMode::ApprovalRequired,
        PermissionMode::AutoAcceptEdits,
        PermissionMode::Auto,
        PermissionMode::FullAccess,
    ];

    pub const fn label(self) -> &'static str {
        match self {
            PermissionMode::ApprovalRequired => "Supervised",
            PermissionMode::AutoAcceptEdits => "Auto-accept edits",
            PermissionMode::Auto => "Auto",
            PermissionMode::FullAccess => "Full access",
        }
    }

    pub const fn description(self) -> &'static str {
        match self {
            PermissionMode::ApprovalRequired => "Ask before commands and file changes.",
            PermissionMode::AutoAcceptEdits => "Auto-approve edits, ask before other actions.",
            PermissionMode::Auto => {
                "Supported providers approve routine actions; others still ask."
            }
            PermissionMode::FullAccess => "Allow commands and edits without prompts.",
        }
    }

    pub const fn icon_name(self) -> &'static str {
        match self {
            PermissionMode::ApprovalRequired => "lock",
            PermissionMode::AutoAcceptEdits => "pen-line",
            PermissionMode::Auto => "shield-check",
            PermissionMode::FullAccess => "shield-off",
        }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum InteractionMode {
    #[default]
    Default,
    Plan,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum WorkspaceEnvMode {
    #[default]
    Local,
    NewWorktree,
    PreviousWorktree,
}

impl WorkspaceEnvMode {
    pub const fn label(self) -> &'static str {
        match self {
            WorkspaceEnvMode::Local => "Local",
            WorkspaceEnvMode::NewWorktree => "New worktree",
            WorkspaceEnvMode::PreviousWorktree => "Previous worktree",
        }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum FollowUpBehavior {
    #[default]
    Queue,
    Steer,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum ReasoningEffort {
    Low,
    Medium,
    #[default]
    High,
    Max,
    XHigh,
}

impl ReasoningEffort {
    pub const ALL: [ReasoningEffort; 5] = [
        ReasoningEffort::Low,
        ReasoningEffort::Medium,
        ReasoningEffort::High,
        ReasoningEffort::Max,
        ReasoningEffort::XHigh,
    ];

    pub const fn label(self) -> &'static str {
        match self {
            ReasoningEffort::Low => "Low",
            ReasoningEffort::Medium => "Medium",
            ReasoningEffort::High => "High",
            ReasoningEffort::Max => "Max",
            ReasoningEffort::XHigh => "XHigh",
        }
    }

    pub const fn bars(self) -> u8 {
        match self {
            ReasoningEffort::Low => 1,
            ReasoningEffort::Medium => 2,
            ReasoningEffort::High => 3,
            ReasoningEffort::Max => 4,
            ReasoningEffort::XHigh => 5,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum ComposerAttachmentKind {
    Image,
    File,
    Folder,
    TerminalSelection,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ComposerAttachmentVm {
    pub id: String,
    pub kind: ComposerAttachmentKind,
    pub label: String,
    pub path_or_detail: String,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum ComposerPopupKind {
    Mention,
    SlashCommand,
    Skill,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ComposerPopupItemVm {
    pub id: String,
    pub label: String,
    pub detail: String,
    pub icon_name: String,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum SystemBannerKind {
    Error,
    ProviderStatus,
    UsageLimit,
    BranchMismatch,
    FreshSession,
    QueuedEdit,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct SystemBannerVm {
    pub kind: SystemBannerKind,
    pub message: String,
    pub action_label: Option<String>,
}

/// Interactive state for the bottom composer card.
pub struct ComposerState {
    pub prompt: TextEdit,
    pub attachments: Vec<ComposerAttachmentVm>,
    pub provider_id: String,
    pub model_id: String,
    pub model_label: String,
    pub effort: ReasoningEffort,
    pub fast_mode: bool,
    pub permission_mode: PermissionMode,
    pub interaction_mode: InteractionMode,
    pub env_mode: WorkspaceEnvMode,
    pub environment_label: String,
    pub branch: String,
    pub available_branches: Vec<String>,
    pub stash_count: usize,
    pub editing_queued_id: Option<String>,
    pub pending_user_input: Option<PendingUserInputVm>,
    pub banners: Vec<SystemBannerVm>,
    pub popup_kind: Option<ComposerPopupKind>,
    pub popup_items: Vec<ComposerPopupItemVm>,
    pub popup_selected: usize,
    pub model_picker_open: bool,
    pub model_picker_search: TextEdit,
    pub model_picker_provider_filter: Option<String>,
    pub branch_picker_open: bool,
    pub compact_before_send: bool,
    pub resumable_interrupted: bool,
}

impl Default for ComposerState {
    fn default() -> Self {
        Self {
            prompt: TextEdit::new(""),
            attachments: Vec::new(),
            provider_id: "claude".to_string(),
            model_id: "claude-sonnet-4-6".to_string(),
            model_label: "Claude Sonnet 4.6".to_string(),
            effort: ReasoningEffort::High,
            fast_mode: false,
            permission_mode: PermissionMode::AutoAcceptEdits,
            interaction_mode: InteractionMode::Default,
            env_mode: WorkspaceEnvMode::Local,
            environment_label: "Local".to_string(),
            branch: "main".to_string(),
            available_branches: vec!["main".to_string()],
            stash_count: 0,
            editing_queued_id: None,
            pending_user_input: None,
            banners: Vec::new(),
            popup_kind: None,
            popup_items: Vec::new(),
            popup_selected: 0,
            model_picker_open: false,
            model_picker_search: TextEdit::new(""),
            model_picker_provider_filter: None,
            branch_picker_open: false,
            compact_before_send: false,
            resumable_interrupted: false,
        }
    }
}

// --- Right Panel (Diffs, Files, Preview, Details) ---

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum RightPanelTabKind {
    Changes,
    Files,
    FilePreview,
    SideChat,
    Terminal,
    PullRequest,
    Issue,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct RightPanelTabVm {
    pub id: String,
    pub kind: RightPanelTabKind,
    pub title: String,
    pub icon_name: String,
    pub target_ref: Option<String>,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum DiffScope {
    #[default]
    WorkingTree,
    BranchRange,
    Checkpoint,
    ToolCall,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum DiffLayoutMode {
    #[default]
    Stacked,
    Split,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum DiffFileStatus {
    Added,
    Modified,
    Deleted,
    Renamed,
    Untracked,
}

impl DiffFileStatus {
    pub const fn code(self) -> &'static str {
        match self {
            DiffFileStatus::Added => "A",
            DiffFileStatus::Modified => "M",
            DiffFileStatus::Deleted => "D",
            DiffFileStatus::Renamed => "R",
            DiffFileStatus::Untracked => "?",
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum DiffLineKind {
    Context,
    Added,
    Removed,
    HunkHeader,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct DiffLineVm {
    pub kind: DiffLineKind,
    pub old_line: Option<u32>,
    pub new_line: Option<u32>,
    pub text: String,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct DiffHunkVm {
    pub header: String,
    pub lines: Vec<DiffLineVm>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct DiffFileVm {
    pub path: String,
    pub old_path: Option<String>,
    pub status: DiffFileStatus,
    pub additions: u32,
    pub deletions: u32,
    pub staged: bool,
    pub collapsed: bool,
    pub is_test_file: bool,
    pub raw_patch: String,
    pub hunks: Vec<DiffHunkVm>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct FileNodeVm {
    pub path: String,
    pub name: String,
    pub depth: u16,
    pub is_dir: bool,
    pub expanded: bool,
    pub ignored: bool,
    pub git_status: Option<DiffFileStatus>,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum FilePreviewKind {
    #[default]
    Code,
    Markdown,
    Image,
    Table,
    Binary,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct FilePreviewVm {
    pub path: String,
    pub language: Option<String>,
    pub kind: FilePreviewKind,
    pub content: String,
    pub highlight_line: Option<u32>,
    pub render_markdown_preview: bool,
    pub size_bytes: u64,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum AgentTaskStatus {
    Pending,
    InProgress,
    Completed,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct AgentTaskVm {
    pub id: String,
    pub title: String,
    pub status: AgentTaskStatus,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct ThreadDetailsVm {
    pub workspace_path: String,
    pub favorite_editor: String,
    pub branch: String,
    pub linked_prs: Vec<PrBadgeVm>,
    pub git_changed_files: u32,
    pub git_additions: u32,
    pub git_deletions: u32,
    pub git_ahead: u32,
    pub git_behind: u32,
    pub scripts: Vec<ProjectScriptVm>,
    pub tasks: Vec<AgentTaskVm>,
    pub parent_thread: Option<(String, String)>,
    pub child_threads: Vec<(String, String, ThreadStatus)>,
    pub session_tokens: u64,
    pub session_cost_usd: f64,
    pub context_used: u64,
    pub context_max: u64,
    pub cpu_pct: f32,
    pub ram_used_gb: f32,
    pub ram_total_gb: f32,
    pub disk_free_gb: f32,
    pub host_pressure: Option<String>,
}

impl Default for ThreadDetailsVm {
    fn default() -> Self {
        Self {
            workspace_path: String::new(),
            favorite_editor: "VS Code".to_string(),
            branch: "main".to_string(),
            linked_prs: Vec::new(),
            git_changed_files: 0,
            git_additions: 0,
            git_deletions: 0,
            git_ahead: 0,
            git_behind: 0,
            scripts: Vec::new(),
            tasks: Vec::new(),
            parent_thread: None,
            child_threads: Vec::new(),
            session_tokens: 0,
            session_cost_usd: 0.0,
            context_used: 0,
            context_max: 200_000,
            cpu_pct: 12.0,
            ram_used_gb: 11.4,
            ram_total_gb: 32.0,
            disk_free_gb: 184.0,
            host_pressure: None,
        }
    }
}

impl ThreadDetailsVm {
    pub fn context_ratio(&self) -> f32 {
        if self.context_max == 0 {
            0.0
        } else {
            (self.context_used as f32 / self.context_max as f32).clamp(0.0, 1.0)
        }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum SplitAxis {
    #[default]
    Horizontal,
    Vertical,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct PullRequestItemVm {
    pub number: u32,
    pub title: String,
    pub author: String,
    pub branch: String,
    pub state: PrStateVm,
    pub checks_passed: bool,
    pub url: Option<String>,
    pub updated_at: String,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct IssueItemVm {
    pub number: u32,
    pub title: String,
    pub author: String,
    pub labels: Vec<String>,
    pub open: bool,
    pub url: Option<String>,
    pub updated_at: String,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct WorkspaceSearchHitVm {
    pub path: String,
    pub line: u32,
    pub preview: String,
}

/// Serializable snapshot emitted via `UiCommand::SaveAppState` to persist desktop layout,
/// active selection, navigation history, drafts, and stashed prompts.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct AppStateSnapshotVm {
    pub sidebar_open: bool,
    pub sidebar_width: f32,
    pub right_panel_open: bool,
    pub right_panel_width: f32,
    pub thread_details_open: bool,
    pub terminal_open: bool,
    pub terminal_height: f32,
    pub active_thread_id: Option<String>,
    pub active_project_id: Option<String>,
    pub nav_back: Vec<String>,
    pub nav_forward: Vec<String>,
    pub drafts_by_thread: std::collections::HashMap<String, String>,
    pub stashed_prompts: Vec<String>,
}

// --- Terminal Drawer ---

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum TerminalColorVm {
    Default,
    Ansi(u8),
    Rgb(u8, u8, u8),
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct TerminalCellVm {
    pub ch: char,
    pub fg: TerminalColorVm,
    pub bg: TerminalColorVm,
    pub bold: bool,
    pub italic: bool,
    pub underline: bool,
    pub inverse: bool,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct TerminalGridVm {
    pub rows: u16,
    pub cols: u16,
    pub cursor_row: u16,
    pub cursor_col: u16,
    pub cursor_visible: bool,
    /// Pre-styled lines for fast Rune text/span rendering alongside raw cell access.
    pub lines: Vec<Vec<TerminalCellVm>>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct TerminalPaneVm {
    pub id: String,
    pub title: String,
    pub cwd: String,
    pub running: bool,
    pub grid: TerminalGridVm,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct TerminalTabVm {
    pub id: String,
    pub title: String,
    pub running: bool,
    pub split_vertical: bool,
    pub panes: Vec<TerminalPaneVm>,
}

// --- Providers & Models ---

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum ProviderHealthStatus {
    Ready,
    Warning,
    Error,
    NotInstalled,
    Disabled,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct ModelCapabilitiesVm {
    pub supports_effort: bool,
    pub supports_fast: bool,
    pub supports_vision: bool,
    pub context_window: u64,
    #[serde(default)]
    pub reasoning_efforts: Vec<String>,
    #[serde(default)]
    pub default_effort: Option<String>,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct ModelVm {
    pub id: String,
    pub label: String,
    pub short_label: String,
    pub provider_id: String,
    pub favorite: bool,
    pub visible: bool,
    pub capabilities: ModelCapabilitiesVm,
    #[serde(default)]
    pub reasoning_efforts: Vec<String>,
    #[serde(default)]
    pub default_effort: Option<String>,
    #[serde(default)]
    pub supports_fast: bool,
    #[serde(default)]
    pub sub_provider: Option<String>,
    #[serde(default)]
    pub is_default: bool,
    #[serde(default)]
    pub is_legacy: bool,
    #[serde(default = "default_true")]
    pub enabled: bool,
}

fn default_true() -> bool {
    true
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ProviderVm {
    pub id: String,
    pub name: String,
    pub kind: String,
    pub status: ProviderHealthStatus,
    #[serde(default)]
    pub binary_path: String,
    #[serde(default)]
    pub home_dir: String,
    #[serde(default)]
    pub shadow_home: String,
    #[serde(default)]
    pub launch_args: String,
    #[serde(default)]
    pub env_vars: Vec<(String, String)>,
    #[serde(default)]
    pub last_checked: String,
    pub version: Option<String>,
    pub auth_label: String,
    #[serde(default)]
    pub auth_detail: String,
    #[serde(default)]
    pub installed: bool,
    #[serde(default = "default_true")]
    pub enabled: bool,
    pub default_model: Option<String>,
    pub models: Vec<ModelVm>,
}

impl Default for ProviderVm {
    fn default() -> Self {
        Self {
            id: String::new(),
            name: String::new(),
            kind: String::new(),
            status: ProviderHealthStatus::NotInstalled,
            binary_path: String::new(),
            home_dir: String::new(),
            shadow_home: String::new(),
            launch_args: String::new(),
            env_vars: Vec::new(),
            last_checked: String::new(),
            version: None,
            auth_label: String::new(),
            auth_detail: String::new(),
            installed: false,
            enabled: true,
            default_model: None,
            models: Vec::new(),
        }
    }
}

// --- Usage Modal ---

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum UsageMetric {
    #[default]
    Cost,
    Tokens,
    Limits,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum UsagePeriod {
    Day,
    #[default]
    Week,
    Month,
    Quarter,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct UsageProviderShareVm {
    pub provider_id: String,
    pub label: String,
    pub cost_usd: f64,
    pub tokens: u64,
    pub share_pct: f32,
    #[serde(default)]
    pub sessions: u32,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct UsageDailyPointVm {
    pub label: String,
    pub cost_usd: f64,
    pub tokens: u64,
    #[serde(default)]
    pub claude_cost_usd: f64,
    #[serde(default)]
    pub codex_cost_usd: f64,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct UsageModelRowVm {
    pub provider_id: String,
    pub model_label: String,
    pub input_tokens: u64,
    pub output_tokens: u64,
    pub cached_tokens: u64,
    pub cost_usd: f64,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct UsageLimitVm {
    pub provider_label: String,
    pub window_label: String,
    pub used_pct: f32,
    pub resets_in: String,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct UsageVm {
    pub metric: UsageMetric,
    pub period: UsagePeriod,
    pub total_cost_usd: f64,
    #[serde(default)]
    pub total_sessions: u32,
    pub total_tokens: u64,
    pub input_tokens: u64,
    #[serde(default)]
    pub cache_read_tokens: u64,
    #[serde(default)]
    pub cache_write_tokens: u64,
    pub output_tokens: u64,
    #[serde(default)]
    pub cached_input_tokens: u64,
    #[serde(default)]
    pub uncached_input_tokens: u64,
    #[serde(default)]
    pub input_cost_usd: f64,
    #[serde(default)]
    pub cache_read_cost_usd: f64,
    #[serde(default)]
    pub cache_write_cost_usd: f64,
    #[serde(default)]
    pub output_cost_usd: f64,
    #[serde(default)]
    pub cache_savings_usd: f64,
    pub cached_pct: f32,
    #[serde(default)]
    pub env_filter: Option<String>,
    #[serde(default)]
    pub provider_filter: Option<String>,
    pub provider_shares: Vec<UsageProviderShareVm>,
    pub daily_points: Vec<UsageDailyPointVm>,
    pub model_rows: Vec<UsageModelRowVm>,
    pub limits: Vec<UsageLimitVm>,
}

// --- Settings ---

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum SidebarMode {
    #[default]
    Inbox,
    ProjectFolders,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum ToolCallVisibility {
    #[default]
    ShowAll,
    HideSuccessful,
    HideAll,
    Zen,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum SendShortcut {
    #[default]
    Enter,
    ModEnter,
    ModEnterMultiline,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum EffortDisplay {
    #[default]
    Label,
    Bars,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum TimestampFormat {
    #[default]
    Locale,
    H12,
    H24,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum SettingsCategory {
    General,
    #[default]
    Appearance,
    Chat,
    DiffsAndPrs,
    Keybindings,
    Voice,
    Snapshots,
    Providers,
    Threads,
    Browser,
    Devices,
    ScheduledTasks,
    Projects,
    SourceControl,
    Worktrees,
    Environments,
    Sharing,
    Secrets,
    Maintenance,
    Labs,
    About,
    Archive,
}

impl SettingsCategory {
    pub const fn label(self) -> &'static str {
        match self {
            SettingsCategory::General => "General",
            SettingsCategory::Appearance => "Appearance",
            SettingsCategory::Chat => "Chat",
            SettingsCategory::DiffsAndPrs => "Diffs & pull requests",
            SettingsCategory::Keybindings => "Keybindings",
            SettingsCategory::Voice => "Voice",
            SettingsCategory::Snapshots => "SnapShots",
            SettingsCategory::Providers => "Providers",
            SettingsCategory::Threads => "Threads",
            SettingsCategory::Browser => "Browser",
            SettingsCategory::Devices => "Devices",
            SettingsCategory::ScheduledTasks => "Scheduled tasks",
            SettingsCategory::Projects => "Projects",
            SettingsCategory::SourceControl => "Source control & issues",
            SettingsCategory::Worktrees => "Worktrees",
            SettingsCategory::Environments => "Environments",
            SettingsCategory::Sharing => "Sharing & access",
            SettingsCategory::Secrets => "Secrets",
            SettingsCategory::Maintenance => "Maintenance",
            SettingsCategory::Labs => "Labs",
            SettingsCategory::About => "About",
            SettingsCategory::Archive => "Archive",
        }
    }

    pub const fn group_label(self) -> &'static str {
        match self {
            SettingsCategory::General
            | SettingsCategory::Appearance
            | SettingsCategory::Chat
            | SettingsCategory::DiffsAndPrs
            | SettingsCategory::Keybindings
            | SettingsCategory::Voice
            | SettingsCategory::Snapshots => "Preferences",
            SettingsCategory::Providers
            | SettingsCategory::Threads
            | SettingsCategory::Browser
            | SettingsCategory::Devices
            | SettingsCategory::ScheduledTasks => "Agents",
            SettingsCategory::Projects
            | SettingsCategory::SourceControl
            | SettingsCategory::Worktrees => "Code",
            SettingsCategory::Environments
            | SettingsCategory::Sharing
            | SettingsCategory::Secrets => "Connections",
            SettingsCategory::Maintenance
            | SettingsCategory::Labs
            | SettingsCategory::About
            | SettingsCategory::Archive => "More",
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct KeybindingRowVm {
    pub command: String,
    pub label: String,
    pub chord: String,
    pub when_clause: Option<String>,
    pub customized: bool,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct SettingsVm {
    pub active_category: SettingsCategory,
    pub appearance: AppearanceMode,
    pub theme_preset: ThemePreset,
    pub contrast_pct: u16,
    pub glass_opacity_pct: u16,
    pub chat_width: ChatWidth,
    pub typography: TypographyConfig,
    pub send_shortcut: SendShortcut,
    pub follow_up_behavior: FollowUpBehavior,
    pub tool_visibility: ToolCallVisibility,
    pub effort_display: EffortDisplay,
    pub timestamp_format: TimestampFormat,
    pub sidebar_mode: SidebarMode,
    pub auto_settle_days: u16,
    pub default_editor: String,
    pub diff_layout: DiffLayoutMode,
    pub diff_color_scheme: DiffColorScheme,
    #[serde(default)]
    pub default_runtime_mode: PermissionMode,
    #[serde(default)]
    pub default_thread_env_mode: WorkspaceEnvMode,
    #[serde(default)]
    pub sidebar_grouping: String,
    #[serde(default)]
    pub diff_hide_whitespace: bool,
    #[serde(default = "default_true")]
    pub diff_default_expanded: bool,
    #[serde(default = "default_true")]
    pub open_prs_in_app: bool,
    #[serde(default = "default_true")]
    pub notifications_enabled: bool,
    #[serde(default = "default_true")]
    pub confirm_delete_thread: bool,
    #[serde(default = "default_true")]
    pub confirm_discard_changes: bool,
    #[serde(default = "default_true")]
    pub font_smoothing: bool,
    #[serde(default)]
    pub font_family: String,
    #[serde(default)]
    pub mono_font_family: String,
    #[serde(default)]
    pub keep_awake: bool,
    #[serde(default)]
    pub worktree_base_dir: String,
    #[serde(default)]
    pub auto_cleanup_worktrees: bool,
    #[serde(default)]
    pub voice_enabled: bool,
    #[serde(default = "default_true")]
    pub snapshots_enabled: bool,
    #[serde(default = "default_true")]
    pub browser_preview_enabled: bool,
    #[serde(default)]
    pub labs_multi_model: bool,
    #[serde(default)]
    pub diff_hide_test_files: bool,
    #[serde(default)]
    pub diff_wrap_lines: bool,
    pub keybindings: Vec<KeybindingRowVm>,
}

impl Default for SettingsVm {
    fn default() -> Self {
        Self {
            active_category: SettingsCategory::Appearance,
            appearance: AppearanceMode::System,
            theme_preset: ThemePreset::Stock,
            contrast_pct: 100,
            glass_opacity_pct: 80,
            chat_width: ChatWidth::Comfortable,
            typography: TypographyConfig::default(),
            send_shortcut: SendShortcut::Enter,
            follow_up_behavior: FollowUpBehavior::Queue,
            tool_visibility: ToolCallVisibility::ShowAll,
            effort_display: EffortDisplay::Label,
            timestamp_format: TimestampFormat::Locale,
            sidebar_mode: SidebarMode::Inbox,
            auto_settle_days: 7,
            default_editor: "VS Code".to_string(),
            diff_layout: DiffLayoutMode::Stacked,
            diff_color_scheme: DiffColorScheme::RedGreen,
            default_runtime_mode: PermissionMode::ApprovalRequired,
            default_thread_env_mode: WorkspaceEnvMode::Local,
            sidebar_grouping: "activity".to_string(),
            diff_hide_whitespace: false,
            diff_default_expanded: true,
            open_prs_in_app: true,
            notifications_enabled: true,
            confirm_delete_thread: true,
            confirm_discard_changes: true,
            font_smoothing: true,
            font_family: String::new(),
            mono_font_family: String::new(),
            keep_awake: false,
            worktree_base_dir: String::new(),
            auto_cleanup_worktrees: false,
            voice_enabled: false,
            snapshots_enabled: true,
            browser_preview_enabled: true,
            labs_multi_model: false,
            diff_hide_test_files: false,
            diff_wrap_lines: false,
            keybindings: Vec::new(),
        }
    }
}

// --- Command Palette, Dialogs & Toasts ---

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum CommandPaletteMode {
    #[default]
    Commands,
    Files,
    ProjectSearch,
    ThemePicker,
    AddProject,
}

impl CommandPaletteMode {
    pub const fn label(self) -> &'static str {
        match self {
            CommandPaletteMode::Commands => "Commands",
            CommandPaletteMode::Files => "Files",
            CommandPaletteMode::ProjectSearch => "Search in project",
            CommandPaletteMode::ThemePicker => "Change theme",
            CommandPaletteMode::AddProject => "Add project",
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct CommandPaletteItemVm {
    pub id: String,
    pub group: String,
    pub label: String,
    pub detail: Option<String>,
    pub icon_name: String,
    pub shortcut: Option<String>,
}

pub struct CommandPaletteVm {
    pub open: bool,
    pub mode: CommandPaletteMode,
    pub query: TextEdit,
    pub items: Vec<CommandPaletteItemVm>,
    pub selected_index: usize,
}

impl Default for CommandPaletteVm {
    fn default() -> Self {
        Self {
            open: false,
            mode: CommandPaletteMode::Commands,
            query: TextEdit::new(""),
            items: Vec::new(),
            selected_index: 0,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum DialogVm {
    Confirm {
        id: String,
        title: String,
        body: String,
        confirm_label: String,
        destructive: bool,
    },
    CustomSnooze {
        thread_id: String,
        preset_label: String,
    },
    AddProject {
        path_input: String,
        error: Option<String>,
    },
    SavePlan {
        plan_id: String,
        relative_path: String,
    },
    Commit {
        message: String,
        push_after: bool,
        create_pr_after: bool,
    },
    ExpandedImage {
        filename: String,
        path: String,
    },
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum ToastKind {
    Info,
    Success,
    Warning,
    Error,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ToastVm {
    pub id: String,
    pub kind: ToastKind,
    pub message: String,
    pub action_label: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct UndoNoticeVm {
    pub label: String,
    pub thread_id: String,
}
