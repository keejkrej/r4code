//! Reactive UI actions (view -> state reducer) and outbound backend command sink
//! (`src/ui/` -> `src/app/`).

use std::sync::Mutex;

use crate::ui::theme::{AppearanceMode, ChatWidth, DiffColorScheme, ThemePreset, TypographyConfig};

use super::view_models::{
    AppStateSnapshotVm, CommandPaletteMode, ComposerAttachmentVm, DialogVm, DiffLayoutMode,
    DiffScope, EffortDisplay, FollowUpBehavior, InteractionMode, PermissionMode, ReasoningEffort,
    RightPanelTabKind, SendShortcut, SettingsCategory, SettingsVm, SidebarMode, SplitAxis,
    TimestampFormat, ToastKind, ToolCallVisibility, UsageMetric, UsagePeriod, WorkspaceEnvMode,
};

/// In-memory UI actions dispatched by Wave 3 Rune views and keyboard shortcuts.
#[derive(Clone, Debug)]
pub enum UiAction {
    // --- Shell & Navigation ---
    ToggleSidebar,
    SetSidebarWidth(f32),
    ToggleRightPanel,
    ToggleRightPanelMaximized,
    SetRightPanelWidth(f32),
    ToggleThreadDetails,
    ToggleTerminalDrawer,
    SetTerminalHeight(f32),
    NavigateBack,
    NavigateForward,
    SetModHeld(bool),

    // --- Projects & Threads ---
    SelectThread(String),
    CreateNewThread { project_id: Option<String>, env_mode: WorkspaceEnvMode },
    SetProjectFilter(Option<String>),
    ToggleProjectFilterMenu,
    CloseProjectFilterMenu,
    ToggleProjectExpanded(String),
    ToggleProjectPinned(String),
    AddProject(String),
    PinThread { thread_id: String, pinned: bool },
    SettleThread { thread_id: String, settled: bool },
    SnoozeThread { thread_id: String, until: Option<String> },
    RenameThread { thread_id: String, title: String },
    StartInlineRename(String),
    CommitInlineRename,
    CancelInlineRename,
    RegenerateThreadTitle(String),
    SearchThreadsFts(String),
    ArchiveThread(String),
    UnarchiveThread(String),
    DeleteThread(String),
    MarkThreadUnread(String),
    UndoLastThreadAction,

    // --- Timeline ---
    ToggleWorkLogCollapsed { thread_id: String, group_id: String },
    ToggleWorkLogItemExpanded { thread_id: String, group_id: String, item_id: String },
    ToggleReasoningExpanded { thread_id: String, group_id: String },
    RespondApproval { thread_id: String, request_id: String, decision_id: String },
    TogglePlanExpanded { thread_id: String, plan_id: String },
    ImplementPlan { thread_id: String, plan_id: String },
    SavePlanToFile { path: String, markdown: String },
    RevertCheckpoint { thread_id: String, checkpoint_id: String },
    ForkThreadFromMessage { thread_id: String, message_id: String },
    OpenInThreadFind,
    CloseInThreadFind,
    UpdateInThreadFindQuery,
    StepInThreadFind(i32),

    // --- Composer ---
    SendPrompt { steer: bool },
    InterruptActiveRun,
    EditQueuedRun(String),
    CancelEditQueuedRun,
    RemoveQueuedRun(String),
    SteerQueuedRun(String),
    SelectUserInputOption { question_idx: usize, option_id: String },
    StepUserInputQuestion(i32),
    SubmitUserInput,
    AddAttachment(ComposerAttachmentVm),
    RemoveAttachment(String),
    ToggleModelPicker,
    SetModelPickerProviderFilter(Option<String>),
    SelectModel { provider_id: String, model_id: String, model_label: String },
    ToggleModelFavorite { provider_id: String, model_id: String },
    SetReasoningEffort(ReasoningEffort),
    SetComposerEffortId(String),
    ToggleFastMode,
    ToggleCompactBeforeSend,
    SetPermissionMode(PermissionMode),
    ToggleInteractionMode,
    SetWorkspaceEnvMode(WorkspaceEnvMode),
    ToggleBranchPicker,
    SelectBranch(String),
    CreateBranch { name: String, worktree: bool },
    StashPrompt,
    PopStashedPrompt,
    StepPromptHistory(i32),
    CloseComposerPopup,
    DismissBanner(usize),
    LoadWorkspaceSkills,

    // --- Right Panel (Diff & Files) ---
    OpenRightPanelTab { kind: RightPanelTabKind, title: String, target_ref: Option<String> },
    SelectRightPanelTab(String),
    CloseRightPanelTab(String),
    SetDiffScope(DiffScope),
    SetDiffLayout(DiffLayoutMode),
    ToggleDiffFileTree,
    ToggleDiffHideTests,
    ToggleDiffWrap,
    ToggleDiffFileCollapsed(String),
    CollapseAllDiffFiles(bool),
    ToggleStageFile(String),
    GitDiscardFile(String),
    OpenFilePreview { path: String, highlight_line: Option<u32> },
    OpenFileInEditor { path: String, line: Option<u32> },
    ToggleFileDirExpanded(String),
    RefreshFileTree,
    ToggleMarkdownPreviewMode,
    RunProjectScript(String),
    StopProjectScript(String),
    OpenInFavoriteEditor,
    GitCommit { message: String, push: bool, create_pr: bool },
    GitPush,
    GitPull,
    LoadPullRequests,
    LoadIssues,
    SendSideChatMessage { thread_id: String, text: String },

    // --- Terminal ---
    SelectTerminalTab(String),
    NewTerminalTab,
    SplitTerminal { vertical: bool },
    TerminalResize { session_id: String, cols: u16, rows: u16 },
    TerminalPaste { session_id: String, text: String },
    TerminalScrollback { session_id: String, delta: i32 },
    CloseTerminalTab(String),
    ClearActiveTerminal,
    SendTerminalInput { pane_id: String, data: String },

    // --- Command Palette, Settings, Usage & Dialogs ---
    OpenCommandPalette(CommandPaletteMode),
    CloseCommandPalette,
    StepCommandPaletteSelection(i32),
    ExecuteCommandPaletteItem(String),
    SetPalettePreviewTheme(Option<ThemePreset>),
    SearchWorkspaceFiles(String),
    SearchWorkspaceContents(String),
    OpenSettings(SettingsCategory),
    CloseSettings,
    SelectSettingsProvider(String),
    SelectSettingsProject(Option<String>),
    RefreshProviders,
    ToggleProviderEnabled { provider_id: String, enabled: bool },
    ToggleModelEnabled { provider_id: String, model_id: String, enabled: bool },
    AddCustomModel { provider_id: String, slug: String, display_name: String },
    UpdateProviderConfig {
        provider_id: String,
        binary_path: String,
        home_dir: String,
        shadow_home: String,
        launch_args: String,
    },
    ProviderLogin { provider_id: String },
    ProviderLogout { provider_id: String },
    RemoveProject { project_id: String },
    UpsertKeybinding { command: String, key: String, when: Option<String> },
    ResetKeybindings,
    RestoreDefaultSettings,
    PairRemoteDevice { control_plane_url: String, code: String },
    UpdateSettings(Box<SettingsVm>),
    SetThemePreset(ThemePreset),
    SetAppearanceMode(AppearanceMode),
    CycleAppearanceMode,
    SetContrastPct(u16),
    SetGlassOpacityPct(u16),
    SetChatWidth(ChatWidth),
    SetTypography(TypographyConfig),
    SetSendShortcut(SendShortcut),
    SetFollowUpBehavior(FollowUpBehavior),
    SetToolCallVisibility(ToolCallVisibility),
    SetEffortDisplay(EffortDisplay),
    SetTimestampFormat(TimestampFormat),
    SetSidebarMode(SidebarMode),
    SetDiffColorScheme(DiffColorScheme),
    SetDefaultEditor(String),
    SetAutoSettleDays(u16),
    OpenUsage,
    CloseUsage,
    SetUsageMetric(UsageMetric),
    SetUsagePeriod(UsagePeriod),
    SetUsageEnvFilter(Option<String>),
    SetUsageProviderFilter(Option<String>),
    RefreshUsage {
        period: UsagePeriod,
        env_filter: Option<String>,
        provider_filter: Option<String>,
    },
    OpenDialog(DialogVm),
    CloseDialog,
    PushToast { kind: ToastKind, message: String, action_label: Option<String> },
    DismissToast(String),
}

/// Outbound side-effect commands forwarded to `src/app/` via `UiCommandSink`.
#[derive(Clone, Debug, PartialEq)]
pub enum UiCommand {
    SendMessage {
        thread_id: String,
        text: String,
        steer: bool,
        provider_id: String,
        model_id: String,
        effort: ReasoningEffort,
        permission_mode: PermissionMode,
        interaction_mode: InteractionMode,
        attachments: Vec<ComposerAttachmentVm>,
        fast_mode: bool,
        compact_before_send: bool,
    },
    InterruptRun {
        thread_id: String,
    },
    CancelQueuedRun {
        thread_id: String,
        run_id: String,
    },
    EditQueuedRun {
        thread_id: String,
        run_id: String,
        text: String,
    },
    RespondApproval {
        thread_id: String,
        request_id: String,
        decision_id: String,
    },
    SubmitUserInput {
        thread_id: String,
        request_id: String,
        answers: Vec<(String, Vec<String>, String)>,
    },
    ImplementPlan {
        thread_id: String,
        plan_id: String,
    },
    SavePlanToFile {
        path: String,
        markdown: String,
    },
    RevertCheckpoint {
        thread_id: String,
        checkpoint_id: String,
    },
    ForkThread {
        thread_id: String,
        message_id: String,
    },
    SelectThread {
        thread_id: String,
    },
    CreateThread {
        project_id: Option<String>,
        env_mode: WorkspaceEnvMode,
        optimistic_id: Option<String>,
    },
    PinThread {
        thread_id: String,
        pinned: bool,
    },
    SettleThread {
        thread_id: String,
        settled: bool,
    },
    SnoozeThread {
        thread_id: String,
        until: Option<String>,
    },
    RenameThread {
        thread_id: String,
        title: String,
    },
    RegenerateThreadTitle {
        thread_id: String,
    },
    ArchiveThread {
        thread_id: String,
    },
    UnarchiveThread {
        thread_id: String,
    },
    DeleteThread {
        thread_id: String,
    },
    MarkThreadUnread {
        thread_id: String,
    },
    SearchThreadsFts {
        query: String,
    },
    AddProject {
        path: String,
    },
    ToggleProjectPinned {
        project_id: String,
    },
    ToggleModelFavorite {
        provider_id: String,
        model_id: String,
    },
    SearchWorkspaceFiles {
        query: String,
    },
    SearchWorkspaceContents {
        query: String,
    },
    ExpandFileTreeDir {
        rel_path: String,
    },
    RefreshDiffScope {
        scope: DiffScope,
        base_ref: Option<String>,
        turn_id: Option<String>,
    },
    GitStageToggle {
        path: String,
        staged: bool,
    },
    GitDiscardFile {
        path: String,
    },
    GitCommit {
        message: String,
        push: bool,
        create_pr: bool,
    },
    GitCommitStacked {
        message: String,
        push: bool,
        create_pr: bool,
    },
    GitPush,
    GitPull,
    SelectBranch {
        branch: String,
    },
    CreateBranch {
        name: String,
        worktree: bool,
    },
    LoadPullRequests,
    LoadIssues,
    OpenFile {
        path: String,
        highlight_line: Option<u32>,
    },
    OpenFileInEditor {
        path: String,
        line: Option<u32>,
    },
    RunProjectScript {
        script_id: String,
    },
    StopProjectScript {
        script_id: String,
    },
    OpenInEditor {
        editor: String,
        path: String,
    },
    TerminalEnsureOpen {
        thread_id: Option<String>,
    },
    TerminalNew,
    TerminalSplit {
        vertical: bool,
    },
    TerminalSplitPane {
        tab_id: String,
        axis: SplitAxis,
    },
    TerminalResize {
        session_id: String,
        cols: u16,
        rows: u16,
    },
    TerminalInput {
        pane_id: String,
        data: String,
    },
    TerminalClear {
        tab_id: String,
    },
    TerminalClose {
        tab_id: String,
    },
    TerminalPaste {
        session_id: String,
        text: String,
    },
    TerminalScrollback {
        session_id: String,
        delta: i32,
    },
    RefreshProviders,
    ToggleProviderEnabled {
        provider_id: String,
        enabled: bool,
    },
    ToggleModelEnabled {
        provider_id: String,
        model_id: String,
        enabled: bool,
    },
    AddCustomModel {
        provider_id: String,
        slug: String,
        display_name: String,
    },
    UpdateProviderConfig {
        provider_id: String,
        binary_path: String,
        home_dir: String,
        shadow_home: String,
        launch_args: String,
    },
    ProviderLogin {
        provider_id: String,
    },
    ProviderLogout {
        provider_id: String,
    },
    RefreshUsage {
        period: UsagePeriod,
        env_filter: Option<String>,
        provider_filter: Option<String>,
    },
    RefreshFileTree,
    RemoveProject {
        project_id: String,
    },
    UpsertKeybinding {
        command: String,
        key: String,
        when: Option<String>,
    },
    ResetKeybindings,
    RestoreDefaultSettings,
    PairRemoteDevice {
        control_plane_url: String,
        code: String,
    },
    SendSideChatMessage {
        thread_id: String,
        text: String,
    },
    LoadWorkspaceSkills,
    SaveSettings(Box<SettingsVm>),
    SaveAppState(Box<AppStateSnapshotVm>),
}

/// Decoupled trait seam allowing `src/app/` to receive UI side-effects without `src/ui/`
/// depending directly on concrete backend services.
pub trait UiCommandSink: Send + Sync {
    fn emit(&self, command: UiCommand);
}

/// Closure-backed `UiCommandSink` for wiring `AppController` channels in `src/app/`.
pub struct CallbackCommandSink<F: Fn(UiCommand) + Send + Sync> {
    handler: F,
}

impl<F: Fn(UiCommand) + Send + Sync> CallbackCommandSink<F> {
    pub fn new(handler: F) -> Self {
        Self { handler }
    }
}

impl<F: Fn(UiCommand) + Send + Sync> UiCommandSink for CallbackCommandSink<F> {
    fn emit(&self, command: UiCommand) {
        (self.handler)(command);
    }
}

/// Recording sink used in unit tests and headless verification scripts.
#[derive(Default)]
pub struct VecCommandSink {
    commands: Mutex<Vec<UiCommand>>,
}

impl VecCommandSink {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn take(&self) -> Vec<UiCommand> {
        let mut guard = self.commands.lock().unwrap();
        std::mem::take(&mut *guard)
    }

    pub fn snapshot(&self) -> Vec<UiCommand> {
        self.commands.lock().unwrap().clone()
    }
}

impl UiCommandSink for VecCommandSink {
    fn emit(&self, command: UiCommand) {
        self.commands.lock().unwrap().push(command);
    }
}
