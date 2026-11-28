//! Reactive root `UiState` and pure reducer `UiState::dispatch`.

use std::collections::HashMap;
use std::sync::Arc;

use rune::TextEdit;
use rune_kit::shell::PaneState;

use crate::ui::theme::{ResolvedTheme, ThemePreset, layout};

use super::actions::{UiAction, UiCommand, UiCommandSink};
use super::view_models::{
    AppStateSnapshotVm, CommandPaletteMode, CommandPaletteVm, ComposerState, DialogVm, DiffFileVm,
    DiffLayoutMode, DiffScope, EnvironmentVm, FileNodeVm, FilePreviewVm, IssueItemVm,
    KeybindingRowVm, ModelCapabilitiesVm, ModelVm, ProjectVm, ProviderHealthStatus, ProviderVm,
    PullRequestItemVm, QueuedRunVm, ReasoningEffort, RightPanelTabKind, RightPanelTabVm,
    SettingsCategory, SettingsVm, SidebarSectionKind, SplitAxis, TerminalTabVm, ThreadDetailsVm,
    ThreadStatus, ThreadVm, TimelineEntryVm, ToastKind, ToastVm, UndoNoticeVm, UsageVm,
    UserMessageVm, WorkspaceSearchHitVm,
};

/// Sentinel `sidebar_project_filter` value representing threads without an attached project
/// ("No project" in the sidebar project filter menu).
pub const NO_PROJECT_FILTER_ID: &str = "__no_project__";

/// Single source of truth for the Rune desktop UI, read by all Wave 3 view modules
/// and mutated through `UiState::dispatch` or `AppHandle::update`.
pub struct UiState {
    // --- Shell Layout ---
    pub sidebar_pane: PaneState,
    pub right_panel_open: bool,
    pub right_panel_maximized: bool,
    pub right_panel_width: f32,
    pub thread_details_open: bool,
    pub terminal_open: bool,
    pub terminal_height: f32,
    pub mod_held: bool,
    pub active_scene: String,

    // --- Navigation & Selection ---
    pub active_thread_id: Option<String>,
    pub nav_back: Vec<String>,
    pub nav_forward: Vec<String>,

    // --- Sidebar & Collections ---
    pub environments: Vec<EnvironmentVm>,
    pub projects: Vec<ProjectVm>,
    pub threads: Vec<ThreadVm>,
    pub sidebar_search: TextEdit,
    pub sidebar_project_filter: Option<String>,
    pub sidebar_project_menu_open: bool,
    pub sidebar_project_menu_search: TextEdit,
    pub settled_visible_limit: usize,
    pub inline_rename_thread_id: Option<String>,
    pub inline_rename_edit: TextEdit,

    // --- Timeline & Queues ---
    pub timeline_by_thread: HashMap<String, Vec<TimelineEntryVm>>,
    pub queued_by_thread: HashMap<String, Vec<QueuedRunVm>>,
    pub drafts_by_thread: HashMap<String, String>,
    pub in_thread_find_open: bool,
    pub in_thread_find: TextEdit,
    pub in_thread_find_matches: Vec<usize>,
    pub in_thread_find_index: usize,
    pub in_thread_find_total: usize,

    // --- Composer ---
    pub composer: ComposerState,
    pub composer_effort_id: String,
    pub composer_prompt_history: Vec<String>,
    pub composer_prompt_history_idx: Option<usize>,
    pub composer_stashed_prompts: Vec<String>,
    pub model_picker_permissions_menu_open: bool,
    pub workspace_skills: Vec<String>,

    // --- Right Panel & Details ---
    pub right_panel_tabs: Vec<RightPanelTabVm>,
    pub active_right_tab_id: Option<String>,
    pub diff_scope: DiffScope,
    pub diff_scope_menu_open: bool,
    pub diff_layout: DiffLayoutMode,
    pub diff_show_tree: bool,
    pub diff_hide_tests: bool,
    pub diff_wrap: bool,
    pub diff_files: Vec<DiffFileVm>,
    pub file_tree: Vec<FileNodeVm>,
    pub file_tree_filter_edit: TextEdit,
    pub file_preview: Option<FilePreviewVm>,
    pub side_chat_input_edit: TextEdit,
    pub thread_details: ThreadDetailsVm,
    pub pull_requests: Vec<PullRequestItemVm>,
    pub issues: Vec<IssueItemVm>,
    pub workspace_search_hits: Vec<WorkspaceSearchHitVm>,

    // --- Terminal Drawer ---
    pub terminal_tabs: Vec<TerminalTabVm>,
    pub active_terminal_tab_id: Option<String>,

    // --- Providers, Usage & Settings ---
    pub providers: Vec<ProviderVm>,
    pub usage: UsageVm,
    pub usage_open: bool,
    pub settings: SettingsVm,
    pub settings_open: bool,
    pub settings_search: TextEdit,
    pub selected_settings_provider_id: Option<String>,
    pub selected_settings_project_id: Option<String>,
    pub settings_provider_model_filter: TextEdit,
    pub settings_provider_binary_edit: TextEdit,
    pub settings_provider_home_edit: TextEdit,
    pub settings_provider_shadow_edit: TextEdit,
    pub settings_provider_args_edit: TextEdit,
    pub settings_custom_model_edit: TextEdit,
    pub settings_keybindings_search: TextEdit,

    // --- Overlays, Dialog Buffers & Feedback ---
    pub command_palette: CommandPaletteVm,
    pub palette_preview_theme: Option<ThemePreset>,
    pub active_dialog: Option<DialogVm>,
    pub dialog_add_project_path_edit: TextEdit,
    pub dialog_add_project_title_edit: TextEdit,
    pub dialog_save_plan_path_edit: TextEdit,
    pub dialog_commit_msg_edit: TextEdit,
    pub dialog_commit_push: bool,
    pub dialog_commit_create_pr: bool,
    pub toasts: Vec<ToastVm>,
    pub undo_notice: Option<UndoNoticeVm>,

    // --- Backend Command Sink ---
    pub command_sink: Option<Arc<dyn UiCommandSink>>,
    next_id_seq: u64,
}

impl Default for UiState {
    fn default() -> Self {
        Self {
            sidebar_pane: PaneState::new(layout::SIDEBAR_DEFAULT_W)
                .range(layout::SIDEBAR_MIN_W, 560.0),
            right_panel_open: false,
            right_panel_maximized: false,
            right_panel_width: layout::RIGHT_PANEL_DEFAULT_W,
            thread_details_open: false,
            terminal_open: false,
            terminal_height: layout::TERMINAL_DEFAULT_H,
            mod_held: false,
            active_scene: "default".to_string(),
            active_thread_id: None,
            nav_back: Vec::new(),
            nav_forward: Vec::new(),
            environments: vec![EnvironmentVm {
                id: "local".to_string(),
                label: "Local".to_string(),
                is_local: true,
                online: true,
            }],
            projects: Vec::new(),
            threads: Vec::new(),
            sidebar_search: TextEdit::new(""),
            sidebar_project_filter: None,
            sidebar_project_menu_open: false,
            sidebar_project_menu_search: TextEdit::new(""),
            settled_visible_limit: 10,
            inline_rename_thread_id: None,
            inline_rename_edit: TextEdit::new(""),
            timeline_by_thread: HashMap::new(),
            queued_by_thread: HashMap::new(),
            drafts_by_thread: HashMap::new(),
            in_thread_find_open: false,
            in_thread_find: TextEdit::new(""),
            in_thread_find_matches: Vec::new(),
            in_thread_find_index: 0,
            in_thread_find_total: 0,
            composer: ComposerState::default(),
            composer_effort_id: "high".to_string(),
            composer_prompt_history: Vec::new(),
            composer_prompt_history_idx: None,
            composer_stashed_prompts: Vec::new(),
            model_picker_permissions_menu_open: false,
            workspace_skills: Vec::new(),
            right_panel_tabs: Vec::new(),
            active_right_tab_id: None,
            diff_scope: DiffScope::WorkingTree,
            diff_scope_menu_open: false,
            diff_layout: DiffLayoutMode::Stacked,
            diff_show_tree: false,
            diff_hide_tests: false,
            diff_wrap: false,
            diff_files: Vec::new(),
            file_tree: Vec::new(),
            file_tree_filter_edit: TextEdit::new(""),
            file_preview: None,
            side_chat_input_edit: TextEdit::new(""),
            thread_details: ThreadDetailsVm::default(),
            pull_requests: Vec::new(),
            issues: Vec::new(),
            workspace_search_hits: Vec::new(),
            terminal_tabs: Vec::new(),
            active_terminal_tab_id: None,
            providers: Vec::new(),
            usage: UsageVm::default(),
            usage_open: false,
            settings: SettingsVm::default(),
            settings_open: false,
            settings_search: TextEdit::new(""),
            selected_settings_provider_id: None,
            selected_settings_project_id: None,
            settings_provider_model_filter: TextEdit::new(""),
            settings_provider_binary_edit: TextEdit::new(""),
            settings_provider_home_edit: TextEdit::new(""),
            settings_provider_shadow_edit: TextEdit::new(""),
            settings_provider_args_edit: TextEdit::new(""),
            settings_custom_model_edit: TextEdit::new(""),
            settings_keybindings_search: TextEdit::new(""),
            command_palette: CommandPaletteVm::default(),
            palette_preview_theme: None,
            active_dialog: None,
            dialog_add_project_path_edit: TextEdit::new(""),
            dialog_add_project_title_edit: TextEdit::new(""),
            dialog_save_plan_path_edit: TextEdit::new(""),
            dialog_commit_msg_edit: TextEdit::new(""),
            dialog_commit_push: false,
            dialog_commit_create_pr: false,
            toasts: Vec::new(),
            undo_notice: None,
            command_sink: None,
            next_id_seq: 1,
        }
    }
}

impl UiState {
    pub fn with_command_sink(mut self, sink: Arc<dyn UiCommandSink>) -> Self {
        self.command_sink = Some(sink);
        self
    }

    pub fn set_command_sink(&mut self, sink: Arc<dyn UiCommandSink>) {
        self.command_sink = Some(sink);
    }

    fn emit(&self, cmd: UiCommand) {
        if let Some(sink) = &self.command_sink {
            sink.emit(cmd);
        }
    }

    fn emit_save_settings(&self) {
        self.emit(UiCommand::SaveSettings(Box::new(self.settings.clone())));
    }

    /// Snapshot current desktop layout, selection, drafts, stashes, and nav history.
    pub fn app_state_snapshot(&self) -> AppStateSnapshotVm {
        let mut drafts = self.drafts_by_thread.clone();
        if let Some(tid) = &self.active_thread_id {
            let trimmed = self.composer.prompt.text.trim();
            if trimmed.is_empty() {
                drafts.remove(tid);
            } else {
                drafts.insert(tid.clone(), self.composer.prompt.text.clone());
            }
        }
        AppStateSnapshotVm {
            sidebar_open: self.sidebar_pane.is_open(),
            sidebar_width: self.sidebar_pane.width(),
            right_panel_open: self.right_panel_open,
            right_panel_width: self.right_panel_width,
            thread_details_open: self.thread_details_open,
            terminal_open: self.terminal_open,
            terminal_height: self.terminal_height,
            active_thread_id: self.active_thread_id.clone(),
            active_project_id: self
                .active_project()
                .map(|p| p.id.clone())
                .or_else(|| {
                    self.sidebar_project_filter
                        .as_deref()
                        .filter(|id| *id != NO_PROJECT_FILTER_ID)
                        .map(str::to_string)
                }),
            nav_back: self.nav_back.clone(),
            nav_forward: self.nav_forward.clone(),
            drafts_by_thread: drafts,
            stashed_prompts: self.composer_stashed_prompts.clone(),
        }
    }

    fn emit_save_app_state(&self) {
        self.emit(UiCommand::SaveAppState(Box::new(self.app_state_snapshot())));
    }

    fn alloc_id(&mut self, prefix: &str) -> String {
        let n = self.next_id_seq;
        self.next_id_seq += 1;
        format!("{prefix}-{n}")
    }

    /// Resolve active theme palette, diff palette, typography, and `rune_kit::Kit`.
    /// Respects live `palette_preview_theme` when hovering/selecting in ThemePicker.
    pub fn resolved_theme(&self, system_dark: bool) -> ResolvedTheme {
        ResolvedTheme::resolve(
            self.palette_preview_theme.unwrap_or(self.settings.theme_preset),
            self.settings.appearance,
            system_dark,
            self.settings.diff_color_scheme,
            self.settings.typography,
        )
    }

    /// Recompute matching timeline entry indices for the current `in_thread_find` query.
    pub fn recompute_in_thread_find_matches(&mut self) {
        let q = self.in_thread_find.text.trim().to_ascii_lowercase();
        if q.is_empty() {
            self.in_thread_find_matches.clear();
            self.in_thread_find_total = 0;
            self.in_thread_find_index = 0;
            return;
        }
        let matches: Vec<usize> = self
            .active_timeline()
            .iter()
            .enumerate()
            .filter(|(_, entry)| timeline_entry_contains(entry, &q))
            .map(|(idx, _)| idx)
            .collect();
        self.in_thread_find_total = matches.len();
        self.in_thread_find_matches = matches;
        if self.in_thread_find_total == 0 {
            self.in_thread_find_index = 0;
        } else if self.in_thread_find_index >= self.in_thread_find_total {
            self.in_thread_find_index = 0;
        }
    }

    /// Effective number of navigable rows in the Command Palette even when `items` is empty.
    pub fn command_palette_effective_count(&self) -> usize {
        if !self.command_palette.items.is_empty() {
            return self.command_palette.items.len();
        }
        match self.command_palette.mode {
            CommandPaletteMode::ThemePicker => ThemePreset::ALL.len(),
            CommandPaletteMode::Files => self.file_tree.iter().filter(|n| !n.is_dir).count().max(1),
            CommandPaletteMode::ProjectSearch => self.workspace_search_hits.len().max(1),
            CommandPaletteMode::AddProject => 1,
            CommandPaletteMode::Commands => 8 + self.threads.iter().filter(|t| !t.archived).take(6).count(),
        }
    }

    pub fn active_thread(&self) -> Option<&ThreadVm> {
        let id = self.active_thread_id.as_deref()?;
        self.threads.iter().find(|t| t.id == id)
    }

    pub fn active_project(&self) -> Option<&ProjectVm> {
        let proj_id = self
            .active_thread()
            .and_then(|t| t.project_id.as_deref())
            .or(self.sidebar_project_filter.as_deref())?;
        self.projects.iter().find(|p| p.id == proj_id)
    }

    pub fn active_timeline(&self) -> &[TimelineEntryVm] {
        self.active_thread_id
            .as_deref()
            .and_then(|id| self.timeline_by_thread.get(id))
            .map(Vec::as_slice)
            .unwrap_or(&[])
    }

    pub fn active_queued(&self) -> &[QueuedRunVm] {
        self.active_thread_id
            .as_deref()
            .and_then(|id| self.queued_by_thread.get(id))
            .map(Vec::as_slice)
            .unwrap_or(&[])
    }

    /// Threads filtered by current sidebar search query and project filter (excluding archived).
    pub fn filtered_threads(&self) -> Vec<&ThreadVm> {
        let q = self.sidebar_search.text.trim().to_ascii_lowercase();
        self.threads
            .iter()
            .filter(|t| !t.archived)
            .filter(|t| match self.sidebar_project_filter.as_deref() {
                None => true,
                Some(NO_PROJECT_FILTER_ID) => t.project_id.is_none(),
                Some(pid) => t.project_id.as_deref() == Some(pid),
            })
            .filter(|t| {
                if q.is_empty() {
                    return true;
                }
                t.title.to_ascii_lowercase().contains(&q)
                    || t.branch
                        .as_deref()
                        .is_some_and(|b| b.to_ascii_lowercase().contains(&q))
                    || t.search_snippet
                        .as_deref()
                        .is_some_and(|s| s.to_ascii_lowercase().contains(&q))
            })
            .collect()
    }

    /// Filtered threads grouped for a given Inbox section.
    pub fn threads_in_section(&self, section: SidebarSectionKind) -> Vec<&ThreadVm> {
        self.filtered_threads()
            .into_iter()
            .filter(|t| t.inbox_section() == section)
            .collect()
    }

    /// Apply a `UiAction`, updating reactive UI state and emitting backend `UiCommand`s.
    pub fn dispatch(&mut self, action: UiAction) {
        match action {
            // --- Shell & Navigation ---
            UiAction::ToggleSidebar => {
                self.sidebar_pane.toggle();
                self.emit_save_app_state();
            }
            UiAction::SetSidebarWidth(w) => {
                self.sidebar_pane.set_width(w);
                self.emit_save_app_state();
            }
            UiAction::ToggleRightPanel => {
                self.right_panel_open = !self.right_panel_open;
                if self.right_panel_open {
                    // Real T3 Code auto-hides the floating Thread Details card when Right Panel opens.
                    self.thread_details_open = false;
                    if self.right_panel_tabs.is_empty() {
                        let tab = RightPanelTabVm {
                            id: "tab-changes".to_string(),
                            kind: RightPanelTabKind::Changes,
                            title: "Diff".to_string(),
                            icon_name: "git-branch".to_string(),
                            target_ref: None,
                        };
                        self.active_right_tab_id = Some(tab.id.clone());
                        self.right_panel_tabs.push(tab);
                    }
                }
                self.emit_save_app_state();
            }
            UiAction::ToggleRightPanelMaximized => {
                if !self.right_panel_open {
                    self.right_panel_open = true;
                    self.thread_details_open = false;
                }
                self.right_panel_maximized = !self.right_panel_maximized;
                self.emit_save_app_state();
            }
            UiAction::SetRightPanelWidth(w) => {
                self.right_panel_width = w.clamp(layout::RIGHT_PANEL_MIN_W, 1100.0);
                self.emit_save_app_state();
            }
            UiAction::ToggleThreadDetails => {
                self.thread_details_open = !self.thread_details_open;
                self.emit_save_app_state();
            }
            UiAction::ToggleTerminalDrawer => {
                self.terminal_open = !self.terminal_open;
                if self.terminal_open && self.terminal_tabs.is_empty() {
                    self.emit(UiCommand::TerminalEnsureOpen {
                        thread_id: self.active_thread_id.clone(),
                    });
                }
                self.emit_save_app_state();
            }
            UiAction::SetTerminalHeight(h) => {
                self.terminal_height = h.clamp(layout::TERMINAL_MIN_H, 680.0);
                self.emit_save_app_state();
            }
            UiAction::NavigateBack => {
                if let Some(prev) = self.nav_back.pop() {
                    if let Some(curr) = self.active_thread_id.replace(prev.clone()) {
                        self.nav_forward.push(curr);
                    }
                    self.emit(UiCommand::SelectThread { thread_id: prev });
                    self.emit_save_app_state();
                }
            }
            UiAction::NavigateForward => {
                if let Some(next) = self.nav_forward.pop() {
                    if let Some(curr) = self.active_thread_id.replace(next.clone()) {
                        self.nav_back.push(curr);
                    }
                    self.emit(UiCommand::SelectThread { thread_id: next });
                    self.emit_save_app_state();
                }
            }
            UiAction::SetModHeld(held) => {
                self.mod_held = held;
            }

            // --- Projects & Threads ---
            UiAction::SelectThread(thread_id) => {
                if self.active_thread_id.as_deref() != Some(thread_id.as_str()) {
                    if let Some(prev) = self.active_thread_id.replace(thread_id.clone()) {
                        let prev_draft = self.composer.prompt.text.clone();
                        if prev_draft.trim().is_empty() {
                            self.drafts_by_thread.remove(&prev);
                        } else {
                            self.drafts_by_thread.insert(prev.clone(), prev_draft);
                        }
                        self.nav_back.push(prev);
                        self.nav_forward.clear();
                    }
                    if let Some(draft) = self.drafts_by_thread.get(&thread_id).cloned() {
                        self.composer.prompt.replace_text(&draft);
                    } else {
                        self.composer.prompt.clear();
                    }
                }
                if let Some(t) = self.threads.iter_mut().find(|t| t.id == thread_id) {
                    t.unread = false;
                }
                if self.in_thread_find_open {
                    self.recompute_in_thread_find_matches();
                }
                self.emit(UiCommand::SelectThread { thread_id });
                self.emit_save_app_state();
            }
            UiAction::CreateNewThread {
                project_id,
                env_mode,
            } => {
                let id = self.alloc_id("thread");
                let branch = project_id
                    .as_deref()
                    .and_then(|pid| self.projects.iter().find(|p| p.id == pid))
                    .map(|p| p.default_branch.clone());
                self.threads.insert(
                    0,
                    ThreadVm {
                        id: id.clone(),
                        project_id: project_id.clone(),
                        parent_thread_id: None,
                        title: "New thread".to_string(),
                        provider_id: self.composer.provider_id.clone(),
                        model_label: self.composer.model_label.clone(),
                        branch,
                        worktree_path: None,
                        environment_label: Some(self.composer.environment_label.clone()),
                        relative_time: "now".to_string(),
                        elapsed_working: None,
                        unread: false,
                        pinned: false,
                        settled: false,
                        archived: false,
                        is_draft: true,
                        is_subagent: false,
                        snoozed_until: None,
                        has_running_terminal: false,
                        pr_badge: None,
                        status: ThreadStatus::Idle,
                        search_snippet: None,
                    },
                );
                self.composer.env_mode = env_mode;
                if let Some(prev) = self.active_thread_id.replace(id.clone()) {
                    self.nav_back.push(prev);
                    self.nav_forward.clear();
                }
                self.emit(UiCommand::CreateThread {
                    project_id,
                    env_mode,
                    optimistic_id: Some(id),
                });
            }
            UiAction::SetProjectFilter(filter) => {
                self.sidebar_project_filter = filter;
                self.sidebar_project_menu_open = false;
                self.sidebar_project_menu_search.clear();
            }
            UiAction::ToggleProjectFilterMenu => {
                self.sidebar_project_menu_open = !self.sidebar_project_menu_open;
                if !self.sidebar_project_menu_open {
                    self.sidebar_project_menu_search.clear();
                }
            }
            UiAction::CloseProjectFilterMenu => {
                self.sidebar_project_menu_open = false;
                self.sidebar_project_menu_search.clear();
            }
            UiAction::ToggleProjectExpanded(project_id) => {
                if let Some(p) = self.projects.iter_mut().find(|p| p.id == project_id) {
                    p.expanded = !p.expanded;
                }
            }
            UiAction::ToggleProjectPinned(project_id) => {
                if let Some(p) = self.projects.iter_mut().find(|p| p.id == project_id) {
                    p.pinned = !p.pinned;
                }
                self.emit(UiCommand::ToggleProjectPinned { project_id });
            }
            UiAction::AddProject(path) => {
                let name = std::path::Path::new(&path)
                    .file_name()
                    .and_then(|s| s.to_str())
                    .unwrap_or("project")
                    .to_string();
                let monogram = name
                    .chars()
                    .next()
                    .unwrap_or('P')
                    .to_ascii_uppercase()
                    .to_string();
                let id = self.alloc_id("proj");
                self.projects.push(ProjectVm {
                    id,
                    name,
                    path: path.clone(),
                    monogram,
                    color_hue: 220,
                    default_branch: "main".to_string(),
                    default_env_mode: self.composer.env_mode,
                    pinned: false,
                    archived: false,
                    expanded: true,
                    environment_id: "local".to_string(),
                    scripts: Vec::new(),
                });
                self.active_dialog = None;
                self.emit(UiCommand::AddProject { path });
            }
            UiAction::PinThread { thread_id, pinned } => {
                if let Some(t) = self.threads.iter_mut().find(|t| t.id == thread_id) {
                    t.pinned = pinned;
                }
                self.emit(UiCommand::PinThread { thread_id, pinned });
            }
            UiAction::SettleThread { thread_id, settled } => {
                if let Some(t) = self.threads.iter_mut().find(|t| t.id == thread_id) {
                    t.settled = settled;
                }
                if settled {
                    self.undo_notice = Some(UndoNoticeVm {
                        label: "Thread settled · Undo (Ctrl+Z)".to_string(),
                        thread_id: thread_id.clone(),
                    });
                }
                self.emit(UiCommand::SettleThread { thread_id, settled });
            }
            UiAction::SnoozeThread { thread_id, until } => {
                if let Some(t) = self.threads.iter_mut().find(|t| t.id == thread_id) {
                    t.snoozed_until = until.clone();
                }
                self.emit(UiCommand::SnoozeThread { thread_id, until });
            }
            UiAction::RenameThread { thread_id, title } => {
                if let Some(t) = self.threads.iter_mut().find(|t| t.id == thread_id) {
                    t.title = title.clone();
                }
                self.emit(UiCommand::RenameThread { thread_id, title });
            }
            UiAction::StartInlineRename(thread_id) => {
                let current_title = self
                    .threads
                    .iter()
                    .find(|t| t.id == thread_id)
                    .map(|t| t.title.clone())
                    .unwrap_or_default();
                self.inline_rename_thread_id = Some(thread_id);
                self.inline_rename_edit.replace_text(&current_title);
            }
            UiAction::CommitInlineRename => {
                if let Some(thread_id) = self.inline_rename_thread_id.take() {
                    let title = self.inline_rename_edit.text.trim().to_string();
                    self.inline_rename_edit.clear();
                    if !title.is_empty() {
                        self.dispatch(UiAction::RenameThread { thread_id, title });
                    }
                }
            }
            UiAction::CancelInlineRename => {
                self.inline_rename_thread_id = None;
                self.inline_rename_edit.clear();
            }
            UiAction::RegenerateThreadTitle(thread_id) => {
                self.emit(UiCommand::RegenerateThreadTitle { thread_id });
            }
            UiAction::SearchThreadsFts(query) => {
                self.emit(UiCommand::SearchThreadsFts { query });
            }
            UiAction::ArchiveThread(thread_id) => {
                if let Some(t) = self.threads.iter_mut().find(|t| t.id == thread_id) {
                    t.archived = true;
                }
                if self.active_thread_id.as_deref() == Some(thread_id.as_str()) {
                    self.active_thread_id = self
                        .threads
                        .iter()
                        .find(|t| !t.archived)
                        .map(|t| t.id.clone());
                }
                self.emit(UiCommand::ArchiveThread { thread_id });
            }
            UiAction::UnarchiveThread(thread_id) => {
                if let Some(t) = self.threads.iter_mut().find(|t| t.id == thread_id) {
                    t.archived = false;
                }
                self.emit(UiCommand::UnarchiveThread { thread_id });
            }
            UiAction::DeleteThread(thread_id) => {
                self.threads.retain(|t| t.id != thread_id);
                self.timeline_by_thread.remove(&thread_id);
                self.queued_by_thread.remove(&thread_id);
                if self.active_thread_id.as_deref() == Some(thread_id.as_str()) {
                    self.active_thread_id = self
                        .threads
                        .iter()
                        .find(|t| !t.archived)
                        .map(|t| t.id.clone());
                }
                self.emit(UiCommand::DeleteThread { thread_id });
            }
            UiAction::MarkThreadUnread(thread_id) => {
                if let Some(t) = self.threads.iter_mut().find(|t| t.id == thread_id) {
                    t.unread = true;
                }
                self.emit(UiCommand::MarkThreadUnread { thread_id });
            }
            UiAction::UndoLastThreadAction => {
                if let Some(notice) = self.undo_notice.take() {
                    self.dispatch(UiAction::SettleThread {
                        thread_id: notice.thread_id,
                        settled: false,
                    });
                }
            }

            // --- Timeline ---
            UiAction::ToggleWorkLogCollapsed {
                thread_id,
                group_id,
            } => {
                if let Some(entries) = self.timeline_by_thread.get_mut(&thread_id) {
                    for entry in entries {
                        if let TimelineEntryVm::WorkLogGroup(g) = entry {
                            if g.id == group_id {
                                g.collapsed = !g.collapsed;
                            }
                        }
                    }
                }
            }
            UiAction::ToggleWorkLogItemExpanded {
                thread_id,
                group_id,
                item_id,
            } => {
                if let Some(entries) = self.timeline_by_thread.get_mut(&thread_id) {
                    for entry in entries {
                        if let TimelineEntryVm::WorkLogGroup(g) = entry {
                            if g.id == group_id {
                                if let Some(item) = g.items.iter_mut().find(|i| i.id == item_id) {
                                    item.expanded = !item.expanded;
                                }
                            }
                        }
                    }
                }
            }
            UiAction::ToggleReasoningExpanded {
                thread_id,
                group_id,
            } => {
                if let Some(entries) = self.timeline_by_thread.get_mut(&thread_id) {
                    for entry in entries {
                        if let TimelineEntryVm::WorkLogGroup(g) = entry {
                            if g.id == group_id {
                                g.reasoning_expanded = !g.reasoning_expanded;
                            }
                        }
                    }
                }
            }
            UiAction::RespondApproval {
                thread_id,
                request_id,
                decision_id,
            } => {
                if let Some(entries) = self.timeline_by_thread.get_mut(&thread_id) {
                    entries.retain(|e| {
                        !matches!(e, TimelineEntryVm::PendingApproval(a) if a.id == request_id)
                    });
                }
                self.emit(UiCommand::RespondApproval {
                    thread_id,
                    request_id,
                    decision_id,
                });
            }
            UiAction::TogglePlanExpanded { thread_id, plan_id } => {
                if let Some(entries) = self.timeline_by_thread.get_mut(&thread_id) {
                    for entry in entries {
                        if let TimelineEntryVm::ProposedPlan(p) = entry {
                            if p.id == plan_id {
                                p.expanded = !p.expanded;
                            }
                        }
                    }
                }
            }
            UiAction::ImplementPlan { thread_id, plan_id } => {
                self.composer.interaction_mode = super::view_models::InteractionMode::Default;
                if let Some(entries) = self.timeline_by_thread.get_mut(&thread_id) {
                    for entry in entries {
                        if let TimelineEntryVm::ProposedPlan(p) = entry {
                            if p.id == plan_id {
                                p.implemented = true;
                            }
                        }
                    }
                }
                self.emit(UiCommand::ImplementPlan { thread_id, plan_id });
            }
            UiAction::SavePlanToFile { path, markdown } => {
                self.active_dialog = None;
                self.emit(UiCommand::SavePlanToFile { path, markdown });
            }
            UiAction::RevertCheckpoint {
                thread_id,
                checkpoint_id,
            } => {
                self.emit(UiCommand::RevertCheckpoint {
                    thread_id,
                    checkpoint_id,
                });
            }
            UiAction::ForkThreadFromMessage {
                thread_id,
                message_id,
            } => {
                self.emit(UiCommand::ForkThread {
                    thread_id,
                    message_id,
                });
            }
            UiAction::OpenInThreadFind => {
                self.in_thread_find_open = true;
                self.recompute_in_thread_find_matches();
            }
            UiAction::CloseInThreadFind => {
                self.in_thread_find_open = false;
                self.in_thread_find.clear();
                self.in_thread_find_matches.clear();
                self.in_thread_find_index = 0;
                self.in_thread_find_total = 0;
            }
            UiAction::UpdateInThreadFindQuery => {
                self.recompute_in_thread_find_matches();
            }
            UiAction::StepInThreadFind(delta) => {
                self.recompute_in_thread_find_matches();
                if self.in_thread_find_total > 0 {
                    let total = self.in_thread_find_total as isize;
                    let next = (self.in_thread_find_index as isize + delta as isize)
                        .rem_euclid(total) as usize;
                    self.in_thread_find_index = next;
                }
            }

            // --- Composer ---
            UiAction::SendPrompt { steer } => {
                let text = self.composer.prompt.text.trim().to_string();
                if text.is_empty() && self.composer.attachments.is_empty() {
                    return;
                }
                let Some(thread_id) = self.active_thread_id.clone() else {
                    return;
                };
                if let Some(edit_id) = self.composer.editing_queued_id.take() {
                    if let Some(queue) = self.queued_by_thread.get_mut(&thread_id) {
                        if let Some(item) = queue.iter_mut().find(|q| q.id == edit_id) {
                            item.text = text.clone();
                        }
                    }
                    self.composer.prompt.clear();
                    self.emit(UiCommand::EditQueuedRun {
                        thread_id,
                        run_id: edit_id,
                        text,
                    });
                    return;
                }
                if !text.is_empty() {
                    if self.composer_prompt_history.last().map(String::as_str) != Some(text.as_str())
                    {
                        self.composer_prompt_history.push(text.clone());
                    }
                    self.composer_prompt_history_idx = None;
                }
                let attachments = std::mem::take(&mut self.composer.attachments);
                let fast_mode = self.composer.fast_mode;
                let compact_before_send = self.composer.compact_before_send;
                self.composer.compact_before_send = false;
                let msg_id = self.alloc_id("msg");
                self.timeline_by_thread
                    .entry(thread_id.clone())
                    .or_default()
                    .push(TimelineEntryVm::UserMessage(UserMessageVm {
                        id: msg_id,
                        text: text.clone(),
                        timestamp: "now".to_string(),
                        chips: Vec::new(),
                        images: Vec::new(),
                        checkpoint_id: None,
                        automation_source: None,
                    }));
                if let Some(t) = self.threads.iter_mut().find(|t| t.id == thread_id) {
                    t.is_draft = false;
                    t.status = ThreadStatus::Working;
                }
                self.composer.prompt.clear();
                self.drafts_by_thread.remove(&thread_id);
                self.emit(UiCommand::SendMessage {
                    thread_id,
                    text,
                    steer,
                    provider_id: self.composer.provider_id.clone(),
                    model_id: self.composer.model_id.clone(),
                    effort: self.composer.effort,
                    permission_mode: self.composer.permission_mode,
                    interaction_mode: self.composer.interaction_mode,
                    attachments,
                    fast_mode,
                    compact_before_send,
                });
            }
            UiAction::InterruptActiveRun => {
                if let Some(thread_id) = self.active_thread_id.clone() {
                    if let Some(t) = self.threads.iter_mut().find(|t| t.id == thread_id) {
                        t.status = ThreadStatus::Idle;
                    }
                    self.emit(UiCommand::InterruptRun { thread_id });
                }
            }
            UiAction::EditQueuedRun(run_id) => {
                if let Some(thread_id) = self.active_thread_id.as_deref() {
                    if let Some(item) = self
                        .queued_by_thread
                        .get(thread_id)
                        .and_then(|q| q.iter().find(|r| r.id == run_id))
                    {
                        self.composer.prompt.replace_text(&item.text);
                        self.composer.editing_queued_id = Some(run_id);
                    }
                }
            }
            UiAction::CancelEditQueuedRun => {
                self.composer.editing_queued_id = None;
                self.composer.prompt.clear();
            }
            UiAction::RemoveQueuedRun(run_id) => {
                if let Some(thread_id) = self.active_thread_id.clone() {
                    if let Some(q) = self.queued_by_thread.get_mut(&thread_id) {
                        q.retain(|r| r.id != run_id);
                    }
                    self.emit(UiCommand::CancelQueuedRun { thread_id, run_id });
                }
            }
            UiAction::SteerQueuedRun(run_id) => {
                if let Some(thread_id) = self.active_thread_id.clone() {
                    let removed = self
                        .queued_by_thread
                        .get_mut(&thread_id)
                        .and_then(|q| {
                            q.iter()
                                .position(|r| r.id == run_id)
                                .map(|idx| q.remove(idx))
                        });
                    if let Some(item) = removed {
                        self.emit(UiCommand::SendMessage {
                            thread_id,
                            text: item.text,
                            steer: true,
                            provider_id: self.composer.provider_id.clone(),
                            model_id: self.composer.model_id.clone(),
                            effort: self.composer.effort,
                            permission_mode: self.composer.permission_mode,
                            interaction_mode: self.composer.interaction_mode,
                            attachments: Vec::new(),
                            fast_mode: self.composer.fast_mode,
                            compact_before_send: false,
                        });
                    }
                }
            }
            UiAction::SelectUserInputOption {
                question_idx,
                option_id,
            } => {
                if let Some(panel) = &mut self.composer.pending_user_input {
                    if let Some(q) = panel.questions.get_mut(question_idx) {
                        if q.multi_select {
                            if let Some(opt) = q.options.iter_mut().find(|o| o.id == option_id) {
                                opt.selected = !opt.selected;
                            }
                        } else {
                            for opt in &mut q.options {
                                opt.selected = opt.id == option_id;
                            }
                        }
                    }
                }
            }
            UiAction::StepUserInputQuestion(delta) => {
                if let Some(panel) = &mut self.composer.pending_user_input {
                    if !panel.questions.is_empty() {
                        let max = panel.questions.len().saturating_sub(1) as isize;
                        let next = (panel.active_index as isize + delta as isize).clamp(0, max);
                        panel.active_index = next as usize;
                    }
                }
            }
            UiAction::SubmitUserInput => {
                if let (Some(thread_id), Some(panel)) = (
                    self.active_thread_id.clone(),
                    self.composer.pending_user_input.take(),
                ) {
                    let answers = panel
                        .questions
                        .into_iter()
                        .map(|q| {
                            let selected: Vec<String> = q
                                .options
                                .into_iter()
                                .filter(|o| o.selected)
                                .map(|o| o.id)
                                .collect();
                            (q.id, selected, q.custom_answer)
                        })
                        .collect();
                    self.emit(UiCommand::SubmitUserInput {
                        thread_id,
                        request_id: panel.request_id,
                        answers,
                    });
                }
            }
            UiAction::AddAttachment(att) => {
                self.composer.attachments.push(att);
            }
            UiAction::RemoveAttachment(id) => {
                self.composer.attachments.retain(|a| a.id != id);
            }
            UiAction::ToggleModelPicker => {
                self.composer.model_picker_open = !self.composer.model_picker_open;
                if !self.composer.model_picker_open {
                    self.model_picker_permissions_menu_open = false;
                }
            }
            UiAction::SetModelPickerProviderFilter(f) => {
                self.composer.model_picker_provider_filter = f;
            }
            UiAction::SelectModel {
                provider_id,
                model_id,
                model_label,
            } => {
                let default_eff = self
                    .providers
                    .iter()
                    .find(|p| p.id == provider_id)
                    .and_then(|p| p.models.iter().find(|m| m.id == model_id))
                    .and_then(|m| {
                        m.default_effort
                            .clone()
                            .or_else(|| m.reasoning_efforts.first().cloned())
                    });
                self.composer.provider_id = provider_id;
                self.composer.model_id = model_id;
                self.composer.model_label = model_label;
                if let Some(eff_id) = default_eff {
                    self.composer_effort_id = eff_id.clone();
                    if let Some(mapped) = parse_reasoning_effort(&eff_id) {
                        self.composer.effort = mapped;
                    }
                }
                self.composer.model_picker_open = false;
                self.model_picker_permissions_menu_open = false;
            }
            UiAction::ToggleModelFavorite {
                provider_id,
                model_id,
            } => {
                if let Some(p) = self.providers.iter_mut().find(|p| p.id == provider_id) {
                    if let Some(m) = p.models.iter_mut().find(|m| m.id == model_id) {
                        m.favorite = !m.favorite;
                    }
                }
                self.emit(UiCommand::ToggleModelFavorite {
                    provider_id,
                    model_id,
                });
            }
            UiAction::SetReasoningEffort(effort) => {
                self.composer.effort = effort;
                self.composer_effort_id = match effort {
                    ReasoningEffort::Low => "low",
                    ReasoningEffort::Medium => "medium",
                    ReasoningEffort::High => "high",
                    ReasoningEffort::Max => "max",
                    ReasoningEffort::XHigh => "xhigh",
                }
                .to_string();
            }
            UiAction::SetComposerEffortId(effort_id) => {
                if let Some(mapped) = parse_reasoning_effort(&effort_id) {
                    self.composer.effort = mapped;
                }
                self.composer_effort_id = effort_id;
            }
            UiAction::ToggleFastMode => {
                self.composer.fast_mode = !self.composer.fast_mode;
            }
            UiAction::ToggleCompactBeforeSend => {
                self.composer.compact_before_send = !self.composer.compact_before_send;
            }
            UiAction::SetPermissionMode(mode) => {
                self.composer.permission_mode = mode;
            }
            UiAction::ToggleInteractionMode => {
                self.composer.interaction_mode = match self.composer.interaction_mode {
                    super::view_models::InteractionMode::Default => {
                        super::view_models::InteractionMode::Plan
                    }
                    super::view_models::InteractionMode::Plan => {
                        super::view_models::InteractionMode::Default
                    }
                };
            }
            UiAction::SetWorkspaceEnvMode(mode) => {
                self.composer.env_mode = mode;
            }
            UiAction::ToggleBranchPicker => {
                self.composer.branch_picker_open = !self.composer.branch_picker_open;
            }
            UiAction::SelectBranch(branch) => {
                self.composer.branch = branch.clone();
                self.composer.branch_picker_open = false;
                self.thread_details.branch = branch.clone();
                self.emit(UiCommand::SelectBranch { branch });
            }
            UiAction::CreateBranch { name, worktree } => {
                self.composer.branch_picker_open = false;
                self.emit(UiCommand::CreateBranch { name, worktree });
            }
            UiAction::StashPrompt => {
                let text = self.composer.prompt.text.trim().to_string();
                if !text.is_empty() {
                    self.composer_stashed_prompts.push(text);
                    self.composer.stash_count = self.composer_stashed_prompts.len();
                    self.composer.prompt.clear();
                    self.emit_save_app_state();
                }
            }
            UiAction::PopStashedPrompt => {
                if let Some(stashed) = self.composer_stashed_prompts.pop() {
                    self.composer.stash_count = self.composer_stashed_prompts.len();
                    self.composer.prompt.replace_text(&stashed);
                    self.emit_save_app_state();
                }
            }
            UiAction::StepPromptHistory(delta) => {
                let len = self.composer_prompt_history.len();
                if len == 0 {
                    return;
                }
                let next_idx = match self.composer_prompt_history_idx {
                    None if delta < 0 => Some(len - 1),
                    None => None,
                    Some(i) if delta < 0 => Some(i.saturating_sub(1)),
                    Some(i) => {
                        if i + 1 >= len {
                            None
                        } else {
                            Some(i + 1)
                        }
                    }
                };
                self.composer_prompt_history_idx = next_idx;
                match next_idx {
                    Some(idx) => self
                        .composer
                        .prompt
                        .replace_text(&self.composer_prompt_history[idx]),
                    None => self.composer.prompt.clear(),
                }
            }
            UiAction::CloseComposerPopup => {
                self.composer.popup_kind = None;
                self.composer.popup_items.clear();
                self.composer.popup_selected = 0;
            }
            UiAction::DismissBanner(idx) => {
                if idx < self.composer.banners.len() {
                    self.composer.banners.remove(idx);
                }
            }
            UiAction::LoadWorkspaceSkills => {
                self.emit(UiCommand::LoadWorkspaceSkills);
            }

            // --- Right Panel (Diff & Files) ---
            UiAction::OpenRightPanelTab {
                kind,
                title,
                target_ref,
            } => {
                self.right_panel_open = true;
                self.thread_details_open = false;
                if let Some(existing) = self
                    .right_panel_tabs
                    .iter()
                    .find(|t| t.kind == kind && t.target_ref == target_ref)
                {
                    self.active_right_tab_id = Some(existing.id.clone());
                    self.emit_save_app_state();
                    return;
                }
                let id = self.alloc_id("rtab");
                let icon_name = match kind {
                    RightPanelTabKind::Changes => "git-branch",
                    RightPanelTabKind::Files => "folder-tree",
                    RightPanelTabKind::FilePreview => "file-text",
                    RightPanelTabKind::SideChat => "messages-square",
                    RightPanelTabKind::Terminal => "terminal",
                    RightPanelTabKind::PullRequest => "git-pull-request",
                    RightPanelTabKind::Issue => "circle-dot",
                }
                .to_string();
                self.right_panel_tabs.push(RightPanelTabVm {
                    id: id.clone(),
                    kind,
                    title,
                    icon_name,
                    target_ref,
                });
                self.active_right_tab_id = Some(id);
                if kind == RightPanelTabKind::PullRequest {
                    self.emit(UiCommand::LoadPullRequests);
                } else if kind == RightPanelTabKind::Issue {
                    self.emit(UiCommand::LoadIssues);
                }
                self.emit_save_app_state();
            }
            UiAction::SelectRightPanelTab(tab_id) => {
                self.active_right_tab_id = Some(tab_id);
            }
            UiAction::CloseRightPanelTab(tab_id) => {
                self.right_panel_tabs.retain(|t| t.id != tab_id);
                if self.active_right_tab_id.as_deref() == Some(tab_id.as_str()) {
                    self.active_right_tab_id =
                        self.right_panel_tabs.last().map(|t| t.id.clone());
                }
                if self.right_panel_tabs.is_empty() {
                    self.right_panel_open = false;
                    self.right_panel_maximized = false;
                }
                self.emit_save_app_state();
            }
            UiAction::SetDiffScope(scope) => {
                self.diff_scope = scope;
                self.diff_scope_menu_open = false;
                self.emit(UiCommand::RefreshDiffScope {
                    scope,
                    base_ref: Some(self.composer.branch.clone()),
                    turn_id: None,
                });
            }
            UiAction::SetDiffLayout(layout) => {
                self.diff_layout = layout;
                self.settings.diff_layout = layout;
                self.emit_save_settings();
            }
            UiAction::ToggleDiffFileTree => self.diff_show_tree = !self.diff_show_tree,
            UiAction::ToggleDiffHideTests => {
                self.diff_hide_tests = !self.diff_hide_tests;
                self.settings.diff_hide_test_files = self.diff_hide_tests;
                self.emit_save_settings();
            }
            UiAction::ToggleDiffWrap => {
                self.diff_wrap = !self.diff_wrap;
                self.settings.diff_wrap_lines = self.diff_wrap;
                self.emit_save_settings();
            }
            UiAction::ToggleDiffFileCollapsed(path) => {
                if let Some(f) = self.diff_files.iter_mut().find(|f| f.path == path) {
                    f.collapsed = !f.collapsed;
                }
            }
            UiAction::CollapseAllDiffFiles(collapsed) => {
                for f in &mut self.diff_files {
                    f.collapsed = collapsed;
                }
            }
            UiAction::ToggleStageFile(path) => {
                if let Some(f) = self.diff_files.iter_mut().find(|f| f.path == path) {
                    f.staged = !f.staged;
                    let staged = f.staged;
                    self.emit(UiCommand::GitStageToggle { path, staged });
                }
            }
            UiAction::GitDiscardFile(path) => {
                self.diff_files.retain(|f| f.path != path);
                self.emit(UiCommand::GitDiscardFile { path });
            }
            UiAction::OpenFilePreview {
                path,
                highlight_line,
            } => {
                let title = std::path::Path::new(&path)
                    .file_name()
                    .and_then(|s| s.to_str())
                    .unwrap_or(&path)
                    .to_string();
                self.dispatch(UiAction::OpenRightPanelTab {
                    kind: RightPanelTabKind::FilePreview,
                    title,
                    target_ref: Some(path.clone()),
                });
                self.emit(UiCommand::OpenFile {
                    path,
                    highlight_line,
                });
            }
            UiAction::OpenFileInEditor { path, line } => {
                self.emit(UiCommand::OpenFileInEditor { path, line });
            }
            UiAction::ToggleFileDirExpanded(path) => {
                let mut now_expanded = false;
                if let Some(n) = self.file_tree.iter_mut().find(|n| n.path == path) {
                    n.expanded = !n.expanded;
                    now_expanded = n.expanded;
                }
                if now_expanded {
                    self.emit(UiCommand::ExpandFileTreeDir { rel_path: path });
                }
            }
            UiAction::RefreshFileTree => {
                self.emit(UiCommand::RefreshFileTree);
            }
            UiAction::ToggleMarkdownPreviewMode => {
                if let Some(preview) = &mut self.file_preview {
                    preview.render_markdown_preview = !preview.render_markdown_preview;
                }
            }
            UiAction::RunProjectScript(script_id) => {
                self.emit(UiCommand::RunProjectScript { script_id });
            }
            UiAction::StopProjectScript(script_id) => {
                self.emit(UiCommand::StopProjectScript { script_id });
            }
            UiAction::OpenInFavoriteEditor => {
                self.emit(UiCommand::OpenInEditor {
                    editor: self.thread_details.favorite_editor.clone(),
                    path: self.thread_details.workspace_path.clone(),
                });
            }
            UiAction::GitCommit {
                message,
                push,
                create_pr,
            } => {
                self.active_dialog = None;
                self.emit(UiCommand::GitCommitStacked {
                    message,
                    push,
                    create_pr,
                });
            }
            UiAction::GitPush => self.emit(UiCommand::GitPush),
            UiAction::GitPull => self.emit(UiCommand::GitPull),
            UiAction::LoadPullRequests => self.emit(UiCommand::LoadPullRequests),
            UiAction::LoadIssues => self.emit(UiCommand::LoadIssues),
            UiAction::SendSideChatMessage { thread_id, text } => {
                let trimmed = text.trim().to_string();
                if !trimmed.is_empty() {
                    let msg_id = self.alloc_id("side-msg");
                    self.timeline_by_thread
                        .entry(thread_id.clone())
                        .or_default()
                        .push(TimelineEntryVm::UserMessage(UserMessageVm {
                            id: msg_id,
                            text: trimmed.clone(),
                            timestamp: "now".to_string(),
                            chips: Vec::new(),
                            images: Vec::new(),
                            checkpoint_id: None,
                            automation_source: None,
                        }));
                    self.side_chat_input_edit.clear();
                    self.emit(UiCommand::SendSideChatMessage {
                        thread_id,
                        text: trimmed,
                    });
                }
            }

            // --- Terminal ---
            UiAction::SelectTerminalTab(tab_id) => {
                self.active_terminal_tab_id = Some(tab_id);
            }
            UiAction::NewTerminalTab => {
                self.terminal_open = true;
                self.emit(UiCommand::TerminalNew);
                self.emit_save_app_state();
            }
            UiAction::SplitTerminal { vertical } => {
                self.terminal_open = true;
                if let Some(tab_id) = self.active_terminal_tab_id.clone() {
                    let axis = if vertical {
                        SplitAxis::Vertical
                    } else {
                        SplitAxis::Horizontal
                    };
                    self.emit(UiCommand::TerminalSplitPane { tab_id, axis });
                } else {
                    self.emit(UiCommand::TerminalEnsureOpen {
                        thread_id: self.active_thread_id.clone(),
                    });
                }
            }
            UiAction::TerminalResize {
                session_id,
                cols,
                rows,
            } => {
                self.emit(UiCommand::TerminalResize {
                    session_id,
                    cols,
                    rows,
                });
            }
            UiAction::TerminalPaste { session_id, text } => {
                self.emit(UiCommand::TerminalPaste { session_id, text });
            }
            UiAction::TerminalScrollback { session_id, delta } => {
                self.emit(UiCommand::TerminalScrollback { session_id, delta });
            }
            UiAction::CloseTerminalTab(tab_id) => {
                self.terminal_tabs.retain(|t| t.id != tab_id);
                if self.active_terminal_tab_id.as_deref() == Some(tab_id.as_str()) {
                    self.active_terminal_tab_id = self.terminal_tabs.last().map(|t| t.id.clone());
                }
                if self.terminal_tabs.is_empty() {
                    self.terminal_open = false;
                }
                self.emit(UiCommand::TerminalClose { tab_id });
                self.emit_save_app_state();
            }
            UiAction::ClearActiveTerminal => {
                if let Some(tab_id) = self.active_terminal_tab_id.clone() {
                    if let Some(tab) = self.terminal_tabs.iter_mut().find(|t| t.id == tab_id) {
                        for pane in &mut tab.panes {
                            pane.grid.lines.clear();
                            pane.grid.cursor_row = 0;
                            pane.grid.cursor_col = 0;
                        }
                    }
                    self.emit(UiCommand::TerminalClear { tab_id });
                }
            }
            UiAction::SendTerminalInput { pane_id, data } => {
                self.emit(UiCommand::TerminalInput { pane_id, data });
            }

            // --- Command Palette, Settings, Usage & Dialogs ---
            UiAction::OpenCommandPalette(mode) => {
                self.command_palette.open = true;
                self.command_palette.mode = mode;
                self.command_palette.selected_index = 0;
                self.palette_preview_theme = None;
            }
            UiAction::CloseCommandPalette => {
                self.command_palette.open = false;
                self.command_palette.query.clear();
                self.command_palette.selected_index = 0;
                self.palette_preview_theme = None;
            }
            UiAction::StepCommandPaletteSelection(delta) => {
                let len = self.command_palette_effective_count();
                if len > 0 {
                    let next = (self.command_palette.selected_index as isize + delta as isize)
                        .rem_euclid(len as isize) as usize;
                    self.command_palette.selected_index = next;
                    if self.command_palette.mode == CommandPaletteMode::ThemePicker {
                        if let Some(&preset) = ThemePreset::ALL.get(next) {
                            self.palette_preview_theme = Some(preset);
                        }
                    }
                }
            }
            UiAction::ExecuteCommandPaletteItem(_item_id) => {
                self.command_palette.open = false;
                self.palette_preview_theme = None;
            }
            UiAction::SetPalettePreviewTheme(preview) => {
                self.palette_preview_theme = preview;
            }
            UiAction::SearchWorkspaceFiles(query) => {
                self.emit(UiCommand::SearchWorkspaceFiles { query });
            }
            UiAction::SearchWorkspaceContents(query) => {
                self.emit(UiCommand::SearchWorkspaceContents { query });
            }
            UiAction::OpenSettings(category) => {
                self.settings_open = true;
                self.settings.active_category = category;
                if category == SettingsCategory::Providers
                    && self.selected_settings_provider_id.is_none()
                {
                    if let Some(first_id) = self.providers.first().map(|p| p.id.clone()) {
                        self.load_settings_provider_edits(&first_id);
                        self.selected_settings_provider_id = Some(first_id);
                    }
                }
            }
            UiAction::CloseSettings => {
                self.settings_open = false;
            }
            UiAction::SelectSettingsProvider(provider_id) => {
                self.load_settings_provider_edits(&provider_id);
                self.selected_settings_provider_id = Some(provider_id);
            }
            UiAction::SelectSettingsProject(project_id) => {
                self.selected_settings_project_id = project_id;
            }
            UiAction::RefreshProviders => {
                self.emit(UiCommand::RefreshProviders);
            }
            UiAction::ToggleProviderEnabled {
                provider_id,
                enabled,
            } => {
                if let Some(p) = self.providers.iter_mut().find(|p| p.id == provider_id) {
                    p.enabled = enabled;
                    if !enabled {
                        p.status = ProviderHealthStatus::Disabled;
                    } else if p.installed {
                        p.status = ProviderHealthStatus::Ready;
                    }
                }
                self.emit(UiCommand::ToggleProviderEnabled {
                    provider_id,
                    enabled,
                });
            }
            UiAction::ToggleModelEnabled {
                provider_id,
                model_id,
                enabled,
            } => {
                if let Some(p) = self.providers.iter_mut().find(|p| p.id == provider_id) {
                    if let Some(m) = p.models.iter_mut().find(|m| m.id == model_id) {
                        m.enabled = enabled;
                        m.visible = enabled;
                    }
                }
                self.emit(UiCommand::ToggleModelEnabled {
                    provider_id,
                    model_id,
                    enabled,
                });
            }
            UiAction::AddCustomModel {
                provider_id,
                slug,
                display_name,
            } => {
                let trimmed = slug.trim().to_string();
                if !trimmed.is_empty() {
                    let label = if display_name.trim().is_empty() {
                        trimmed.clone()
                    } else {
                        display_name.trim().to_string()
                    };
                    if let Some(p) = self.providers.iter_mut().find(|p| p.id == provider_id) {
                        if !p.models.iter().any(|m| m.id == trimmed) {
                            p.models.push(ModelVm {
                                id: trimmed.clone(),
                                label: label.clone(),
                                short_label: label.clone(),
                                provider_id: provider_id.clone(),
                                favorite: false,
                                visible: true,
                                capabilities: ModelCapabilitiesVm::default(),
                                reasoning_efforts: Vec::new(),
                                default_effort: None,
                                supports_fast: false,
                                sub_provider: None,
                                is_default: false,
                                is_legacy: false,
                                enabled: true,
                            });
                        }
                    }
                    self.settings_custom_model_edit.clear();
                    self.emit(UiCommand::AddCustomModel {
                        provider_id,
                        slug: trimmed,
                        display_name: label,
                    });
                }
            }
            UiAction::UpdateProviderConfig {
                provider_id,
                binary_path,
                home_dir,
                shadow_home,
                launch_args,
            } => {
                if let Some(p) = self.providers.iter_mut().find(|p| p.id == provider_id) {
                    p.binary_path = binary_path.clone();
                    p.home_dir = home_dir.clone();
                    p.shadow_home = shadow_home.clone();
                    p.launch_args = launch_args.clone();
                }
                self.emit(UiCommand::UpdateProviderConfig {
                    provider_id,
                    binary_path,
                    home_dir,
                    shadow_home,
                    launch_args,
                });
            }
            UiAction::ProviderLogin { provider_id } => {
                self.emit(UiCommand::ProviderLogin { provider_id });
            }
            UiAction::ProviderLogout { provider_id } => {
                self.emit(UiCommand::ProviderLogout { provider_id });
            }
            UiAction::RemoveProject { project_id } => {
                self.projects.retain(|p| p.id != project_id);
                if self.selected_settings_project_id.as_deref() == Some(project_id.as_str()) {
                    self.selected_settings_project_id = None;
                }
                if self.sidebar_project_filter.as_deref() == Some(project_id.as_str()) {
                    self.sidebar_project_filter = None;
                }
                self.emit(UiCommand::RemoveProject { project_id });
            }
            UiAction::UpsertKeybinding { command, key, when } => {
                if let Some(row) = self
                    .settings
                    .keybindings
                    .iter_mut()
                    .find(|kb| kb.command == command)
                {
                    row.chord = key.clone();
                    row.when_clause = when.clone();
                    row.customized = true;
                } else {
                    self.settings.keybindings.push(KeybindingRowVm {
                        command: command.clone(),
                        label: command.clone(),
                        chord: key.clone(),
                        when_clause: when.clone(),
                        customized: true,
                    });
                }
                self.emit(UiCommand::UpsertKeybinding { command, key, when });
            }
            UiAction::ResetKeybindings => {
                for kb in &mut self.settings.keybindings {
                    kb.customized = false;
                }
                self.emit(UiCommand::ResetKeybindings);
            }
            UiAction::RestoreDefaultSettings => {
                let category = self.settings.active_category;
                self.settings = SettingsVm {
                    active_category: category,
                    ..SettingsVm::default()
                };
                self.diff_layout = self.settings.diff_layout;
                self.diff_hide_tests = self.settings.diff_hide_test_files;
                self.diff_wrap = self.settings.diff_wrap_lines;
                self.emit(UiCommand::RestoreDefaultSettings);
                self.emit_save_settings();
            }
            UiAction::PairRemoteDevice {
                control_plane_url,
                code,
            } => {
                self.emit(UiCommand::PairRemoteDevice {
                    control_plane_url,
                    code,
                });
            }
            UiAction::UpdateSettings(next) => {
                self.settings = *next;
                self.diff_layout = self.settings.diff_layout;
                self.diff_hide_tests = self.settings.diff_hide_test_files;
                self.diff_wrap = self.settings.diff_wrap_lines;
                self.thread_details.favorite_editor = self.settings.default_editor.clone();
                self.emit_save_settings();
            }
            UiAction::SetThemePreset(preset) => {
                self.settings.theme_preset = preset;
                self.palette_preview_theme = None;
                self.emit_save_settings();
            }
            UiAction::SetAppearanceMode(mode) => {
                self.settings.appearance = mode;
                self.emit_save_settings();
            }
            UiAction::CycleAppearanceMode => {
                self.settings.appearance = self.settings.appearance.cycle();
                self.emit_save_settings();
            }
            UiAction::SetContrastPct(pct) => {
                self.settings.contrast_pct = pct.clamp(50, 200);
                self.emit_save_settings();
            }
            UiAction::SetGlassOpacityPct(pct) => {
                self.settings.glass_opacity_pct = pct.clamp(40, 100);
                self.emit_save_settings();
            }
            UiAction::SetChatWidth(width) => {
                self.settings.chat_width = width;
                self.emit_save_settings();
            }
            UiAction::SetTypography(ty) => {
                self.settings.typography = ty.clamped();
                self.emit_save_settings();
            }
            UiAction::SetSendShortcut(shortcut) => {
                self.settings.send_shortcut = shortcut;
                self.emit_save_settings();
            }
            UiAction::SetFollowUpBehavior(behavior) => {
                self.settings.follow_up_behavior = behavior;
                self.emit_save_settings();
            }
            UiAction::SetToolCallVisibility(vis) => {
                self.settings.tool_visibility = vis;
                self.emit_save_settings();
            }
            UiAction::SetEffortDisplay(disp) => {
                self.settings.effort_display = disp;
                self.emit_save_settings();
            }
            UiAction::SetTimestampFormat(fmt) => {
                self.settings.timestamp_format = fmt;
                self.emit_save_settings();
            }
            UiAction::SetSidebarMode(mode) => {
                self.settings.sidebar_mode = mode;
                self.emit_save_settings();
            }
            UiAction::SetDiffColorScheme(scheme) => {
                self.settings.diff_color_scheme = scheme;
                self.emit_save_settings();
            }
            UiAction::SetDefaultEditor(editor) => {
                self.settings.default_editor = editor.clone();
                self.thread_details.favorite_editor = editor;
                self.emit_save_settings();
            }
            UiAction::SetAutoSettleDays(days) => {
                self.settings.auto_settle_days = days.clamp(1, 365);
                self.emit_save_settings();
            }
            UiAction::OpenUsage => {
                self.usage_open = true;
                self.emit(UiCommand::RefreshUsage {
                    period: self.usage.period,
                    env_filter: self.usage.env_filter.clone(),
                    provider_filter: self.usage.provider_filter.clone(),
                });
            }
            UiAction::CloseUsage => {
                self.usage_open = false;
            }
            UiAction::SetUsageMetric(metric) => {
                self.usage.metric = metric;
                self.emit(UiCommand::RefreshUsage {
                    period: self.usage.period,
                    env_filter: self.usage.env_filter.clone(),
                    provider_filter: self.usage.provider_filter.clone(),
                });
            }
            UiAction::SetUsagePeriod(period) => {
                self.usage.period = period;
                self.emit(UiCommand::RefreshUsage {
                    period,
                    env_filter: self.usage.env_filter.clone(),
                    provider_filter: self.usage.provider_filter.clone(),
                });
            }
            UiAction::SetUsageEnvFilter(env_filter) => {
                self.usage.env_filter = env_filter.clone();
                self.emit(UiCommand::RefreshUsage {
                    period: self.usage.period,
                    env_filter,
                    provider_filter: self.usage.provider_filter.clone(),
                });
            }
            UiAction::SetUsageProviderFilter(provider_filter) => {
                self.usage.provider_filter = provider_filter.clone();
                self.emit(UiCommand::RefreshUsage {
                    period: self.usage.period,
                    env_filter: self.usage.env_filter.clone(),
                    provider_filter,
                });
            }
            UiAction::RefreshUsage {
                period,
                env_filter,
                provider_filter,
            } => {
                self.usage.period = period;
                self.usage.env_filter = env_filter.clone();
                self.usage.provider_filter = provider_filter.clone();
                self.emit(UiCommand::RefreshUsage {
                    period,
                    env_filter,
                    provider_filter,
                });
            }
            UiAction::OpenDialog(dialog) => {
                self.sidebar_project_menu_open = false;
                self.sidebar_project_menu_search.clear();
                match &dialog {
                    DialogVm::AddProject { path_input, .. } => {
                        self.dialog_add_project_path_edit.replace_text(path_input);
                        self.dialog_add_project_title_edit.clear();
                    }
                    DialogVm::SavePlan { relative_path, .. } => {
                        self.dialog_save_plan_path_edit.replace_text(relative_path);
                    }
                    DialogVm::Commit {
                        message,
                        push_after,
                        create_pr_after,
                    } => {
                        self.dialog_commit_msg_edit.replace_text(message);
                        self.dialog_commit_push = *push_after;
                        self.dialog_commit_create_pr = *create_pr_after;
                    }
                    _ => {}
                }
                self.active_dialog = Some(dialog);
            }
            UiAction::CloseDialog => {
                self.active_dialog = None;
            }
            UiAction::PushToast {
                kind,
                message,
                action_label,
            } => {
                let id = self.alloc_id("toast");
                self.toasts.push(ToastVm {
                    id,
                    kind,
                    message,
                    action_label,
                });
            }
            UiAction::DismissToast(id) => {
                self.toasts.retain(|t| t.id != id);
            }
        }
    }

    /// Sync the Settings -> Providers mutable TextEdit fields from the selected `ProviderVm`.
    pub fn load_settings_provider_edits(&mut self, provider_id: &str) {
        if let Some(p) = self.providers.iter().find(|p| p.id == provider_id).cloned() {
            self.settings_provider_binary_edit.replace_text(&p.binary_path);
            self.settings_provider_home_edit.replace_text(&p.home_dir);
            self.settings_provider_shadow_edit.replace_text(&p.shadow_home);
            self.settings_provider_args_edit.replace_text(&p.launch_args);
        }
    }

    /// Push a quick info toast helper.
    pub fn notify(&mut self, kind: ToastKind, message: impl Into<String>) {
        self.dispatch(UiAction::PushToast {
            kind,
            message: message.into(),
            action_label: None,
        });
    }
}

fn parse_reasoning_effort(id: &str) -> Option<ReasoningEffort> {
    match id.trim().to_ascii_lowercase().as_str() {
        "low" | "minimal" | "off" => Some(ReasoningEffort::Low),
        "medium" | "med" => Some(ReasoningEffort::Medium),
        "high" => Some(ReasoningEffort::High),
        "max" | "ultrathink" | "ultra" => Some(ReasoningEffort::Max),
        "xhigh" => Some(ReasoningEffort::XHigh),
        _ => None,
    }
}

fn timeline_entry_contains(entry: &TimelineEntryVm, q_lower: &str) -> bool {
    match entry {
        TimelineEntryVm::UserMessage(m) => m.text.to_ascii_lowercase().contains(q_lower),
        TimelineEntryVm::AssistantMessage(m) => m.markdown.to_ascii_lowercase().contains(q_lower),
        TimelineEntryVm::WorkLogGroup(g) => {
            g.reasoning_text
                .as_deref()
                .is_some_and(|r| r.to_ascii_lowercase().contains(q_lower))
                || g.items.iter().any(|it| {
                    it.summary.to_ascii_lowercase().contains(q_lower)
                        || it
                            .output
                            .as_deref()
                            .is_some_and(|o| o.to_ascii_lowercase().contains(q_lower))
                })
        }
        TimelineEntryVm::PendingApproval(a) => {
            a.title.to_ascii_lowercase().contains(q_lower)
                || a.command_or_path.to_ascii_lowercase().contains(q_lower)
                || a.detail.to_ascii_lowercase().contains(q_lower)
        }
        TimelineEntryVm::ProposedPlan(p) => {
            p.title.to_ascii_lowercase().contains(q_lower)
                || p.markdown.to_ascii_lowercase().contains(q_lower)
        }
        TimelineEntryVm::SubagentCard(s) => s.title.to_ascii_lowercase().contains(q_lower),
        TimelineEntryVm::LifecycleDivider(d) => d.label.to_ascii_lowercase().contains(q_lower),
        TimelineEntryVm::WorktreeSetup(w) => {
            w.script_name.to_ascii_lowercase().contains(q_lower)
                || w.output.to_ascii_lowercase().contains(q_lower)
        }
    }
}
