use std::collections::{BTreeMap, HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Mutex, mpsc};
use std::thread;
use std::time::Duration;

use chrono::{DateTime, Utc};
use serde_json::Value;

use crate::app::controller::{AppController, AppEvent, ToastLevel};
use crate::config::{
    AppearanceMode as CfgAppearance, ChatWidth as CfgChatWidth,
    DiffColorScheme as CfgDiffColorScheme, DiffLayout as CfgDiffLayout,
    EffortDisplay as CfgEffortDisplay, FollowUpBehavior as CfgFollowUp, KeybindingRule,
    NavigationEntry, PersistedAppState, SendShortcut as CfgSendShortcut, Settings,
    SidebarGroupingMode, SidebarViewMode, ThemeId, TimestampFormat as CfgTimestampFormat,
    ToolCallVisibility as CfgToolVisibility,
};
use crate::git::{
    DiffChangeType, DiffFile, DiffLineKind as GitDiffLineKind, DiffSource, FileGitStatus,
    GitError, GitService, IssueSummary, PullRequestSummary, StructuredDiffPreview, VcsStatus,
};
use crate::orchestration::command::{
    Command, CommandPayload, CreateThread, COMMAND_THREAD_CREATE,
};
use crate::orchestration::orchestrator::Orchestrator;
use crate::orchestration::pubsub::OrchestrationNotification;
use crate::orchestration::search::ThreadSearchQuery;
use crate::orchestration::types::{
    Attachment, ModelSelection, Projection, UserInputQuestion, INTERACTION_DEFAULT,
    INTERACTION_PLAN, MESSAGE_ASSISTANT, MESSAGE_USER, REQUEST_PENDING, REQUEST_USER_INPUT,
    RUNTIME_APPROVAL_REQUIRED, RUNTIME_AUTO, RUNTIME_AUTO_ACCEPT_EDITS, RUNTIME_FULL_ACCESS,
    RUN_FAILED, RUN_QUEUED,
};
use crate::projects::{
    CreateProjectInput, EditorKind, Project, ProjectIcon, ThreadEnvMode, monogram_from_title,
};
use crate::providers::{
    ProviderHealthState, ProviderSnapshot, ProviderUsageSnapshot, UsagePeriodFilter,
};
use crate::terminal::{
    DEFAULT_COLS, DEFAULT_ROWS, OpenTerminalInput, TermColor, TerminalEvent,
    TerminalScreenSnapshot, TerminalStatus,
};
use crate::ui::state::{
    AgentTaskStatus, AgentTaskVm, AppStateSnapshotVm, ApprovalOptionVm, ApprovalRequestVm,
    AssistantMessageVm, CommandPaletteItemVm, CommandPaletteMode, ComposerAttachmentKind,
    ComposerAttachmentVm, ComposerPopupItemVm, ComposerPopupKind, ContextChipVm, DiffFileStatus,
    DiffFileVm, DiffHunkVm, DiffLayoutMode, DiffLineKind, DiffLineVm, DiffScope, EffortDisplay,
    EnvironmentVm, FileNodeVm, FilePreviewKind, FilePreviewVm, FollowUpBehavior, ImageAttachmentVm,
    InteractionMode, IssueItemVm, KeybindingRowVm, ModelCapabilitiesVm, ModelVm,
    PendingUserInputVm, PermissionMode, PrBadgeVm, PrStateVm, ProjectScriptVm, ProjectVm,
    ProposedPlanVm, ProviderHealthStatus, ProviderVm, PullRequestItemVm, QueuedRunVm,
    ReasoningEffort, SendShortcut, SettingsVm, SidebarMode, SplitAxis, SubagentNodeVm,
    TerminalCellVm, TerminalColorVm, TerminalGridVm, TerminalPaneVm, TerminalTabVm,
    ThreadDetailsVm, ThreadStatus, ThreadVm, TimelineEntryVm, TimestampFormat, ToastKind, ToastVm,
    ToolCallVisibility, ToolKind, UiCommand, UiCommandSink, UiState, UsageDailyPointVm,
    UsageLimitVm, UsageMetric, UsageModelRowVm, UsagePeriod, UsageProviderShareVm, UsageVm,
    UserInputOptionVm, UserInputQuestionVm, UserMessageVm, WorkLogGroupVm, WorkLogItemVm,
    WorkStatus, WorkspaceEnvMode, WorkspaceSearchHitVm,
};
use crate::ui::theme::{
    AppearanceMode, ChatWidth, DiffColorScheme, ThemePreset, ThreadStatusInputs, TypographyConfig,
    resolve_thread_status_pill,
};
use crate::workspace::{
    EntryKind, FilePreviewKind as WsPreviewKind, FileReadResult, SearchContentsInput,
    WorkspaceEntry,
};

#[derive(Debug, Default, Clone)]
struct BridgeContext {
    active_thread_id: Option<String>,
    active_project_id: Option<String>,
    active_cwd: Option<PathBuf>,
    active_terminal_id: Option<String>,
    active_provider_id: Option<String>,
    active_model_id: Option<String>,
    latest_settings: Option<SettingsVm>,
    /// Maps UI terminal tab ID -> ordered list of PTY session/pane IDs inside that tab.
    tab_panes: HashMap<String, Vec<String>>,
    /// Maps PTY session/pane ID -> owning thread_id for reliable input/resize/clear/close across thread switches.
    pane_thread: HashMap<String, String>,
    /// Per-pane terminal scrollback offset (lines above bottom).
    terminal_scrollback: HashMap<String, usize>,
}

/// Bridges `UiState` (Rune UI thread) and `AppController` (background worker threads).
///
/// - Implements [`UiCommandSink`]: every emitted [`UiCommand`] is queued onto a dedicated
///   background thread so the Rune UI thread never blocks on git/disk/SQLite/PTY/CLI I/O.
/// - Subscribes to [`AppController::subscribe`] and forwards live backend updates back into
///   Rune via [`rune::AppHandle::update`].
pub struct AppUiBridge {
    controller: Arc<AppController>,
    cmd_tx: Mutex<Option<mpsc::Sender<UiCommand>>>,
    handle: Arc<Mutex<Option<rune::AppHandle<UiState>>>>,
    ctx: Arc<Mutex<BridgeContext>>,
    next_terminal_seq: AtomicU64,
    shutdown: Arc<AtomicBool>,
}

impl AppUiBridge {
    pub fn new(controller: Arc<AppController>) -> Arc<Self> {
        let (tx, rx) = mpsc::channel::<UiCommand>();
        let handle: Arc<Mutex<Option<rune::AppHandle<UiState>>>> = Arc::new(Mutex::new(None));
        let ctx = Arc::new(Mutex::new(BridgeContext::default()));
        let shutdown = Arc::new(AtomicBool::new(false));

        let bridge = Arc::new(Self {
            controller: Arc::clone(&controller),
            cmd_tx: Mutex::new(Some(tx)),
            handle: Arc::clone(&handle),
            ctx: Arc::clone(&ctx),
            next_terminal_seq: AtomicU64::new(1),
            shutdown: Arc::clone(&shutdown),
        });

        // Dedicated command-execution thread (off the Rune UI thread).
        {
            let bridge_for_cmd = Arc::clone(&bridge);
            let stop = Arc::clone(&shutdown);
            thread::spawn(move || {
                while !stop.load(Ordering::Relaxed) {
                    match rx.recv_timeout(Duration::from_millis(100)) {
                        Ok(cmd) => bridge_for_cmd.execute_command_sync(cmd),
                        Err(mpsc::RecvTimeoutError::Timeout) => {}
                        Err(mpsc::RecvTimeoutError::Disconnected) => break,
                    }
                }
            });
        }

        // Dedicated event-pump thread forwarding AppEvents into Rune's AppHandle<UiState>.
        {
            let sub = controller.subscribe();
            let bridge_for_evt = Arc::clone(&bridge);
            let stop = Arc::clone(&shutdown);
            thread::spawn(move || {
                while !stop.load(Ordering::Relaxed) {
                    match sub.recv_timeout(Duration::from_millis(100)) {
                        Ok(evt) => bridge_for_evt.handle_app_event(evt),
                        Err(std::sync::mpsc::RecvTimeoutError::Timeout) => {}
                        Err(std::sync::mpsc::RecvTimeoutError::Disconnected) => break,
                    }
                }
            });
        }

        bridge
    }

    pub fn controller(&self) -> &Arc<AppController> {
        &self.controller
    }

    /// Attaches a live Rune `AppHandle<UiState>` and pushes an immediate initial hydration pass.
    pub fn attach_handle(self: &Arc<Self>, app_handle: rune::AppHandle<UiState>) {
        {
            let mut guard = self.handle.lock().unwrap_or_else(|e| e.into_inner());
            *guard = Some(app_handle.clone());
        }
        let bridge = Arc::clone(self);
        app_handle.update(move |state, _tx| {
            state.set_command_sink(bridge.clone());
            bridge.hydrate_initial_state(state);
        });
    }

    /// Updates cached active thread/project/cwd context (called when UI selection changes).
    pub fn sync_context(&self, state: &UiState) {
        let mut guard = self.ctx.lock().unwrap_or_else(|e| e.into_inner());
        guard.active_thread_id = state.active_thread_id.clone();
        guard.active_project_id = state
            .active_project()
            .map(|p| p.id.clone())
            .or_else(|| {
                state
                    .sidebar_project_filter
                    .as_deref()
                    .filter(|id| *id != crate::ui::state::NO_PROJECT_FILTER_ID)
                    .map(str::to_string)
            })
            .or_else(|| state.projects.first().map(|p| p.id.clone()));
        guard.active_cwd = state
            .active_thread()
            .and_then(|t| t.worktree_path.as_ref().map(PathBuf::from))
            .or_else(|| state.active_project().map(|p| PathBuf::from(&p.path)))
            .or_else(|| state.projects.first().map(|p| PathBuf::from(&p.path)));
        guard.active_terminal_id = state.active_terminal_tab_id.clone();
        guard.active_provider_id = Some(state.composer.provider_id.clone());
        guard.active_model_id = Some(state.composer.model_id.clone());
        guard.latest_settings = Some(state.settings.clone());
    }

    /// Hydrates `UiState` from persisted backend stores (settings, keybindings, projects,
    /// orchestration threads & timelines, providers, git status/diffs/branches, file tree,
    /// terminals, host metrics, and full usage analytics).
    pub fn hydrate_initial_state(&self, state: &mut UiState) {
        let settings = self.controller.settings.get();
        let persisted = self.controller.app_state.get();
        let keybindings = self.controller.keybindings.resolved();
        state.settings = settings_to_vm(&settings, &keybindings);
        state.diff_layout = state.settings.diff_layout;
        state.thread_details.favorite_editor = state.settings.default_editor.clone();
        state.environments = settings
            .environments
            .iter()
            .map(|e| EnvironmentVm {
                id: e.id.clone(),
                label: e.name.clone(),
                is_local: e.is_local,
                online: e.is_local,
            })
            .collect();

        // Layout geometry, drafts, stashed prompts & navigation from PersistedAppState
        state.sidebar_pane.set_open(persisted.sidebar_open);
        state.sidebar_pane.set_width(persisted.sidebar_width);
        state.right_panel_open = persisted.right_panel_open;
        state.right_panel_width = persisted.right_panel_width;
        state.right_panel_maximized = persisted.right_panel_maximized;
        state.thread_details_open = persisted.thread_details_open;
        state.terminal_open = persisted.terminal_drawer_open;
        state.terminal_height = persisted.terminal_drawer_height;
        state.drafts_by_thread = persisted
            .composer_drafts
            .iter()
            .map(|(k, v)| (k.clone(), v.clone()))
            .collect();
        state.composer_stashed_prompts = persisted.stashed_prompts.values().cloned().collect();
        state.composer.stash_count = state.composer_stashed_prompts.len();
        restore_nav_history(&persisted, state);

        // Projects
        let projects = self.controller.projects.list();
        state.projects = projects
            .iter()
            .filter(|p| p.deleted_at.is_none())
            .map(|p| {
                let eff_scripts = self.controller.projects.effective_scripts(&p.id);
                project_to_vm(p, &eff_scripts, &[])
            })
            .collect();

        // Providers & Usage
        let provider_snaps = self.controller.providers.list();
        state.providers = provider_snaps
            .iter()
            .map(|s| provider_snapshot_to_vm(s, &settings))
            .collect();
        apply_default_ready_provider_model(
            &provider_snaps,
            &settings,
            &mut state.composer,
            &mut state.composer_effort_id,
        );
        let usage_snaps = self.controller.usage_summary_filtered(
            usage_period_to_filter(state.usage.period),
            state.usage.provider_filter.as_deref(),
            false,
        );
        state.usage = compute_usage_vm(
            &self.controller.orchestrator,
            &usage_snaps,
            state.usage.metric,
            state.usage.period,
            state.usage.env_filter.clone(),
            state.usage.provider_filter.clone(),
        );

        // Orchestration threads & projections
        let all_snapshots = self.controller.orchestrator.list().unwrap_or_default();
        if !all_snapshots.is_empty() {
            let mut threads = Vec::new();
            let mut timelines = HashMap::new();
            let mut queues = HashMap::new();
            let active_terminals = self.controller.terminals.list(None);

            for snap in &all_snapshots {
                let proj = &snap.projection;
                if proj.thread.deleted_at.is_some() {
                    continue;
                }
                let has_term = active_terminals.iter().any(|t| {
                    t.thread_id == proj.thread.id && t.status == TerminalStatus::Running
                });
                let thread_vm = projection_to_thread_vm(proj, has_term);
                timelines.insert(proj.thread.id.clone(), projection_to_timeline(proj));
                let q = projection_to_queued(proj);
                if !q.is_empty() {
                    queues.insert(proj.thread.id.clone(), q);
                }
                threads.push(thread_vm);
            }
            threads.sort_by(|a, b| b.pinned.cmp(&a.pinned).then_with(|| a.id.cmp(&b.id)));
            state.threads = threads;
            state.timeline_by_thread = timelines;
            state.queued_by_thread = queues;

            if state.active_thread_id.is_none() {
                state.active_thread_id = persisted
                    .active_thread_id
                    .clone()
                    .filter(|id| state.threads.iter().any(|t| &t.id == id))
                    .or_else(|| state.threads.first().map(|t| t.id.clone()));
            }
            if let Some(ref tid) = state.active_thread_id {
                if let Some(draft) = state.drafts_by_thread.get(tid).cloned() {
                    state.composer.prompt.replace_text(&draft);
                }
                if let Some(snap) = all_snapshots.iter().find(|s| &s.projection.thread.id == tid) {
                    state.composer.pending_user_input =
                        projection_to_pending_input(&snap.projection);
                    hydrate_thread_details_from_projection(
                        &snap.projection,
                        &all_snapshots,
                        &state.projects,
                        &mut state.thread_details,
                    );
                }
            }
        }

        // Workspace files, Git status, branches & diffs for active workspace
        let active_cwd = state
            .active_thread()
            .and_then(|t| t.worktree_path.as_ref().map(PathBuf::from))
            .or_else(|| state.active_project().map(|p| PathBuf::from(&p.path)))
            .or_else(|| {
                persisted
                    .active_project_id
                    .as_deref()
                    .and_then(|pid| state.projects.iter().find(|p| p.id == pid))
                    .map(|p| PathBuf::from(&p.path))
            })
            .or_else(|| state.projects.first().map(|p| PathBuf::from(&p.path)));

        if let Some(ref cwd) = active_cwd {
            state.thread_details.workspace_path = cwd.to_string_lossy().into_owned();
            if let Ok(entries) = self.controller.workspace_entries(cwd, None) {
                state.file_tree = entries_to_file_nodes(&entries, 0);
            }
            let status_opt = GitService::status(cwd, false).ok();
            if let Some(ref status) = status_opt {
                apply_vcs_status_to_state(state, status);
            }
            if let Ok(branches) = GitService::list_branches(cwd, None) {
                let names = branch_names_from_refs(&branches);
                if !names.is_empty() {
                    state.composer.available_branches = names;
                }
            }
            if let Ok(preview) = GitService::get_diff_preview(cwd, &DiffSource::WorkingTree, false)
            {
                state.diff_files = diff_preview_to_vms(&preview, status_opt.as_ref());
            }
            // Hydrate active project scripts into thread_details if not already set.
            if state.thread_details.scripts.is_empty() {
                if let Some(proj) = state.active_project().or_else(|| state.projects.first()) {
                    state.thread_details.scripts = proj.scripts.clone();
                }
            }
        }

        // Skills discovery (workspace + user home)
        state.workspace_skills = AppController::discover_workspace_skills(active_cwd.as_deref());

        // Terminals
        self.hydrate_terminals_into_state(state);

        // Host metrics
        let host = self.controller.metrics.sample(active_cwd.as_deref());
        apply_host_metrics_to_details(&mut state.thread_details, &host);

        self.sync_context(state);
    }

    fn hydrate_terminals_into_state(&self, state: &mut UiState) {
        let filter_tid = state.active_thread_id.as_deref();
        let summaries = self.controller.terminals.list(filter_tid);
        if summaries.is_empty() {
            return;
        }
        let tabs = self.build_terminal_tabs_from_summaries(&summaries);
        if state.active_terminal_tab_id.is_none()
            || !tabs
                .iter()
                .any(|t| Some(t.id.as_str()) == state.active_terminal_tab_id.as_deref())
        {
            state.active_terminal_tab_id = tabs.first().map(|t| t.id.clone());
        }
        state.terminal_tabs = tabs;
    }

    fn build_terminal_tabs_from_summaries(
        &self,
        summaries: &[crate::terminal::TerminalSummary],
    ) -> Vec<TerminalTabVm> {
        let by_id: HashMap<&str, &crate::terminal::TerminalSummary> = summaries
            .iter()
            .map(|s| (s.terminal_id.as_str(), s))
            .collect();
        let tab_panes_snapshot = self
            .ctx
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .tab_panes
            .clone();

        let mut assigned: HashSet<String> = HashSet::new();
        let mut tabs = Vec::new();

        // First reconstruct any tracked multi-pane tabs whose panes belong to `summaries`.
        for (tab_id, pane_ids) in &tab_panes_snapshot {
            let mut panes = Vec::new();
            for pid in pane_ids {
                if let Some(s) = by_id.get(pid.as_str()) {
                    assigned.insert((*pid).clone());
                    panes.push(self.summary_to_pane_vm(s));
                }
            }
            if !panes.is_empty() {
                let running = panes.iter().any(|p| p.running);
                let title = panes
                    .first()
                    .map(|p| p.title.clone())
                    .unwrap_or_else(|| tab_id.clone());
                tabs.push(TerminalTabVm {
                    id: tab_id.clone(),
                    title,
                    running,
                    split_vertical: false,
                    panes,
                });
            }
        }

        // Remaining untracked terminals become single-pane tabs.
        for s in summaries {
            if assigned.contains(&s.terminal_id) {
                continue;
            }
            let pane = self.summary_to_pane_vm(s);
            let running = pane.running;
            tabs.push(TerminalTabVm {
                id: s.terminal_id.clone(),
                title: s.label.clone(),
                running,
                split_vertical: false,
                panes: vec![pane],
            });
        }
        tabs
    }

    fn summary_to_pane_vm(&self, s: &crate::terminal::TerminalSummary) -> TerminalPaneVm {
        let grid = self
            .controller
            .terminals
            .screen(&s.thread_id, &s.terminal_id, 0)
            .map(|snap| screen_to_grid_vm(&snap))
            .unwrap_or_else(|_| empty_terminal_grid(s.rows, s.cols));
        let running = s.status == TerminalStatus::Running;
        TerminalPaneVm {
            id: s.terminal_id.clone(),
            title: s.label.clone(),
            cwd: s.cwd.clone(),
            running,
            grid,
        }
    }

    fn alloc_terminal_id(&self) -> String {
        let n = self.next_terminal_seq.fetch_add(1, Ordering::Relaxed);
        format!("term-{n}")
    }

    fn resolve_pane_thread(&self, pane_id: &str) -> String {
        if let Some(tid) = self
            .ctx
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .pane_thread
            .get(pane_id)
            .cloned()
        {
            return tid;
        }
        if let Some(found) = self
            .controller
            .terminals
            .list(None)
            .into_iter()
            .find(|s| s.terminal_id == pane_id)
        {
            return found.thread_id;
        }
        self.current_thread_id()
            .unwrap_or_else(|| "default".to_string())
    }

    fn push_ui_update(&self, f: impl FnOnce(&mut UiState) + Send + 'static) {
        let handle = self.handle.lock().unwrap_or_else(|e| e.into_inner()).clone();
        if let Some(handle) = handle {
            handle.update(move |state, _tx| f(state));
        }
    }

    fn handle_app_event(&self, event: AppEvent) {
        match event {
            AppEvent::Orchestration(notif) => match notif {
                OrchestrationNotification::EventsCommitted { thread_id, .. }
                | OrchestrationNotification::ProjectionUpdated { thread_id, .. } => {
                    if let Ok(snap) = self.controller.orchestrator.snapshot(&thread_id) {
                        let proj = snap.projection;
                        let all_snaps = self.controller.orchestrator.list().unwrap_or_default();
                        let has_term = self
                            .controller
                            .terminals
                            .list(Some(&thread_id))
                            .iter()
                            .any(|t| t.status == TerminalStatus::Running);
                        let thread_vm = projection_to_thread_vm(&proj, has_term);
                        let timeline = projection_to_timeline(&proj);
                        let queued = projection_to_queued(&proj);
                        let pending_input = projection_to_pending_input(&proj);
                        let usage_snaps = self.controller.usage_summary();
                        let usage = compute_usage_vm(
                            &self.controller.orchestrator,
                            &usage_snaps,
                            UsageMetric::Cost,
                            UsagePeriod::Week,
                            None,
                            None,
                        );
                        let is_deleted = proj.thread.deleted_at.is_some();

                        self.push_ui_update(move |state| {
                            if is_deleted {
                                state.threads.retain(|t| t.id != thread_id);
                                state.timeline_by_thread.remove(&thread_id);
                                state.queued_by_thread.remove(&thread_id);
                            } else {
                                if let Some(slot) =
                                    state.threads.iter_mut().find(|t| t.id == thread_id)
                                {
                                    let existing_snippet = slot.search_snippet.clone();
                                    *slot = thread_vm;
                                    slot.search_snippet = existing_snippet;
                                } else {
                                    state.threads.insert(0, thread_vm);
                                }
                                state.timeline_by_thread.insert(thread_id.clone(), timeline);
                                if queued.is_empty() {
                                    state.queued_by_thread.remove(&thread_id);
                                } else {
                                    state.queued_by_thread.insert(thread_id.clone(), queued);
                                }
                                if state.active_thread_id.as_deref() == Some(thread_id.as_str()) {
                                    state.composer.pending_user_input = pending_input;
                                    hydrate_thread_details_from_projection(
                                        &proj,
                                        &all_snaps,
                                        &state.projects,
                                        &mut state.thread_details,
                                    );
                                }
                            }
                            let prev_metric = state.usage.metric;
                            let prev_period = state.usage.period;
                            state.usage = usage;
                            state.usage.metric = prev_metric;
                            state.usage.period = prev_period;
                        });
                    }
                }
                OrchestrationNotification::CommandOutput { .. } => {}
            },
            AppEvent::ProvidersUpdated(snaps) => {
                let settings = self.controller.settings.get();
                let vms: Vec<ProviderVm> = snaps
                    .iter()
                    .map(|s| provider_snapshot_to_vm(s, &settings))
                    .collect();
                let ready_default = pick_default_ready_provider_model(&snaps, &settings);
                if let Some((ref pid, ref mid, _, _)) = ready_default {
                    let mut guard = self.ctx.lock().unwrap_or_else(|e| e.into_inner());
                    if guard.active_provider_id.is_none() {
                        guard.active_provider_id = Some(pid.clone());
                        guard.active_model_id = Some(mid.clone());
                    }
                }
                let usage_snaps = self.controller.usage_summary();
                let orch = Arc::clone(&self.controller.orchestrator);
                self.push_ui_update(move |state| {
                    state.providers = vms;
                    apply_default_ready_provider_model(
                        &snaps,
                        &settings,
                        &mut state.composer,
                        &mut state.composer_effort_id,
                    );
                    state.usage = compute_usage_vm(
                        &orch,
                        &usage_snaps,
                        state.usage.metric,
                        state.usage.period,
                        state.usage.env_filter.clone(),
                        state.usage.provider_filter.clone(),
                    );
                });
            }
            AppEvent::ProjectsUpdated(projects) => {
                let tid = self
                    .current_thread_id()
                    .unwrap_or_else(|| "global".to_string());
                let active_scripts: Vec<String> = self
                    .controller
                    .scripts
                    .active_runs(&tid)
                    .into_iter()
                    .chain(self.controller.scripts.active_runs("global"))
                    .map(|h| h.script_id)
                    .collect();
                let vms: Vec<ProjectVm> = projects
                    .iter()
                    .filter(|p| p.deleted_at.is_none())
                    .map(|p| {
                        let scripts = self.controller.projects.effective_scripts(&p.id);
                        project_to_vm(p, &scripts, &active_scripts)
                    })
                    .collect();
                self.push_ui_update(move |state| {
                    state.projects = vms;
                    if let Some(proj) = state.active_project().or_else(|| state.projects.first()) {
                        state.thread_details.scripts = proj.scripts.clone();
                    }
                });
            }
            AppEvent::VcsStatusUpdated { cwd, status } => {
                let diff_vms = self
                    .controller
                    .git_diff_preview(&cwd, DiffSource::WorkingTree, false)
                    .ok()
                    .map(|p| diff_preview_to_vms(&p, Some(&status)));
                let branch_names = GitService::list_branches(&cwd, None)
                    .ok()
                    .map(|b| branch_names_from_refs(&b))
                    .filter(|v| !v.is_empty());
                self.push_ui_update(move |state| {
                    apply_vcs_status_to_state(state, &status);
                    if let Some(branches) = branch_names {
                        state.composer.available_branches = branches;
                    }
                    if let Some(files) = diff_vms {
                        state.diff_files = files;
                    }
                });
            }
            AppEvent::Terminal(evt) => match evt {
                TerminalEvent::Output {
                    thread_id,
                    terminal_id,
                    ..
                } => {
                    if let Ok(snap) = self.controller.terminal_screen(&thread_id, &terminal_id, 0) {
                        let grid = screen_to_grid_vm(&snap);
                        self.push_ui_update(move |state| {
                            for tab in &mut state.terminal_tabs {
                                for pane in &mut tab.panes {
                                    if pane.id == terminal_id {
                                        pane.grid = grid.clone();
                                    }
                                }
                            }
                        });
                    }
                }
                TerminalEvent::MetadataChanged(summary) => {
                    let running = summary.status == TerminalStatus::Running;
                    let tid = summary.terminal_id.clone();
                    let label = summary.label.clone();
                    let thread_id = summary.thread_id.clone();
                    self.push_ui_update(move |state| {
                        for tab in &mut state.terminal_tabs {
                            for pane in &mut tab.panes {
                                if pane.id == tid {
                                    pane.running = running;
                                    pane.title = label.clone();
                                }
                            }
                            if tab.id == tid {
                                tab.title = label.clone();
                            }
                            tab.running = tab.panes.iter().any(|p| p.running);
                        }
                        if let Some(t) = state.threads.iter_mut().find(|t| t.id == thread_id) {
                            t.has_running_terminal = running;
                        }
                    });
                }
                TerminalEvent::Closed { terminal_id, .. } => {
                    {
                        let mut guard = self.ctx.lock().unwrap_or_else(|e| e.into_inner());
                        guard.pane_thread.remove(&terminal_id);
                        for panes in guard.tab_panes.values_mut() {
                            panes.retain(|p| p != &terminal_id);
                        }
                        guard.tab_panes.retain(|_, panes| !panes.is_empty());
                    }
                    self.push_ui_update(move |state| {
                        for tab in &mut state.terminal_tabs {
                            tab.panes.retain(|p| p.id != terminal_id);
                            tab.running = tab.panes.iter().any(|p| p.running);
                        }
                        state
                            .terminal_tabs
                            .retain(|t| t.id != terminal_id && !t.panes.is_empty());
                        if state
                            .active_terminal_tab_id
                            .as_deref()
                            .is_some_and(|aid| !state.terminal_tabs.iter().any(|t| t.id == aid))
                        {
                            state.active_terminal_tab_id =
                                state.terminal_tabs.last().map(|t| t.id.clone());
                        }
                    });
                }
            },
            AppEvent::WorkspaceChanged(evt) => {
                if let Ok(entries) = self.controller.workspace_entries(&evt.cwd, None) {
                    let nodes = entries_to_file_nodes(&entries, 0);
                    self.push_ui_update(move |state| {
                        state.file_tree = nodes;
                    });
                }
            }
            AppEvent::SettingsUpdated(settings) => {
                let kb = self.controller.keybindings.resolved();
                let vm = settings_to_vm(&settings, &kb);
                let envs: Vec<EnvironmentVm> = settings
                    .environments
                    .iter()
                    .map(|e| EnvironmentVm {
                        id: e.id.clone(),
                        label: e.name.clone(),
                        is_local: e.is_local,
                        online: e.is_local,
                    })
                    .collect();
                self.push_ui_update(move |state| {
                    let prev_cat = state.settings.active_category;
                    state.settings = vm;
                    state.settings.active_category = prev_cat;
                    state.environments = envs;
                    state.diff_layout = state.settings.diff_layout;
                    state.diff_hide_tests = state.settings.diff_hide_test_files;
                    state.diff_wrap = state.settings.diff_wrap_lines;
                    state.thread_details.favorite_editor = state.settings.default_editor.clone();
                });
            }
            AppEvent::HostResources(metrics) => {
                self.push_ui_update(move |state| {
                    apply_host_metrics_to_details(&mut state.thread_details, &metrics);
                });
            }
            AppEvent::ScriptStatusChanged {
                script_id,
                running,
                exit_code,
                ..
            } => {
                self.push_ui_update(move |state| {
                    for proj in &mut state.projects {
                        for s in &mut proj.scripts {
                            if s.id == script_id {
                                s.running = running;
                            }
                        }
                    }
                    for s in &mut state.thread_details.scripts {
                        if s.id == script_id {
                            s.running = running;
                        }
                    }
                    if !running {
                        if let Some(code) = exit_code {
                            let (kind, msg) = if code == 0 {
                                (ToastKind::Success, format!("Script '{script_id}' exited (0)"))
                            } else {
                                (
                                    ToastKind::Warning,
                                    format!("Script '{script_id}' exited ({code})"),
                                )
                            };
                            state.toasts.push(ToastVm {
                                id: format!("toast-script-{}", state.toasts.len() + 1),
                                kind,
                                message: msg,
                                action_label: None,
                            });
                        }
                    }
                });
            }
            AppEvent::Toast {
                level,
                title,
                detail,
            } => {
                let kind = match level {
                    ToastLevel::Info => ToastKind::Info,
                    ToastLevel::Success => ToastKind::Success,
                    ToastLevel::Warning => ToastKind::Warning,
                    ToastLevel::Error => ToastKind::Error,
                };
                let msg = match detail {
                    Some(d) if !d.is_empty() => format!("{title}: {d}"),
                    _ => title,
                };
                self.push_ui_update(move |state| {
                    state.toasts.push(ToastVm {
                        id: format!("toast-{}", state.toasts.len() + 1),
                        kind,
                        message: msg,
                        action_label: None,
                    });
                });
            }
        }
    }

    fn current_cwd(&self) -> Option<PathBuf> {
        let ctx = self.ctx.lock().unwrap_or_else(|e| e.into_inner());
        if let Some(ref cwd) = ctx.active_cwd {
            return Some(cwd.clone());
        }
        if let Some(ref pid) = ctx.active_project_id {
            if let Some(p) = self.controller.projects.get(pid) {
                return Some(PathBuf::from(p.workspace_root));
            }
        }
        self.controller
            .projects
            .list()
            .into_iter()
            .find(|p| p.deleted_at.is_none())
            .map(|p| PathBuf::from(p.workspace_root))
    }

    fn current_thread_id(&self) -> Option<String> {
        let ctx = self.ctx.lock().unwrap_or_else(|e| e.into_inner());
        ctx.active_thread_id.clone()
    }

    fn convert_composer_attachments(&self, items: Vec<ComposerAttachmentVm>) -> Vec<Attachment> {
        let cwd = self.current_cwd();
        let mut out = Vec::with_capacity(items.len());
        for item in items {
            match item.kind {
                ComposerAttachmentKind::Image | ComposerAttachmentKind::File => {
                    let raw_path = PathBuf::from(&item.path_or_detail);
                    let resolved = if raw_path.is_absolute() {
                        raw_path
                    } else if let Some(ref base) = cwd {
                        base.join(&raw_path)
                    } else {
                        raw_path
                    };
                    if let Ok(imported) = self.controller.attachments.import_file(&resolved) {
                        out.push(imported);
                    } else {
                        let att_type = if item.kind == ComposerAttachmentKind::Image {
                            "image"
                        } else {
                            "file"
                        };
                        let mime = if item.kind == ComposerAttachmentKind::Image {
                            "image/png"
                        } else {
                            "text/plain"
                        };
                        out.push(Attachment {
                            attachment_type: att_type.to_string(),
                            id: item.id,
                            name: item.label,
                            mime_type: mime.to_string(),
                            size_bytes: 0,
                            path: item.path_or_detail,
                        });
                    }
                }
                ComposerAttachmentKind::Folder => {
                    out.push(Attachment {
                        attachment_type: "folder".to_string(),
                        id: item.id,
                        name: item.label,
                        mime_type: "inode/directory".to_string(),
                        size_bytes: 0,
                        path: item.path_or_detail,
                    });
                }
                ComposerAttachmentKind::TerminalSelection => {
                    let safe_name = format!("{}.txt", item.label);
                    if let Ok(saved) = self.controller.attachments.save_bytes(
                        &safe_name,
                        "text/plain",
                        item.path_or_detail.as_bytes(),
                    ) {
                        out.push(Attachment {
                            attachment_type: "terminal".to_string(),
                            ..saved
                        });
                    } else {
                        out.push(Attachment {
                            attachment_type: "terminal".to_string(),
                            id: item.id,
                            name: item.label,
                            mime_type: "text/plain".to_string(),
                            size_bytes: item.path_or_detail.len() as i64,
                            path: item.path_or_detail,
                        });
                    }
                }
            }
        }
        out
    }

    fn spawn_terminal_tab_for_thread(&self, thread_id: &str) -> Result<TerminalTabVm, String> {
        let term_id = self.alloc_terminal_id();
        let cwd = self
            .current_cwd()
            .unwrap_or_else(|| std::env::current_dir().unwrap_or_else(|_| PathBuf::from(".")));
        let summary = self
            .controller
            .terminal_open(OpenTerminalInput {
                thread_id: thread_id.to_string(),
                terminal_id: term_id.clone(),
                cwd,
                cols: DEFAULT_COLS,
                rows: DEFAULT_ROWS,
                shell: None,
                env: Vec::new(),
                initial_command: None,
            })
            .map_err(|e| e.to_string())?;
        {
            let mut guard = self.ctx.lock().unwrap_or_else(|e| e.into_inner());
            guard.active_terminal_id = Some(term_id.clone());
            guard
                .pane_thread
                .insert(summary.terminal_id.clone(), summary.thread_id.clone());
            guard
                .tab_panes
                .insert(term_id.clone(), vec![summary.terminal_id.clone()]);
        }
        let pane = self.summary_to_pane_vm(&summary);
        Ok(TerminalTabVm {
            id: summary.terminal_id.clone(),
            title: summary.label.clone(),
            running: pane.running,
            split_vertical: false,
            panes: vec![pane],
        })
    }

    fn split_terminal_pane(
        &self,
        tab_id: String,
        axis: SplitAxis,
    ) -> Result<(), String> {
        let tid = self
            .current_thread_id()
            .unwrap_or_else(|| "default".to_string());
        let pane_id = self.alloc_terminal_id();
        let cwd = self
            .current_cwd()
            .unwrap_or_else(|| std::env::current_dir().unwrap_or_else(|_| PathBuf::from(".")));
        let summary = self
            .controller
            .terminal_open(OpenTerminalInput {
                thread_id: tid.clone(),
                terminal_id: pane_id.clone(),
                cwd,
                cols: DEFAULT_COLS,
                rows: DEFAULT_ROWS,
                shell: None,
                env: Vec::new(),
                initial_command: None,
            })
            .map_err(|e| e.to_string())?;

        {
            let mut guard = self.ctx.lock().unwrap_or_else(|e| e.into_inner());
            guard
                .pane_thread
                .insert(summary.terminal_id.clone(), summary.thread_id.clone());
            let entry = guard
                .tab_panes
                .entry(tab_id.clone())
                .or_insert_with(|| vec![tab_id.clone()]);
            if !entry.contains(&summary.terminal_id) {
                entry.push(summary.terminal_id.clone());
            }
        }

        let pane = self.summary_to_pane_vm(&summary);
        let split_vertical = matches!(axis, SplitAxis::Vertical);
        self.push_ui_update(move |state| {
            if let Some(tab) = state.terminal_tabs.iter_mut().find(|t| t.id == tab_id) {
                tab.split_vertical = split_vertical;
                tab.running = true;
                if !tab.panes.iter().any(|p| p.id == pane.id) {
                    tab.panes.push(pane);
                }
                state.active_terminal_tab_id = Some(tab.id.clone());
            } else {
                let new_tab = TerminalTabVm {
                    id: pane.id.clone(),
                    title: pane.title.clone(),
                    running: pane.running,
                    split_vertical,
                    panes: vec![pane],
                };
                state.active_terminal_tab_id = Some(new_tab.id.clone());
                state.terminal_tabs.push(new_tab);
            }
        });
        Ok(())
    }

    /// Executes a single [`UiCommand`] synchronously on the caller's thread (used by the
    /// background command worker and directly by deterministic integration tests).
    pub fn execute_command_sync(&self, command: UiCommand) {
        let result: Result<(), String> = match command {
            UiCommand::SendMessage {
                thread_id,
                text,
                steer,
                provider_id,
                model_id,
                effort,
                permission_mode,
                interaction_mode,
                attachments,
                fast_mode,
                compact_before_send,
            } => {
                {
                    let mut guard = self.ctx.lock().unwrap_or_else(|e| e.into_inner());
                    guard.active_provider_id = Some(provider_id.clone());
                    guard.active_model_id = Some(model_id.clone());
                }
                let _ = self.controller.settings.update(|s| {
                    s.extra.insert(
                        "lastUsedModel".to_string(),
                        serde_json::json!({
                            "providerId": provider_id,
                            "modelId": model_id,
                        }),
                    );
                });
                let mut options = BTreeMap::new();
                options.insert(
                    "reasoningEffort".to_string(),
                    Value::String(effort_to_str(effort).to_string()),
                );
                if fast_mode {
                    options.insert("fastMode".to_string(), Value::Bool(true));
                }
                if compact_before_send {
                    options.insert("compactBeforeSend".to_string(), Value::Bool(true));
                }
                let selection = ModelSelection {
                    instance_id: provider_id,
                    model: model_id,
                    options,
                };
                let converted_attachments = self.convert_composer_attachments(attachments);

                // Ensure thread exists in orchestrator (if UI created an optimistic draft id).
                if self.controller.orchestrator.snapshot(&thread_id).is_err() {
                    let project_id = self
                        .ctx
                        .lock()
                        .unwrap_or_else(|e| e.into_inner())
                        .active_project_id
                        .clone()
                        .unwrap_or_else(|| "scratch".to_string());
                    let cwd = self
                        .current_cwd()
                        .map(|p| p.to_string_lossy().into_owned());
                    let _ = self.controller.orchestrator.dispatch(Command {
                        command_type: COMMAND_THREAD_CREATE.to_string(),
                        command_id: format!("cmd:ensure:{thread_id}"),
                        thread_id: thread_id.clone(),
                        payload: CommandPayload::CreateThread(CreateThread {
                            project_id,
                            title: first_line_title(&text),
                            model_selection: selection.clone(),
                            runtime_mode: permission_to_str(permission_mode).to_string(),
                            interaction_mode: interaction_to_str(interaction_mode).to_string(),
                            worktree_path: cwd,
                            ..Default::default()
                        }),
                    });
                } else {
                    let _ = self.controller.set_thread_modes(
                        &thread_id,
                        Some(permission_to_str(permission_mode)),
                        Some(interaction_to_str(interaction_mode)),
                        Some(selection.clone()),
                    );
                    if compact_before_send {
                        let _ = self
                            .controller
                            .clear_session(&thread_id, "compact_before_send");
                    }
                }
                self.controller.send_message(
                    &thread_id,
                    &text,
                    converted_attachments,
                    Some(selection),
                    steer,
                )
            }
            UiCommand::InterruptRun { thread_id } => {
                self.controller.interrupt_active_run(&thread_id)
            }
            UiCommand::CancelQueuedRun { thread_id, run_id } => {
                self.controller.cancel_queued_run(&thread_id, &run_id)
            }
            UiCommand::EditQueuedRun {
                thread_id,
                run_id,
                text,
            } => self.controller.edit_queued_run(&thread_id, &run_id, &text),
            UiCommand::RespondApproval {
                thread_id,
                request_id,
                decision_id,
            } => self.controller.respond_runtime_request(
                &thread_id,
                &request_id,
                Some(decision_id),
                None,
                BTreeMap::new(),
            ),
            UiCommand::SubmitUserInput {
                thread_id,
                request_id,
                answers,
            } => {
                let mut map = BTreeMap::new();
                for (qid, selected, custom) in answers {
                    map.insert(
                        qid,
                        serde_json::json!({
                            "selected": selected,
                            "custom": custom,
                        }),
                    );
                }
                self.controller.respond_runtime_request(
                    &thread_id,
                    &request_id,
                    Some("accept".to_string()),
                    None,
                    map,
                )
            }
            UiCommand::ImplementPlan { thread_id, plan_id } => {
                let _ = self.controller.set_thread_modes(
                    &thread_id,
                    None,
                    Some(INTERACTION_DEFAULT),
                    None,
                );
                self.controller.send_message(
                    &thread_id,
                    &format!("Proceed with implementing plan {plan_id}."),
                    Vec::new(),
                    None,
                    false,
                )
            }
            UiCommand::SavePlanToFile { path, markdown } => {
                if let Some(cwd) = self.current_cwd() {
                    self.controller
                        .workspace_write_file(&cwd, &path, &markdown)
                        .map(|_| {
                            if let Ok(entries) = self.controller.workspace_entries(&cwd, None) {
                                let nodes = entries_to_file_nodes(&entries, 0);
                                self.push_ui_update(move |state| {
                                    state.file_tree = nodes;
                                });
                            }
                            self.controller.push_toast(
                                ToastLevel::Success,
                                format!("Saved plan to {path}"),
                                None,
                            );
                        })
                        .map_err(|e| e.to_string())
                } else {
                    Err("no active workspace to save plan".to_string())
                }
            }
            UiCommand::RevertCheckpoint {
                thread_id,
                checkpoint_id,
            } => self
                .controller
                .rollback_checkpoint(&thread_id, &checkpoint_id, true),
            UiCommand::ForkThread {
                thread_id,
                message_id,
            } => {
                let run_id = self
                    .controller
                    .orchestrator
                    .snapshot(&thread_id)
                    .ok()
                    .and_then(|s| {
                        s.projection
                            .messages
                            .into_iter()
                            .find(|m| m.id == message_id)
                            .and_then(|m| m.run_id)
                    });
                self.controller
                    .fork_thread(&thread_id, run_id.as_deref(), None, false)
                    .map(|new_tid| {
                        let mut guard = self.ctx.lock().unwrap_or_else(|e| e.into_inner());
                        guard.active_thread_id = Some(new_tid.clone());
                        drop(guard);
                        self.push_ui_update(move |state| {
                            state.active_thread_id = Some(new_tid);
                        });
                    })
            }
            UiCommand::CreateThread {
                project_id,
                env_mode,
                optimistic_id,
            } => {
                let (pid, active_prov, active_model) = {
                    let guard = self.ctx.lock().unwrap_or_else(|e| e.into_inner());
                    (
                        project_id.unwrap_or_else(|| {
                            guard
                                .active_project_id
                                .clone()
                                .unwrap_or_else(|| "scratch".to_string())
                        }),
                        guard.active_provider_id.clone(),
                        guard.active_model_id.clone(),
                    )
                };
                let mode = match env_mode {
                    WorkspaceEnvMode::Local => ThreadEnvMode::Local,
                    WorkspaceEnvMode::NewWorktree | WorkspaceEnvMode::PreviousWorktree => {
                        ThreadEnvMode::Worktree
                    }
                };
                let provider_snaps = self.controller.providers.list();
                let current_settings = self.controller.settings.get();
                let (instance_id, model_id) = match (active_prov, active_model) {
                    (Some(p), Some(m)) if !p.is_empty() && !m.is_empty() => (p, m),
                    _ => pick_default_ready_provider_model(&provider_snaps, &current_settings)
                        .map(|(p, m, _, _)| (p, m))
                        .unwrap_or_else(|| ("codex".to_string(), "default".to_string())),
                };
                let model = ModelSelection {
                    instance_id,
                    model: model_id,
                    ..Default::default()
                };
                self.controller
                    .create_thread(&pid, "New thread", model, mode, None, None)
                    .map(|new_tid| {
                        let new_vm = self
                            .controller
                            .orchestrator
                            .snapshot(&new_tid)
                            .ok()
                            .map(|s| projection_to_thread_vm(&s.projection, false));
                        {
                            let mut guard = self.ctx.lock().unwrap_or_else(|e| e.into_inner());
                            guard.active_thread_id = Some(new_tid.clone());
                        }
                        self.push_ui_update(move |state| {
                            reconcile_optimistic_thread(
                                state,
                                optimistic_id.as_deref(),
                                &new_tid,
                                new_vm,
                            );
                        });
                    })
            }
            UiCommand::MarkThreadUnread { thread_id } => {
                self.controller.mark_thread_unread(&thread_id)
            }
            UiCommand::SelectThread { thread_id } => {
                let snap = self.controller.orchestrator.snapshot(&thread_id).ok();
                let all_snaps = self.controller.orchestrator.list().unwrap_or_default();
                let resolved_cwd = snap
                    .as_ref()
                    .and_then(|s| s.projection.thread.worktree_path.as_ref().map(PathBuf::from))
                    .or_else(|| {
                        snap.as_ref().and_then(|s| {
                            self.controller
                                .projects
                                .get(&s.projection.thread.project_id)
                                .map(|p| PathBuf::from(p.workspace_root))
                        })
                    });
                {
                    let mut guard = self.ctx.lock().unwrap_or_else(|e| e.into_inner());
                    guard.active_thread_id = Some(thread_id.clone());
                    if let Some(ref s) = snap {
                        if !s.projection.thread.project_id.is_empty() {
                            guard.active_project_id = Some(s.projection.thread.project_id.clone());
                        }
                    }
                    if let Some(ref cwd) = resolved_cwd {
                        guard.active_cwd = Some(cwd.clone());
                    }
                }
                if snap.is_some() {
                    let _ = self.controller.mark_thread_visited(&thread_id);
                }
                let pending_input = snap
                    .as_ref()
                    .and_then(|s| projection_to_pending_input(&s.projection));
                let vcs_status = resolved_cwd
                    .as_deref()
                    .and_then(|cwd| GitService::status(cwd, false).ok());
                let branch_names = resolved_cwd
                    .as_deref()
                    .and_then(|cwd| GitService::list_branches(cwd, None).ok())
                    .map(|b| branch_names_from_refs(&b))
                    .filter(|v| !v.is_empty());
                let diff_vms = resolved_cwd
                    .as_deref()
                    .and_then(|cwd| {
                        GitService::get_diff_preview(cwd, &DiffSource::WorkingTree, false).ok()
                    })
                    .map(|p| diff_preview_to_vms(&p, vcs_status.as_ref()));
                let file_nodes = resolved_cwd
                    .as_deref()
                    .and_then(|cwd| self.controller.workspace_entries(cwd, None).ok())
                    .map(|entries| entries_to_file_nodes(&entries, 0));
                let term_summaries = self.controller.terminals.list(Some(&thread_id));
                let term_tabs = self.build_terminal_tabs_from_summaries(&term_summaries);
                let host = self.controller.metrics.sample(resolved_cwd.as_deref());

                self.push_ui_update(move |state| {
                    state.composer.pending_user_input = pending_input;
                    if let Some(ref cwd) = resolved_cwd {
                        state.thread_details.workspace_path = cwd.to_string_lossy().into_owned();
                    }
                    if let Some(ref s) = snap {
                        hydrate_thread_details_from_projection(
                            &s.projection,
                            &all_snaps,
                            &state.projects,
                            &mut state.thread_details,
                        );
                    }
                    if let Some(nodes) = file_nodes {
                        state.file_tree = nodes;
                    }
                    if let Some(ref status) = vcs_status {
                        apply_vcs_status_to_state(state, status);
                    }
                    if let Some(branches) = branch_names {
                        state.composer.available_branches = branches;
                    }
                    if let Some(files) = diff_vms {
                        state.diff_files = files;
                    }
                    if !term_tabs.is_empty() {
                        state.active_terminal_tab_id = term_tabs.first().map(|t| t.id.clone());
                        state.terminal_tabs = term_tabs;
                    }
                    apply_host_metrics_to_details(&mut state.thread_details, &host);
                });
                Ok(())
            }
            UiCommand::PinThread { thread_id, pinned } => {
                self.controller.pin_thread(&thread_id, pinned)
            }
            UiCommand::SettleThread { thread_id, settled } => {
                self.controller.settle_thread(&thread_id, settled)
            }
            UiCommand::SnoozeThread { thread_id, until } => {
                let (parsed, indefinite) = parse_snooze_until(until.as_deref());
                self.controller.snooze_thread(&thread_id, parsed, indefinite)
            }
            UiCommand::RenameThread { thread_id, title } => {
                self.controller.rename_thread(&thread_id, &title)
            }
            UiCommand::RegenerateThreadTitle { thread_id } => self
                .controller
                .regenerate_thread_title(&thread_id)
                .map(|_| ()),
            UiCommand::ArchiveThread { thread_id } => self.controller.archive_thread(&thread_id),
            UiCommand::UnarchiveThread { thread_id } => {
                self.controller.unarchive_thread(&thread_id)
            }
            UiCommand::DeleteThread { thread_id } => self.controller.delete_thread(&thread_id),
            UiCommand::SearchThreadsFts { query } => {
                let trimmed = query.trim().to_string();
                if trimmed.is_empty() {
                    self.push_ui_update(|state| {
                        for t in &mut state.threads {
                            t.search_snippet = None;
                        }
                    });
                    Ok(())
                } else {
                    self.controller
                        .search_threads(&ThreadSearchQuery {
                            query: trimmed,
                            project_id: None,
                            include_archived: false,
                            limit: 50,
                        })
                        .map(|hits| {
                            let by_tid: HashMap<String, String> = hits
                                .into_iter()
                                .map(|h| (h.thread_id, h.snippet))
                                .collect();
                            self.push_ui_update(move |state| {
                                for t in &mut state.threads {
                                    t.search_snippet = by_tid.get(&t.id).cloned();
                                }
                            });
                        })
                }
            }
            UiCommand::AddProject { path } => self
                .controller
                .add_project(CreateProjectInput {
                    workspace_root: path.clone(),
                    ..Default::default()
                })
                .map(|proj| {
                    let cwd = PathBuf::from(&proj.workspace_root);
                    {
                        let mut guard = self.ctx.lock().unwrap_or_else(|e| e.into_inner());
                        guard.active_project_id = Some(proj.id.clone());
                        guard.active_cwd = Some(cwd.clone());
                    }
                    let _ = self.controller.git_status(&cwd, false);
                    let branches = GitService::list_branches(&cwd, None)
                        .ok()
                        .map(|b| branch_names_from_refs(&b))
                        .filter(|v| !v.is_empty());
                    let file_nodes = self
                        .controller
                        .workspace_entries(&cwd, None)
                        .ok()
                        .map(|e| entries_to_file_nodes(&e, 0));
                    self.push_ui_update(move |state| {
                        state.thread_details.workspace_path = cwd.to_string_lossy().into_owned();
                        if let Some(nodes) = file_nodes {
                            state.file_tree = nodes;
                        }
                        if let Some(b) = branches {
                            state.composer.available_branches = b;
                        }
                    });
                })
                .map_err(|e| e.to_string()),
            UiCommand::ToggleProjectPinned { project_id } => self
                .controller
                .toggle_project_pinned(&project_id)
                .map(|_| ())
                .map_err(|e| e.to_string()),
            UiCommand::ToggleModelFavorite {
                provider_id,
                model_id,
            } => self
                .controller
                .toggle_model_favorite(&provider_id, &model_id)
                .map(|_| ())
                .map_err(|e| e.to_string()),
            UiCommand::SearchWorkspaceFiles { query } => {
                if let Some(cwd) = self.current_cwd() {
                    self.controller
                        .workspace_search_files(&cwd, &query, 40)
                        .map(|(entries, _truncated)| {
                            let palette_items: Vec<CommandPaletteItemVm> = entries
                                .iter()
                                .map(|e| CommandPaletteItemVm {
                                    id: format!("file:{}", e.path),
                                    group: "Files".to_string(),
                                    label: e.path.clone(),
                                    detail: e.size_bytes.map(|b| format!("{b} B")),
                                    icon_name: if e.kind == EntryKind::Directory {
                                        "folder".to_string()
                                    } else {
                                        "file-text".to_string()
                                    },
                                    shortcut: None,
                                })
                                .collect();
                            let mention_items: Vec<ComposerPopupItemVm> = entries
                                .iter()
                                .take(12)
                                .map(|e| ComposerPopupItemVm {
                                    id: format!("mention:{}", e.path),
                                    label: format!("@{}", e.path),
                                    detail: if e.kind == EntryKind::Directory {
                                        "folder".to_string()
                                    } else {
                                        "file".to_string()
                                    },
                                    icon_name: if e.kind == EntryKind::Directory {
                                        "folder".to_string()
                                    } else {
                                        "file-text".to_string()
                                    },
                                })
                                .collect();
                            self.push_ui_update(move |state| {
                                if state.command_palette.mode == CommandPaletteMode::Files {
                                    state.command_palette.items = palette_items;
                                    state.command_palette.selected_index = 0;
                                }
                                if state.composer.popup_kind == Some(ComposerPopupKind::Mention) {
                                    state.composer.popup_items = mention_items;
                                    state.composer.popup_selected = 0;
                                }
                            });
                        })
                        .map_err(|e| e.to_string())
                } else {
                    Ok(())
                }
            }
            UiCommand::SearchWorkspaceContents { query } => {
                let trimmed = query.trim().to_string();
                if trimmed.is_empty() {
                    self.push_ui_update(|state| {
                        state.workspace_search_hits.clear();
                        if state.command_palette.mode == CommandPaletteMode::ProjectSearch {
                            state.command_palette.items.clear();
                            state.command_palette.selected_index = 0;
                        }
                    });
                    Ok(())
                } else if let Some(cwd) = self.current_cwd() {
                    self.controller
                        .workspace_search_contents(&SearchContentsInput {
                            cwd,
                            query: trimmed,
                            limit: 80,
                            ..Default::default()
                        })
                        .map(|res| {
                            let hits: Vec<WorkspaceSearchHitVm> = res
                                .matches
                                .iter()
                                .map(|m| WorkspaceSearchHitVm {
                                    path: m.path.clone(),
                                    line: m.line_number as u32,
                                    preview: m.line_content.trim().to_string(),
                                })
                                .collect();
                            let palette_items: Vec<CommandPaletteItemVm> = hits
                                .iter()
                                .map(|h| CommandPaletteItemVm {
                                    id: format!("file:{}", h.path),
                                    group: "Search Results".to_string(),
                                    label: format!("{}:{}", h.path, h.line),
                                    detail: Some(h.preview.clone()),
                                    icon_name: "text-search".to_string(),
                                    shortcut: None,
                                })
                                .collect();
                            self.push_ui_update(move |state| {
                                state.workspace_search_hits = hits;
                                if state.command_palette.mode == CommandPaletteMode::ProjectSearch {
                                    state.command_palette.items = palette_items;
                                    state.command_palette.selected_index = 0;
                                }
                            });
                        })
                        .map_err(|e| e.to_string())
                } else {
                    Ok(())
                }
            }
            UiCommand::ExpandFileTreeDir { rel_path } => {
                if let Some(cwd) = self.current_cwd() {
                    let status_opt = GitService::status(&cwd, false).ok();
                    self.controller
                        .workspace_entries(&cwd, Some(&rel_path))
                        .map(|entries| {
                            let rel_for_ui = rel_path.clone();
                            self.push_ui_update(move |state| {
                                merge_expanded_dir_nodes(
                                    &mut state.file_tree,
                                    &rel_for_ui,
                                    &entries,
                                    status_opt.as_ref(),
                                );
                            });
                        })
                        .map_err(|e| e.to_string())
                } else {
                    Ok(())
                }
            }
            UiCommand::RefreshDiffScope {
                scope,
                base_ref,
                turn_id,
            } => {
                if let Some(cwd) = self.current_cwd() {
                    let status_opt = GitService::status(&cwd, false).ok();
                    let source = match scope {
                        DiffScope::WorkingTree => DiffSource::WorkingTree,
                        DiffScope::BranchRange => {
                            let resolved_base = match base_ref {
                                Some(ref b)
                                    if status_opt
                                        .as_ref()
                                        .and_then(|s| s.branch.as_deref())
                                        == Some(b.as_str()) =>
                                {
                                    status_opt.as_ref().and_then(|s| s.branch_base_ref.clone())
                                }
                                other => other,
                            };
                            DiffSource::BranchRange {
                                base_ref: resolved_base,
                            }
                        }
                        DiffScope::Checkpoint => {
                            let cp_sha = self
                                .current_thread_id()
                                .and_then(|tid| self.controller.orchestrator.snapshot(&tid).ok())
                                .and_then(|snap| {
                                    if let Some(ref req_id) = turn_id {
                                        snap.projection
                                            .checkpoints
                                            .iter()
                                            .find(|c| {
                                                &c.id == req_id
                                                    || c.run_id.as_deref() == Some(req_id.as_str())
                                            })
                                            .map(|c| c.checkpoint_ref.clone())
                                    } else {
                                        snap.projection
                                            .checkpoints
                                            .last()
                                            .map(|c| c.checkpoint_ref.clone())
                                    }
                                })
                                .filter(|s| !s.is_empty());
                            match cp_sha {
                                Some(sha) => DiffSource::Commit { sha },
                                None => DiffSource::WorkingTree,
                            }
                        }
                        DiffScope::ToolCall => DiffSource::WorkingTree,
                    };
                    self.controller
                        .git_diff_preview(&cwd, source, false)
                        .map(|preview| {
                            let files = diff_preview_to_vms(&preview, status_opt.as_ref());
                            self.push_ui_update(move |state| {
                                state.diff_scope = scope;
                                state.diff_files = files;
                            });
                        })
                        .map_err(|e| e.to_string())
                } else {
                    Err("no active workspace for diff scope".to_string())
                }
            }
            UiCommand::GitStageToggle { path, staged } => {
                if let Some(cwd) = self.current_cwd() {
                    self.controller
                        .git_stage_toggle(&cwd, &path, staged)
                        .map_err(|e| e.to_string())
                } else {
                    Err("no active workspace for git stage".to_string())
                }
            }
            UiCommand::GitDiscardFile { path } => {
                if let Some(cwd) = self.current_cwd() {
                    self.controller
                        .git_discard_file(&cwd, &path)
                        .map(|_| {
                            self.controller.push_toast(
                                ToastLevel::Info,
                                format!("Discarded changes in {path}"),
                                None,
                            );
                        })
                        .map_err(|e| e.to_string())
                } else {
                    Err("no active workspace for git discard".to_string())
                }
            }
            UiCommand::GitCommit {
                message,
                push,
                create_pr,
            }
            | UiCommand::GitCommitStacked {
                message,
                push,
                create_pr,
            } => {
                if let Some(cwd) = self.current_cwd() {
                    self.controller
                        .git_commit_stacked(&cwd, message, push, create_pr)
                        .map(|res| {
                            let title = if let Some(num) = res.pr_number {
                                format!("Committed, pushed & opened PR #{num}")
                            } else if res.pushed {
                                "Committed & pushed".to_string()
                            } else {
                                "Commit succeeded".to_string()
                            };
                            self.controller.push_toast(
                                ToastLevel::Success,
                                title,
                                res.pr_url,
                            );
                        })
                        .map_err(|e| e.to_string())
                } else {
                    Err("no active workspace for git commit".to_string())
                }
            }
            UiCommand::GitPush => {
                if let Some(cwd) = self.current_cwd() {
                    self.controller
                        .git_push(&cwd)
                        .map(|_| {
                            self.controller
                                .push_toast(ToastLevel::Success, "Pushed branch", None);
                        })
                        .map_err(|e| e.to_string())
                } else {
                    Err("no active workspace for git push".to_string())
                }
            }
            UiCommand::GitPull => {
                if let Some(cwd) = self.current_cwd() {
                    self.controller
                        .git_pull(&cwd)
                        .map(|pulled| {
                            self.controller.push_toast(
                                ToastLevel::Info,
                                if pulled {
                                    "Pulled latest changes"
                                } else {
                                    "Already up to date"
                                },
                                None,
                            );
                        })
                        .map_err(|e| e.to_string())
                } else {
                    Err("no active workspace for git pull".to_string())
                }
            }
            UiCommand::SelectBranch { branch } => {
                if let Some(cwd) = self.current_cwd() {
                    self.controller
                        .git_switch_branch(&cwd, &branch)
                        .map_err(|e| e.to_string())
                } else {
                    Err("no active workspace for branch switch".to_string())
                }
            }
            UiCommand::CreateBranch { name, worktree } => {
                if let Some(cwd) = self.current_cwd() {
                    let res = if worktree {
                        self.controller
                            .git_create_worktree(&cwd, &name, None)
                            .map(|wt| {
                                let mut guard =
                                    self.ctx.lock().unwrap_or_else(|e| e.into_inner());
                                guard.active_cwd = Some(wt.path.clone());
                                drop(guard);
                                self.controller.push_toast(
                                    ToastLevel::Success,
                                    format!("Created worktree for {name}"),
                                    Some(wt.path.to_string_lossy().into_owned()),
                                );
                            })
                    } else {
                        self.controller.git_create_branch(&cwd, &name, true).map(|_| {
                            self.controller.push_toast(
                                ToastLevel::Success,
                                format!("Created branch {name}"),
                                None,
                            );
                        })
                    };
                    if res.is_ok() {
                        if let Ok(branches) = GitService::list_branches(&cwd, None) {
                            let names = branch_names_from_refs(&branches);
                            let branch_clone = name.clone();
                            self.push_ui_update(move |state| {
                                state.composer.branch = branch_clone.clone();
                                state.thread_details.branch = branch_clone;
                                if !names.is_empty() {
                                    state.composer.available_branches = names;
                                }
                            });
                        }
                    }
                    res.map_err(|e| e.to_string())
                } else {
                    Err("no active workspace for branch creation".to_string())
                }
            }
            UiCommand::LoadPullRequests => {
                if let Some(cwd) = self.current_cwd() {
                    match self.controller.git_prs(&cwd, "open", 30) {
                        Ok(prs) => {
                            let pr_items: Vec<PullRequestItemVm> =
                                prs.iter().map(pr_summary_to_item_vm).collect();
                            let pr_badges: Vec<PrBadgeVm> =
                                prs.iter().take(5).map(pr_summary_to_badge_vm).collect();
                            self.push_ui_update(move |state| {
                                state.pull_requests = pr_items;
                                if !pr_badges.is_empty() {
                                    state.thread_details.linked_prs = pr_badges;
                                }
                            });
                            Ok(())
                        }
                        Err(GitError::Unavailable(msg)) => {
                            self.controller.push_toast(
                                ToastLevel::Info,
                                "GitHub CLI unavailable",
                                Some(msg),
                            );
                            Ok(())
                        }
                        Err(e) => Err(e.to_string()),
                    }
                } else {
                    Ok(())
                }
            }
            UiCommand::LoadIssues => {
                if let Some(cwd) = self.current_cwd() {
                    match self.controller.git_issues(&cwd, "open", 30) {
                        Ok(issues) => {
                            let issue_items: Vec<IssueItemVm> =
                                issues.iter().map(issue_summary_to_item_vm).collect();
                            self.push_ui_update(move |state| {
                                state.issues = issue_items;
                            });
                            Ok(())
                        }
                        Err(GitError::Unavailable(msg)) => {
                            self.controller.push_toast(
                                ToastLevel::Info,
                                "GitHub CLI unavailable",
                                Some(msg),
                            );
                            Ok(())
                        }
                        Err(e) => Err(e.to_string()),
                    }
                } else {
                    Ok(())
                }
            }
            UiCommand::OpenFile {
                path,
                highlight_line,
            } => {
                if let Some(cwd) = self.current_cwd() {
                    match self.controller.workspace_read_file(&cwd, &path) {
                        Ok(read) => {
                            let preview = file_read_to_preview_vm(&read, highlight_line);
                            self.push_ui_update(move |state| {
                                state.file_preview = Some(preview);
                            });
                            Ok(())
                        }
                        Err(e) => Err(e.to_string()),
                    }
                } else {
                    Err("no active workspace for file preview".to_string())
                }
            }
            UiCommand::OpenFileInEditor { path, line } => {
                let raw = PathBuf::from(&path);
                let target = if raw.is_absolute() {
                    raw
                } else if let Some(cwd) = self.current_cwd() {
                    cwd.join(raw)
                } else {
                    raw
                };
                let editor = self.controller.settings.get().favorite_editor;
                let kind = parse_editor_kind(&editor);
                self.controller
                    .open_path_in_editor(kind, &target, line)
                    .map_err(|e| e.to_string())
            }
            UiCommand::RunProjectScript { script_id } => {
                let tid = self
                    .current_thread_id()
                    .unwrap_or_else(|| "global".to_string());
                let pid = self
                    .ctx
                    .lock()
                    .unwrap_or_else(|e| e.into_inner())
                    .active_project_id
                    .clone()
                    .or_else(|| {
                        self.controller
                            .projects
                            .list()
                            .into_iter()
                            .find(|p| p.deleted_at.is_none())
                            .map(|p| p.id)
                    });
                if let (Some(pid), Some(cwd)) = (pid, self.current_cwd()) {
                    let scripts = self.controller.projects.effective_scripts(&pid);
                    if let Some(script) = scripts.iter().find(|s| s.id == script_id) {
                        self.controller
                            .run_script(&tid, script, &cwd)
                            .map(|_| ())
                            .map_err(|e| e.to_string())
                    } else {
                        Err(format!("project script {script_id} not found"))
                    }
                } else {
                    Err("no active project for script execution".to_string())
                }
            }
            UiCommand::StopProjectScript { script_id } => {
                let tid = self
                    .current_thread_id()
                    .unwrap_or_else(|| "global".to_string());
                self.controller.stop_script(&tid, &script_id);
                self.controller.push_toast(
                    ToastLevel::Info,
                    format!("Stopped script '{script_id}'"),
                    None,
                );
                Ok(())
            }
            UiCommand::OpenInEditor { editor, path } => {
                let kind = parse_editor_kind(&editor);
                self.controller
                    .open_path_in_editor(kind, Path::new(&path), None)
                    .map_err(|e| e.to_string())
            }
            UiCommand::TerminalEnsureOpen { thread_id } => {
                let tid = thread_id
                    .or_else(|| self.current_thread_id())
                    .unwrap_or_else(|| "default".to_string());
                let existing = self.controller.terminals.list(Some(&tid));
                if !existing.is_empty() {
                    let tabs = self.build_terminal_tabs_from_summaries(&existing);
                    self.push_ui_update(move |state| {
                        state.terminal_open = true;
                        if state.terminal_tabs.is_empty() {
                            state.active_terminal_tab_id = tabs.first().map(|t| t.id.clone());
                            state.terminal_tabs = tabs;
                        }
                    });
                    Ok(())
                } else {
                    self.spawn_terminal_tab_for_thread(&tid).map(|tab| {
                        self.push_ui_update(move |state| {
                            state.terminal_open = true;
                            if !state.terminal_tabs.iter().any(|t| t.id == tab.id) {
                                state.active_terminal_tab_id = Some(tab.id.clone());
                                state.terminal_tabs.push(tab);
                            }
                        });
                    })
                }
            }
            UiCommand::TerminalNew => {
                let tid = self
                    .current_thread_id()
                    .unwrap_or_else(|| "default".to_string());
                self.spawn_terminal_tab_for_thread(&tid).map(|tab| {
                    self.push_ui_update(move |state| {
                        state.terminal_open = true;
                        if !state.terminal_tabs.iter().any(|t| t.id == tab.id) {
                            state.active_terminal_tab_id = Some(tab.id.clone());
                            state.terminal_tabs.push(tab);
                        }
                    });
                })
            }
            UiCommand::TerminalSplit { vertical } => {
                let active_tab = self
                    .ctx
                    .lock()
                    .unwrap_or_else(|e| e.into_inner())
                    .active_terminal_id
                    .clone();
                let axis = if vertical {
                    SplitAxis::Vertical
                } else {
                    SplitAxis::Horizontal
                };
                if let Some(tab_id) = active_tab {
                    self.split_terminal_pane(tab_id, axis)
                } else {
                    let tid = self
                        .current_thread_id()
                        .unwrap_or_else(|| "default".to_string());
                    self.spawn_terminal_tab_for_thread(&tid).map(|tab| {
                        self.push_ui_update(move |state| {
                            state.terminal_open = true;
                            state.active_terminal_tab_id = Some(tab.id.clone());
                            state.terminal_tabs.push(tab);
                        });
                    })
                }
            }
            UiCommand::TerminalSplitPane { tab_id, axis } => {
                self.split_terminal_pane(tab_id, axis)
            }
            UiCommand::TerminalResize {
                session_id,
                cols,
                rows,
            } => {
                let tid = self.resolve_pane_thread(&session_id);
                self.controller
                    .terminal_resize(&tid, &session_id, cols.max(10), rows.max(4))
                    .map_err(|e| e.to_string())
            }
            UiCommand::TerminalInput { pane_id, data } => {
                let tid = self.resolve_pane_thread(&pane_id);
                self.controller
                    .terminal_write(&tid, &pane_id, data.as_bytes())
                    .map_err(|e| e.to_string())
            }
            UiCommand::TerminalClear { tab_id } => {
                let pane_ids = self
                    .ctx
                    .lock()
                    .unwrap_or_else(|e| e.into_inner())
                    .tab_panes
                    .get(&tab_id)
                    .cloned()
                    .unwrap_or_else(|| vec![tab_id.clone()]);
                let mut first_err: Option<String> = None;
                for pid in pane_ids {
                    let tid = self.resolve_pane_thread(&pid);
                    if let Err(err) = self.controller.terminal_clear(&tid, &pid) {
                        if first_err.is_none() {
                            first_err = Some(err.to_string());
                        }
                    }
                }
                match first_err {
                    Some(e) => Err(e),
                    None => Ok(()),
                }
            }
            UiCommand::TerminalClose { tab_id } => {
                let pane_ids = {
                    let mut guard = self.ctx.lock().unwrap_or_else(|e| e.into_inner());
                    guard
                        .tab_panes
                        .remove(&tab_id)
                        .unwrap_or_else(|| vec![tab_id.clone()])
                };
                let mut first_err: Option<String> = None;
                for pid in pane_ids {
                    let tid = self.resolve_pane_thread(&pid);
                    self.ctx
                        .lock()
                        .unwrap_or_else(|e| e.into_inner())
                        .pane_thread
                        .remove(&pid);
                    if let Err(err) = self.controller.terminal_close(&tid, &pid) {
                        if first_err.is_none() {
                            first_err = Some(err.to_string());
                        }
                    }
                }
                match first_err {
                    Some(e) => Err(e),
                    None => Ok(()),
                }
            }
            UiCommand::TerminalPaste { session_id, text } => {
                if text.is_empty() {
                    Ok(())
                } else {
                    let tid = self.resolve_pane_thread(&session_id);
                    // Reset scrollback to bottom on paste and send bytes to PTY.
                    self.ctx
                        .lock()
                        .unwrap_or_else(|e| e.into_inner())
                        .terminal_scrollback
                        .insert(session_id.clone(), 0);
                    self.controller
                        .terminal_write(&tid, &session_id, text.as_bytes())
                        .map_err(|e| e.to_string())
                }
            }
            UiCommand::TerminalScrollback { session_id, delta } => {
                let tid = self.resolve_pane_thread(&session_id);
                let next_offset = {
                    let mut guard = self.ctx.lock().unwrap_or_else(|e| e.into_inner());
                    let cur = *guard.terminal_scrollback.get(&session_id).unwrap_or(&0) as i64;
                    let next = (cur + delta as i64).clamp(0, 5000) as usize;
                    guard.terminal_scrollback.insert(session_id.clone(), next);
                    next
                };
                match self
                    .controller
                    .terminal_screen(&tid, &session_id, next_offset)
                {
                    Ok(snap) => {
                        let grid = screen_to_grid_vm(&snap);
                        self.push_ui_update(move |state| {
                            for tab in &mut state.terminal_tabs {
                                for pane in &mut tab.panes {
                                    if pane.id == session_id {
                                        pane.grid = grid.clone();
                                    }
                                }
                            }
                        });
                        Ok(())
                    }
                    Err(e) => Err(e.to_string()),
                }
            }
            UiCommand::RefreshProviders => {
                let cwd = self
                    .current_cwd()
                    .map(|p| p.to_string_lossy().into_owned())
                    .unwrap_or_else(|| ".".to_string());
                let _ = self.controller.providers.refresh_all(&cwd);
                Ok(())
            }
            UiCommand::ToggleProviderEnabled {
                provider_id,
                enabled,
            } => {
                let res = self
                    .controller
                    .toggle_provider_enabled(&provider_id, enabled);
                if res.is_ok() && enabled {
                    let cwd = self
                        .current_cwd()
                        .map(|p| p.to_string_lossy().into_owned())
                        .unwrap_or_else(|| ".".to_string());
                    let _ = self.controller.providers.refresh_one(&provider_id, &cwd);
                }
                res
            }
            UiCommand::ToggleModelEnabled {
                provider_id,
                model_id,
                enabled,
            } => self
                .controller
                .toggle_model_enabled(&provider_id, &model_id, enabled),
            UiCommand::AddCustomModel {
                provider_id,
                slug,
                display_name,
            } => self
                .controller
                .add_custom_model(&provider_id, &slug, &display_name),
            UiCommand::UpdateProviderConfig {
                provider_id,
                binary_path,
                home_dir,
                shadow_home,
                launch_args,
            } => {
                let cwd = self
                    .current_cwd()
                    .map(|p| p.to_string_lossy().into_owned())
                    .unwrap_or_else(|| ".".to_string());
                self.controller.update_provider_config(
                    &provider_id,
                    binary_path,
                    home_dir,
                    shadow_home,
                    launch_args,
                    &cwd,
                )
            }
            UiCommand::ProviderLogin { provider_id } => {
                match self.controller.providers.start_login(&provider_id) {
                    Ok(msg) => {
                        self.controller.push_toast(
                            ToastLevel::Info,
                            format!("Sign in: {provider_id}"),
                            Some(msg),
                        );
                        Ok(())
                    }
                    Err(e) => Err(e.to_string()),
                }
            }
            UiCommand::ProviderLogout { provider_id } => {
                match self.controller.providers.logout(&provider_id) {
                    Ok(()) => {
                        let cwd = self
                            .current_cwd()
                            .map(|p| p.to_string_lossy().into_owned())
                            .unwrap_or_else(|| ".".to_string());
                        let _ = self.controller.providers.refresh_one(&provider_id, &cwd);
                        self.controller.push_toast(
                            ToastLevel::Success,
                            format!("Signed out of {provider_id}"),
                            None,
                        );
                        Ok(())
                    }
                    Err(e) => Err(e.to_string()),
                }
            }
            UiCommand::RefreshUsage {
                period,
                env_filter,
                provider_filter,
            } => {
                let filter = usage_period_to_filter(period);
                let snaps = self.controller.usage_summary_filtered(
                    filter,
                    provider_filter.as_deref(),
                    true,
                );
                let orch = Arc::clone(&self.controller.orchestrator);
                self.push_ui_update(move |state| {
                    let metric = state.usage.metric;
                    state.usage = compute_usage_vm(
                        &orch,
                        &snaps,
                        metric,
                        period,
                        env_filter,
                        provider_filter,
                    );
                });
                Ok(())
            }
            UiCommand::RefreshFileTree => {
                if let Some(cwd) = self.current_cwd() {
                    match self.controller.workspace_entries(&cwd, None) {
                        Ok(entries) => {
                            let status = GitService::status(&cwd, false).ok();
                            let mut nodes = entries_to_file_nodes(&entries, 0);
                            if let Some(ref st) = status {
                                for node in &mut nodes {
                                    node.git_status = status_for_path(st, &node.path);
                                }
                            }
                            self.push_ui_update(move |state| {
                                state.file_tree = nodes;
                            });
                            Ok(())
                        }
                        Err(e) => Err(e.to_string()),
                    }
                } else {
                    Ok(())
                }
            }
            UiCommand::RemoveProject { project_id } => self.controller.remove_project(&project_id),
            UiCommand::UpsertKeybinding { command, key, when } => {
                let res = self.controller.keybindings.upsert(KeybindingRule {
                    command,
                    key,
                    when,
                });
                match res {
                    Ok(()) => {
                        let settings = self.controller.settings.get();
                        let kb = self.controller.keybindings.resolved();
                        let vm = settings_to_vm(&settings, &kb);
                        self.push_ui_update(move |state| {
                            state.settings.keybindings = vm.keybindings;
                        });
                        Ok(())
                    }
                    Err(e) => Err(e.to_string()),
                }
            }
            UiCommand::ResetKeybindings => match self.controller.keybindings.reset_defaults() {
                Ok(()) => {
                    let settings = self.controller.settings.get();
                    let kb = self.controller.keybindings.resolved();
                    let vm = settings_to_vm(&settings, &kb);
                    self.push_ui_update(move |state| {
                        state.settings.keybindings = vm.keybindings;
                    });
                    Ok(())
                }
                Err(e) => Err(e.to_string()),
            },
            UiCommand::RestoreDefaultSettings => {
                let res = self.controller.settings.update(|s| *s = Settings::default());
                match res {
                    Ok(updated) => {
                        self.controller
                            .publish_event(AppEvent::SettingsUpdated(updated));
                        Ok(())
                    }
                    Err(e) => Err(e.to_string()),
                }
            }
            UiCommand::PairRemoteDevice {
                control_plane_url,
                code,
            } => match self.controller.pair_remote_device(&control_plane_url, &code) {
                Ok(msg) => {
                    self.controller
                        .push_toast(ToastLevel::Success, msg, None);
                    Ok(())
                }
                Err(e) => Err(e),
            },
            UiCommand::SendSideChatMessage { thread_id, text } => {
                let (provider_id, model_id) = {
                    let guard = self.ctx.lock().unwrap_or_else(|e| e.into_inner());
                    (
                        guard
                            .active_provider_id
                            .clone()
                            .unwrap_or_else(|| "codex".to_string()),
                        guard
                            .active_model_id
                            .clone()
                            .unwrap_or_else(|| "default".to_string()),
                    )
                };
                let selection = ModelSelection {
                    instance_id: provider_id,
                    model: model_id,
                    options: BTreeMap::new(),
                };
                self.controller
                    .send_message(&thread_id, &text, Vec::new(), Some(selection), false)
            }
            UiCommand::LoadWorkspaceSkills => {
                let cwd = self.current_cwd();
                let skills = AppController::discover_workspace_skills(cwd.as_deref());
                self.push_ui_update(move |state| {
                    state.workspace_skills = skills;
                });
                Ok(())
            }
            UiCommand::SaveSettings(vm) => {
                {
                    let mut guard = self.ctx.lock().unwrap_or_else(|e| e.into_inner());
                    guard.latest_settings = Some((*vm).clone());
                }
                self.controller
                    .settings
                    .update(|s| apply_settings_vm_to_settings(&vm, s))
                    .map(|updated| {
                        self.controller
                            .publish_event(AppEvent::SettingsUpdated(updated));
                    })
                    .map_err(|e| e.to_string())
            }
            UiCommand::SaveAppState(snapshot) => {
                {
                    let mut guard = self.ctx.lock().unwrap_or_else(|e| e.into_inner());
                    if snapshot.active_thread_id.is_some() {
                        guard.active_thread_id = snapshot.active_thread_id.clone();
                    }
                    if snapshot.active_project_id.is_some() {
                        guard.active_project_id = snapshot.active_project_id.clone();
                    }
                }
                self.controller
                    .app_state
                    .update(|p| apply_app_state_snapshot_to_persisted(&snapshot, p))
                    .map(|_| ())
                    .map_err(|e| e.to_string())
            }
        };

        if let Err(err) = result {
            self.controller
                .push_toast(ToastLevel::Error, "Action failed", Some(err));
        }
    }

    pub fn shutdown(&self) {
        self.shutdown.store(true, Ordering::SeqCst);
        let _ = self.cmd_tx.lock().unwrap_or_else(|e| e.into_inner()).take();
    }
}

impl UiCommandSink for AppUiBridge {
    fn emit(&self, command: UiCommand) {
        if let Some(tx) = self.cmd_tx.lock().unwrap_or_else(|e| e.into_inner()).as_ref() {
            let _ = tx.send(command);
        }
    }
}

impl Drop for AppUiBridge {
    fn drop(&mut self) {
        self.shutdown();
    }
}

// =============================================================================
// Domain -> ViewModel Conversion & Reconciliation Helpers
// =============================================================================

/// Replaces an optimistic `thread-N` UI stub with the authoritative backend thread ID so
/// creating a thread never leaves a ghost stub row in `UiState`.
pub fn reconcile_optimistic_thread(
    state: &mut UiState,
    optimistic_id: Option<&str>,
    real_id: &str,
    real_vm: Option<ThreadVm>,
) {
    if let Some(opt_id) = optimistic_id {
        if opt_id != real_id {
            let real_exists = state.threads.iter().any(|t| t.id == real_id);
            if real_exists {
                state.threads.retain(|t| t.id != opt_id);
            } else if let Some(slot) = state.threads.iter_mut().find(|t| t.id == opt_id) {
                if let Some(vm) = real_vm {
                    *slot = vm;
                } else {
                    slot.id = real_id.to_string();
                }
            } else if let Some(vm) = real_vm {
                state.threads.insert(0, vm);
            }
            if let Some(tl) = state.timeline_by_thread.remove(opt_id) {
                state
                    .timeline_by_thread
                    .entry(real_id.to_string())
                    .or_insert(tl);
            }
            if let Some(q) = state.queued_by_thread.remove(opt_id) {
                state
                    .queued_by_thread
                    .entry(real_id.to_string())
                    .or_insert(q);
            }
            for entry in &mut state.nav_back {
                if entry == opt_id {
                    *entry = real_id.to_string();
                }
            }
            for entry in &mut state.nav_forward {
                if entry == opt_id {
                    *entry = real_id.to_string();
                }
            }
        }
    } else if !state.threads.iter().any(|t| t.id == real_id) {
        if let Some(vm) = real_vm {
            state.threads.insert(0, vm);
        }
    }
    state.active_thread_id = Some(real_id.to_string());
}

/// Parses RFC3339 timestamps OR human snooze preset strings (`"1h"`, `"3 hours"`,
/// `"Tomorrow 9 AM"`, `"Next week"`, `"indefinite"`) into `(until, indefinite)`.
pub fn parse_snooze_until(raw: Option<&str>) -> (Option<DateTime<Utc>>, bool) {
    let Some(s) = raw.map(str::trim).filter(|s| !s.is_empty()) else {
        return (None, false);
    };
    let lower = s.to_ascii_lowercase();
    if lower == "indefinite"
        || lower == "forever"
        || lower.contains("manual")
        || lower.contains("until i")
    {
        return (None, true);
    }
    if let Ok(dt) = DateTime::parse_from_rfc3339(s) {
        return (Some(dt.with_timezone(&Utc)), false);
    }
    let now = Utc::now();
    let delta = if lower.contains("15m") || lower.contains("15 min") {
        chrono::Duration::minutes(15)
    } else if lower.contains("30m") || lower.contains("30 min") {
        chrono::Duration::minutes(30)
    } else if lower.contains("1h") || lower.contains("1 hour") {
        chrono::Duration::hours(1)
    } else if lower.contains("2h") || lower.contains("2 hour") {
        chrono::Duration::hours(2)
    } else if lower.contains("3h") || lower.contains("3 hour") || lower.contains("later today") {
        chrono::Duration::hours(3)
    } else if lower.contains("4h") || lower.contains("4 hour") {
        chrono::Duration::hours(4)
    } else if lower.contains("tomorrow") || lower.contains("24h") || lower.contains("1d") {
        chrono::Duration::hours(24)
    } else if lower.contains("3d") || lower.contains("3 day") {
        chrono::Duration::days(3)
    } else if lower.contains("week") || lower.contains("7d") {
        chrono::Duration::days(7)
    } else {
        chrono::Duration::hours(1)
    };
    (Some(now + delta), false)
}

/// Merges child entries of an expanded directory `rel_path` cleanly into `file_tree` without duplicating rows.
pub fn merge_expanded_dir_nodes(
    tree: &mut Vec<FileNodeVm>,
    rel_path: &str,
    entries: &[WorkspaceEntry],
    vcs_status: Option<&VcsStatus>,
) {
    let Some(parent_idx) = tree.iter().position(|n| n.path == rel_path) else {
        return;
    };
    let parent_depth = tree[parent_idx].depth;
    tree[parent_idx].expanded = true;

    // Remove any existing descendants of this directory before inserting fresh children.
    let mut end_idx = parent_idx + 1;
    while end_idx < tree.len() && tree[end_idx].depth > parent_depth {
        end_idx += 1;
    }
    tree.drain((parent_idx + 1)..end_idx);

    let mut children = entries_to_file_nodes(entries, parent_depth + 1);
    if let Some(status) = vcs_status {
        for node in &mut children {
            node.git_status = status_for_path(status, &node.path);
        }
    }
    let insert_at = parent_idx + 1;
    for (offset, child) in children.into_iter().enumerate() {
        tree.insert(insert_at + offset, child);
    }
}

fn apply_app_state_snapshot_to_persisted(snap: &AppStateSnapshotVm, p: &mut PersistedAppState) {
    p.sidebar_open = snap.sidebar_open;
    p.sidebar_width = snap.sidebar_width;
    p.right_panel_open = snap.right_panel_open;
    p.right_panel_width = snap.right_panel_width;
    p.thread_details_open = snap.thread_details_open;
    p.terminal_drawer_open = snap.terminal_open;
    p.terminal_drawer_height = snap.terminal_height;
    p.active_thread_id = snap.active_thread_id.clone();
    p.active_project_id = snap.active_project_id.clone();
    p.composer_drafts = snap
        .drafts_by_thread
        .iter()
        .map(|(k, v)| (k.clone(), v.clone()))
        .collect();
    p.stashed_prompts = snap
        .stashed_prompts
        .iter()
        .enumerate()
        .map(|(idx, text)| (format!("{idx:04}"), text.clone()))
        .collect();

    let mut history: Vec<NavigationEntry> = snap
        .nav_back
        .iter()
        .map(|tid| NavigationEntry {
            route: format!("/thread/{tid}"),
            project_id: snap.active_project_id.clone(),
            thread_id: Some(tid.clone()),
        })
        .collect();
    let idx = history.len();
    if let Some(ref active) = snap.active_thread_id {
        history.push(NavigationEntry {
            route: format!("/thread/{active}"),
            project_id: snap.active_project_id.clone(),
            thread_id: Some(active.clone()),
        });
    }
    for tid in snap.nav_forward.iter().rev() {
        history.push(NavigationEntry {
            route: format!("/thread/{tid}"),
            project_id: snap.active_project_id.clone(),
            thread_id: Some(tid.clone()),
        });
    }
    p.navigation_history = history;
    p.navigation_index = idx;
}

fn restore_nav_history(persisted: &PersistedAppState, state: &mut UiState) {
    if persisted.navigation_history.is_empty() {
        return;
    }
    let idx = persisted
        .navigation_index
        .min(persisted.navigation_history.len().saturating_sub(1));
    state.nav_back = persisted.navigation_history[..idx]
        .iter()
        .filter_map(|e| e.thread_id.clone())
        .collect();
    state.nav_forward = persisted.navigation_history[(idx + 1)..]
        .iter()
        .rev()
        .filter_map(|e| e.thread_id.clone())
        .collect();
}

fn pick_default_ready_provider_model(
    snaps: &[ProviderSnapshot],
    settings: &Settings,
) -> Option<(String, String, String, Option<String>)> {
    let is_pickable = |s: &&ProviderSnapshot| {
        s.enabled && s.installed && s.state == ProviderHealthState::Ready && !s.models.is_empty()
    };

    // 1. Honor persisted last-used provider/model if still Ready & enabled.
    if let Some(last) = settings.extra.get("lastUsedModel") {
        let last_pid = last.get("providerId").and_then(Value::as_str);
        let last_mid = last.get("modelId").and_then(Value::as_str);
        if let (Some(pid), Some(mid)) = (last_pid, last_mid) {
            if let Some(provider) = snaps
                .iter()
                .find(|s| s.instance_id == pid && is_pickable(s))
            {
                if let Some(model) = provider.models.iter().find(|m| m.slug == mid) {
                    let label = model
                        .short_name
                        .clone()
                        .unwrap_or_else(|| model.name.clone());
                    let effort = model
                        .capabilities
                        .default_effort
                        .clone()
                        .or_else(|| model.capabilities.reasoning_efforts.first().cloned());
                    return Some((provider.instance_id.clone(), model.slug.clone(), label, effort));
                }
            }
        }
    }

    // 2. Otherwise pick the first Ready & enabled provider in canonical priority order.
    const PRIORITY: &[&str] = &["codex", "agy", "claude", "cursor", "opencode", "pi"];
    let ready = PRIORITY
        .iter()
        .find_map(|&id| {
            snaps
                .iter()
                .find(|s| s.instance_id == id && is_pickable(s))
        })
        .or_else(|| snaps.iter().find(|s| is_pickable(s)))?;

    let model = ready
        .models
        .iter()
        .find(|m| m.is_default)
        .or_else(|| ready.models.iter().find(|m| !m.is_legacy))
        .or_else(|| ready.models.first())?;
    let label = model
        .short_name
        .clone()
        .unwrap_or_else(|| model.name.clone());
    let effort = model
        .capabilities
        .default_effort
        .clone()
        .or_else(|| model.capabilities.reasoning_efforts.first().cloned());
    Some((ready.instance_id.clone(), model.slug.clone(), label, effort))
}

fn apply_default_ready_provider_model(
    snaps: &[ProviderSnapshot],
    settings: &Settings,
    composer: &mut crate::ui::state::ComposerState,
    composer_effort_id: &mut String,
) {
    let current_is_valid = snaps.iter().any(|s| {
        s.instance_id == composer.provider_id
            && s.enabled
            && s.installed
            && s.state == ProviderHealthState::Ready
            && s.models.iter().any(|m| m.slug == composer.model_id)
    });
    if current_is_valid {
        return;
    }
    if let Some((provider_id, model_id, model_label, effort)) =
        pick_default_ready_provider_model(snaps, settings)
    {
        composer.provider_id = provider_id;
        composer.model_id = model_id;
        composer.model_label = model_label;
        if let Some(eff) = effort {
            *composer_effort_id = eff;
        }
    }
}

fn branch_names_from_refs(refs: &[crate::git::GitBranchRef]) -> Vec<String> {
    let mut names = Vec::new();
    for r in refs {
        if !r.is_remote && !names.contains(&r.name) {
            names.push(r.name.clone());
        }
    }
    if names.is_empty() {
        for r in refs {
            if !names.contains(&r.name) {
                names.push(r.name.clone());
            }
        }
    }
    names
}

fn hydrate_thread_details_from_projection(
    proj: &Projection,
    all_snapshots: &[crate::orchestration::types::ThreadSnapshot],
    projects: &[ProjectVm],
    details: &mut ThreadDetailsVm,
) {
    if let Some(ref b) = proj.thread.branch {
        if !b.is_empty() {
            details.branch = b.clone();
        }
    }

    // Linked PRs from thread projection
    if !proj.thread.linked_pull_requests.is_empty() {
        details.linked_prs = proj
            .thread
            .linked_pull_requests
            .iter()
            .map(|pr| PrBadgeVm {
                number: pr.number as u32,
                title: pr.title.clone().unwrap_or_default(),
                state: match pr.state.as_deref() {
                    Some("merged") => PrStateVm::Merged,
                    Some("closed") => PrStateVm::Closed,
                    _ if pr.is_draft => PrStateVm::Draft,
                    _ => PrStateVm::Open,
                },
                checks_passed: true,
                stack_count: proj.thread.linked_pull_requests.len().min(u8::MAX as usize) as u8,
            })
            .collect();
    }

    // Project scripts
    if let Some(project) = projects.iter().find(|p| p.id == proj.thread.project_id) {
        details.scripts = project.scripts.clone();
    }

    // Agent tasks from latest plan steps
    details.tasks = proj
        .plans
        .iter()
        .rev()
        .find(|p| !p.steps.is_empty())
        .map(|p| {
            p.steps
                .iter()
                .map(|st| AgentTaskVm {
                    id: st.id.clone(),
                    title: st.text.clone(),
                    status: match st.status.as_str() {
                        "completed" | "done" => AgentTaskStatus::Completed,
                        "in_progress" | "in-progress" | "running" => AgentTaskStatus::InProgress,
                        _ => AgentTaskStatus::Pending,
                    },
                })
                .collect()
        })
        .unwrap_or_default();

    // Parent & child threads
    details.parent_thread = proj.thread.lineage.parent_thread_id.as_ref().map(|pid| {
        let title = all_snapshots
            .iter()
            .find(|s| &s.projection.thread.id == pid)
            .map(|s| s.projection.thread.title.clone())
            .unwrap_or_else(|| pid.clone());
        (pid.clone(), title)
    });

    let mut children: Vec<(String, String, ThreadStatus)> = Vec::new();
    for sub in &proj.subagents {
        let cid = sub.child_thread_id.clone().unwrap_or_else(|| sub.id.clone());
        let title = sub
            .title
            .clone()
            .unwrap_or_else(|| first_line_title(&sub.prompt));
        let st = match sub.status.as_str() {
            "running" => ThreadStatus::Working,
            "failed" => ThreadStatus::Failed,
            "completed" => ThreadStatus::Completed,
            _ => ThreadStatus::Waiting,
        };
        children.push((cid, title, st));
    }
    for snap in all_snapshots {
        if snap.projection.thread.lineage.parent_thread_id.as_deref()
            == Some(proj.thread.id.as_str())
            && !children.iter().any(|(id, _, _)| id == &snap.projection.thread.id)
        {
            let vm = projection_to_thread_vm(&snap.projection, false);
            children.push((vm.id, vm.title, vm.status));
        }
    }
    details.child_threads = children;

    // Session tokens, cost & context window usage
    let mut total_in = 0u64;
    let mut total_out = 0u64;
    let mut total_cached = 0u64;
    let mut last_used = 0u64;
    let mut last_max: Option<u64> = None;
    for turn in &proj.provider_turns {
        if let Some(ref u) = turn.token_usage {
            total_in = total_in.saturating_add(u.input_tokens.max(0) as u64);
            total_out = total_out.saturating_add(u.output_tokens.max(0) as u64);
            total_cached = total_cached.saturating_add(u.cached_input_tokens.max(0) as u64);
            if u.used_tokens > 0 {
                last_used = u.used_tokens as u64;
            }
            if let Some(mx) = u.max_tokens {
                if mx > 0 {
                    last_max = Some(mx as u64);
                }
            }
        }
    }
    let total_tokens = total_in.saturating_add(total_out);
    let (in_rate, out_rate) = approx_model_pricing(&proj.thread.model_selection.model);
    let uncached_in = total_in.saturating_sub(total_cached);
    let session_cost = (uncached_in as f64 / 1_000_000.0) * in_rate
        + (total_cached as f64 / 1_000_000.0) * (in_rate * 0.1)
        + (total_out as f64 / 1_000_000.0) * out_rate;

    details.session_tokens = total_tokens;
    details.session_cost_usd = session_cost;
    details.context_used = if last_used > 0 {
        last_used
    } else {
        total_tokens
    };
    if let Some(mx) = last_max {
        details.context_max = mx;
    }
}

fn approx_model_pricing(model: &str) -> (f64, f64) {
    let lower = model.to_ascii_lowercase();
    if lower.contains("opus") {
        (15.0, 75.0)
    } else if lower.contains("sonnet") {
        (3.0, 15.0)
    } else if lower.contains("haiku") {
        (0.8, 4.0)
    } else if lower.contains("codex") || lower.contains("gpt-5") {
        (2.5, 10.0)
    } else if lower.contains("mini") || lower.contains("flash") {
        (0.3, 1.2)
    } else if lower.contains("gemini") {
        (1.25, 10.0)
    } else {
        (2.0, 8.0)
    }
}

fn first_line_title(text: &str) -> String {
    let line = text.lines().next().unwrap_or("New thread").trim();
    if line.is_empty() {
        return "New thread".to_string();
    }
    line.chars().take(72).collect()
}

fn effort_to_str(effort: ReasoningEffort) -> &'static str {
    match effort {
        ReasoningEffort::Low => "low",
        ReasoningEffort::Medium => "medium",
        ReasoningEffort::High => "high",
        ReasoningEffort::Max => "max",
        ReasoningEffort::XHigh => "xhigh",
    }
}

fn permission_to_str(mode: PermissionMode) -> &'static str {
    match mode {
        PermissionMode::ApprovalRequired => RUNTIME_APPROVAL_REQUIRED,
        PermissionMode::AutoAcceptEdits => RUNTIME_AUTO_ACCEPT_EDITS,
        PermissionMode::Auto => RUNTIME_AUTO,
        PermissionMode::FullAccess => RUNTIME_FULL_ACCESS,
    }
}

fn interaction_to_str(mode: InteractionMode) -> &'static str {
    match mode {
        InteractionMode::Default => INTERACTION_DEFAULT,
        InteractionMode::Plan => INTERACTION_PLAN,
    }
}

fn parse_editor_kind(name: &str) -> EditorKind {
    match name.to_ascii_lowercase().as_str() {
        "cursor" => EditorKind::Cursor,
        "zed" => EditorKind::Zed,
        "windsurf" => EditorKind::Windsurf,
        "intellij" | "idea" => EditorKind::IntelliJ,
        "finder" | "explorer" | "file explorer" => EditorKind::Finder,
        "terminal" => EditorKind::Terminal,
        _ => EditorKind::VsCode,
    }
}

fn format_relative_time(dt: DateTime<Utc>) -> String {
    let secs = (Utc::now() - dt).num_seconds().max(0);
    if secs < 60 {
        "now".to_string()
    } else if secs < 3600 {
        format!("{}m", secs / 60)
    } else if secs < 86_400 {
        format!("{}h", secs / 3600)
    } else {
        format!("{}d", secs / 86_400)
    }
}

pub fn project_to_vm(
    p: &Project,
    scripts: &[crate::projects::ProjectScript],
    running_script_ids: &[String],
) -> ProjectVm {
    let mut hue: u16 = 210;
    for b in p.id.as_bytes() {
        hue = hue.wrapping_add(*b as u16 * 17) % 360;
    }
    let monogram = match monogram_from_title(&p.title) {
        ProjectIcon::Monogram { text, .. } => text,
        ProjectIcon::Emoji { emoji } => emoji,
        ProjectIcon::Lucide { name, .. } => name,
    };
    ProjectVm {
        id: p.id.clone(),
        name: p.title.clone(),
        path: p.workspace_root.clone(),
        monogram,
        color_hue: hue,
        default_branch: "main".to_string(),
        default_env_mode: match p.default_thread_env_mode {
            Some(ThreadEnvMode::Worktree) => WorkspaceEnvMode::NewWorktree,
            _ => WorkspaceEnvMode::Local,
        },
        pinned: p.pinned_at.is_some(),
        archived: p.archived_at.is_some(),
        expanded: true,
        environment_id: "local".to_string(),
        scripts: scripts
            .iter()
            .map(|s| ProjectScriptVm {
                id: s.id.clone(),
                name: s.name.clone(),
                command: s.command.clone(),
                run_on_worktree_create: s.run_on_worktree_create,
                running: running_script_ids.iter().any(|rid| rid == &s.id),
            })
            .collect(),
    }
}

pub fn projection_to_thread_vm(proj: &Projection, has_running_terminal: bool) -> ThreadVm {
    let t = &proj.thread;
    let has_pending_approval = proj
        .runtime_requests
        .iter()
        .any(|r| r.status == REQUEST_PENDING && r.kind != REQUEST_USER_INPUT);
    let has_pending_user_input = proj
        .runtime_requests
        .iter()
        .any(|r| r.status == REQUEST_PENDING && r.kind == REQUEST_USER_INPUT);
    let is_working = proj.active_run().is_some();
    let has_unseen_failure = proj
        .runs
        .last()
        .is_some_and(|r| r.status == RUN_FAILED)
        && t.unread;
    let has_plan_ready = proj.plans.iter().any(|p| p.status == "proposed");
    let has_unseen_completion = !is_working
        && !proj.runs.is_empty()
        && proj
            .runs
            .last()
            .is_some_and(|r| r.status == crate::orchestration::types::RUN_COMPLETED)
        && t.unread;

    let status = resolve_thread_status_pill(ThreadStatusInputs {
        has_pending_approval,
        has_pending_user_input,
        has_guest_request: false,
        is_offline_or_reconnecting: false,
        is_working,
        is_waiting_subagent: proj.subagents.iter().any(|s| s.status == "running"),
        has_unseen_failure,
        has_plan_ready,
        has_unseen_completion,
    })
    .unwrap_or(ThreadStatus::Idle);

    let snoozed_until = if t.snoozed_indefinitely {
        Some("indefinite".to_string())
    } else {
        t.snoozed_until.map(|dt| dt.to_rfc3339())
    };

    let pr_badge = t.linked_pull_requests.first().map(|pr| PrBadgeVm {
        number: pr.number as u32,
        title: pr.title.clone().unwrap_or_default(),
        state: match pr.state.as_deref() {
            Some("merged") => PrStateVm::Merged,
            Some("closed") => PrStateVm::Closed,
            _ if pr.is_draft => PrStateVm::Draft,
            _ => PrStateVm::Open,
        },
        checks_passed: true,
        stack_count: t.linked_pull_requests.len().min(u8::MAX as usize) as u8,
    });

    ThreadVm {
        id: t.id.clone(),
        project_id: if t.project_id.is_empty() {
            None
        } else {
            Some(t.project_id.clone())
        },
        parent_thread_id: t.lineage.parent_thread_id.clone(),
        title: t.title.clone(),
        provider_id: t.provider_instance_id.clone(),
        model_label: t.model_selection.model.clone(),
        branch: t.branch.clone(),
        worktree_path: t.worktree_path.clone(),
        environment_label: Some("Local".to_string()),
        relative_time: format_relative_time(proj.updated_at),
        elapsed_working: if is_working {
            Some("working".to_string())
        } else {
            None
        },
        unread: t.unread,
        pinned: t.pinned_at.is_some(),
        settled: t.settled_at.is_some(),
        archived: t.archived_at.is_some(),
        is_draft: proj.messages.is_empty() && proj.runs.is_empty(),
        is_subagent: t.lineage.relationship_to_parent.as_deref() == Some("subagent"),
        snoozed_until,
        has_running_terminal,
        pr_badge,
        status,
        search_snippet: None,
    }
}

pub fn projection_to_timeline(proj: &Projection) -> Vec<TimelineEntryVm> {
    let mut entries = Vec::new();
    for msg in &proj.messages {
        if msg.role == MESSAGE_USER {
            let mut chips = Vec::new();
            let mut images = Vec::new();
            for att in &msg.attachments {
                if att.attachment_type == "image" || att.mime_type.starts_with("image/") {
                    images.push(ImageAttachmentVm {
                        id: att.id.clone(),
                        filename: att.name.clone(),
                        path: att.path.clone(),
                        width: 0,
                        height: 0,
                    });
                } else {
                    chips.push(ContextChipVm {
                        kind: att.attachment_type.clone(),
                        label: att.name.clone(),
                    });
                }
            }
            entries.push(TimelineEntryVm::UserMessage(UserMessageVm {
                id: msg.id.clone(),
                text: msg.text.clone(),
                timestamp: format_relative_time(msg.created_at),
                chips,
                images,
                checkpoint_id: msg.run_id.as_ref().and_then(|rid| {
                    proj.runs
                        .iter()
                        .find(|r| &r.id == rid)
                        .and_then(|r| r.checkpoint_id.clone())
                }),
                automation_source: None,
            }));
        } else if msg.role == MESSAGE_ASSISTANT {
            entries.push(TimelineEntryVm::AssistantMessage(AssistantMessageVm {
                id: msg.id.clone(),
                markdown: msg.text.clone(),
                provider_label: proj.thread.provider_instance_id.clone(),
                model_label: proj.thread.model_selection.model.clone(),
                duration_label: String::new(),
                tokens_label: String::new(),
                timestamp: format_relative_time(msg.updated_at),
                streaming: msg.streaming,
            }));
        }
    }

    // Tool call / work log items grouped cleanly if present
    let tool_items: Vec<WorkLogItemVm> = proj
        .turn_items
        .iter()
        .filter(|i| {
            !matches!(
                i.item_type.as_str(),
                "user_message" | "assistant_message" | "run_interrupt_request"
            )
        })
        .map(|i| WorkLogItemVm {
            id: i.id.clone(),
            kind: match i.item_type.as_str() {
                "command_execution" | "shell" => ToolKind::Shell,
                "file_change" | "edit" => ToolKind::Edit,
                "file_read" => ToolKind::Read,
                "search" => ToolKind::Search,
                "web_search" => ToolKind::Web,
                "subagent" | "delegated_task" => ToolKind::Subagent,
                _ => ToolKind::Mcp,
            },
            summary: if i.title.is_empty() {
                i.item_type.clone()
            } else {
                i.title.clone()
            },
            status: match i.status.as_str() {
                "running" => WorkStatus::Running,
                "failed" => WorkStatus::Failed,
                "declined" | "cancelled" => WorkStatus::Declined,
                _ => WorkStatus::Succeeded,
            },
            duration_label: String::new(),
            command_or_path: None,
            output: if i.text.is_empty() {
                None
            } else {
                Some(i.text.clone())
            },
            has_diff: i.item_type == "file_change",
            expanded: false,
        })
        .collect();
    if !tool_items.is_empty() {
        entries.push(TimelineEntryVm::WorkLogGroup(WorkLogGroupVm {
            id: format!("worklog-{}", proj.thread.id),
            thinking_label: None,
            reasoning_text: None,
            reasoning_expanded: false,
            items: tool_items,
            collapsed: false,
        }));
    }

    // Pending approvals
    for req in proj
        .runtime_requests
        .iter()
        .filter(|r| r.status == REQUEST_PENDING && r.kind != REQUEST_USER_INPUT)
    {
        let linked_item = proj.turn_items.iter().find(|i| i.request_id == req.id);
        let title = linked_item
            .map(|i| i.title.clone())
            .filter(|s| !s.is_empty())
            .unwrap_or_else(|| format!("Approval required ({})", req.kind));
        let detail = linked_item
            .map(|i| i.text.clone())
            .filter(|s| !s.is_empty())
            .or_else(|| {
                linked_item
                    .and_then(|i| i.data.get("command").or_else(|| i.data.get("path")))
                    .and_then(|v| v.as_str())
                    .map(str::to_string)
            })
            .unwrap_or_else(|| req.kind.clone());
        entries.push(TimelineEntryVm::PendingApproval(ApprovalRequestVm {
            id: req.id.clone(),
            tool_kind: match req.kind.as_str() {
                "command" => ToolKind::Shell,
                "file-change" => ToolKind::Edit,
                "file-read" => ToolKind::Read,
                _ => ToolKind::Mcp,
            },
            title,
            command_or_path: detail.clone(),
            detail,
            options: vec![
                ApprovalOptionVm {
                    id: "accept".to_string(),
                    label: "Approve".to_string(),
                    primary: true,
                    destructive: false,
                },
                ApprovalOptionVm {
                    id: "accept_for_session".to_string(),
                    label: "Allow for session".to_string(),
                    primary: false,
                    destructive: false,
                },
                ApprovalOptionVm {
                    id: "decline".to_string(),
                    label: "Decline".to_string(),
                    primary: false,
                    destructive: true,
                },
            ],
            process_exited: req.response_capability.capability_type != "live",
        }));
    }

    // Proposed plans
    for plan in &proj.plans {
        let heading = plan
            .markdown
            .lines()
            .find_map(|l| l.trim().strip_prefix("# ").map(str::trim))
            .filter(|s| !s.is_empty())
            .map(str::to_string)
            .unwrap_or_else(|| "Proposed plan".to_string());
        entries.push(TimelineEntryVm::ProposedPlan(ProposedPlanVm {
            id: plan.id.clone(),
            title: heading,
            markdown: plan.markdown.clone(),
            expanded: true,
            implemented: plan.status == "implemented",
        }));
    }

    // Subagent cards
    for sub in &proj.subagents {
        entries.push(TimelineEntryVm::SubagentCard(SubagentNodeVm {
            thread_id: sub
                .child_thread_id
                .clone()
                .unwrap_or_else(|| sub.id.clone()),
            title: sub
                .title
                .clone()
                .unwrap_or_else(|| first_line_title(&sub.prompt)),
            provider_id: sub.provider_instance_id.clone(),
            model_label: sub.model.clone().unwrap_or_default(),
            status: match sub.status.as_str() {
                "running" => ThreadStatus::Working,
                "failed" => ThreadStatus::Failed,
                "completed" => ThreadStatus::Completed,
                _ => ThreadStatus::Waiting,
            },
            elapsed_label: format_relative_time(sub.updated_at),
        }));
    }

    entries
}

pub fn projection_to_queued(proj: &Projection) -> Vec<QueuedRunVm> {
    proj.runs
        .iter()
        .filter(|r| r.status == RUN_QUEUED)
        .map(|r| {
            let msg = proj.messages.iter().find(|m| m.id == r.user_message_id);
            QueuedRunVm {
                id: r.id.clone(),
                text: msg.map(|m| m.text.clone()).unwrap_or_default(),
                attachments_count: msg.map(|m| m.attachments.len()).unwrap_or(0),
                created_at: format_relative_time(r.requested_at),
            }
        })
        .collect()
}

pub fn projection_to_pending_input(proj: &Projection) -> Option<PendingUserInputVm> {
    let req = proj
        .runtime_requests
        .iter()
        .find(|r| r.status == REQUEST_PENDING && r.kind == REQUEST_USER_INPUT)?;
    let raw_questions: Vec<UserInputQuestion> = proj
        .turn_items
        .iter()
        .find(|i| i.request_id == req.id)
        .and_then(|i| i.data.get("questions"))
        .and_then(|v| serde_json::from_value::<Vec<UserInputQuestion>>(v.clone()).ok())
        .or_else(|| {
            proj.plans
                .iter()
                .find(|p| p.node_id == req.node_id && !p.questions.is_empty())
                .map(|p| p.questions.clone())
        })
        .unwrap_or_default();
    let questions = raw_questions
        .iter()
        .map(|q| UserInputQuestionVm {
            id: q.id.clone(),
            prompt_markdown: q.question.clone(),
            multi_select: false,
            options: q
                .options
                .iter()
                .map(|o| UserInputOptionVm {
                    id: o.label.clone(),
                    label: o.label.clone(),
                    description: if o.description.is_empty() {
                        None
                    } else {
                        Some(o.description.clone())
                    },
                    selected: false,
                })
                .collect(),
            custom_answer: String::new(),
        })
        .collect();
    Some(PendingUserInputVm {
        request_id: req.id.clone(),
        active_index: 0,
        questions,
    })
}

fn usage_period_to_filter(period: UsagePeriod) -> UsagePeriodFilter {
    match period {
        UsagePeriod::Day => UsagePeriodFilter::Hours24,
        UsagePeriod::Week => UsagePeriodFilter::Days7,
        UsagePeriod::Month => UsagePeriodFilter::Days30,
        UsagePeriod::Quarter => UsagePeriodFilter::Days90,
    }
}

pub fn provider_snapshot_to_vm(snap: &ProviderSnapshot, settings: &Settings) -> ProviderVm {
    let cfg_override = settings.provider_configs.get(&snap.instance_id);
    let enabled = snap.enabled
        && !settings
            .disabled_providers
            .iter()
            .any(|id| id == &snap.instance_id)
        && cfg_override.map(|c| c.enabled).unwrap_or(true);

    let status = if !enabled || snap.state == ProviderHealthState::Disabled {
        ProviderHealthStatus::Disabled
    } else if !snap.installed {
        ProviderHealthStatus::NotInstalled
    } else {
        match snap.state {
            ProviderHealthState::Ready => ProviderHealthStatus::Ready,
            ProviderHealthState::Warning => ProviderHealthStatus::Warning,
            ProviderHealthState::Error => ProviderHealthStatus::Error,
            ProviderHealthState::Disabled => ProviderHealthStatus::Disabled,
        }
    };
    let auth_label = snap
        .auth
        .label
        .clone()
        .or_else(|| snap.status_message.clone())
        .unwrap_or_else(|| match snap.auth.status {
            crate::providers::ProviderAuthStatus::Authenticated => "Authenticated".to_string(),
            crate::providers::ProviderAuthStatus::Unauthenticated => "Not signed in".to_string(),
            crate::providers::ProviderAuthStatus::Unknown => "Unknown".to_string(),
        });
    let auth_detail = snap
        .status_message
        .clone()
        .or_else(|| snap.auth.method.clone())
        .unwrap_or_default();

    let hidden_models: &[String] = cfg_override
        .map(|c| c.hidden_models.as_slice())
        .unwrap_or(&[]);

    let mut models: Vec<ModelVm> = if !enabled || !snap.installed {
        Vec::new()
    } else {
        snap.models
            .iter()
            .map(|m| {
                let model_enabled = !hidden_models.iter().any(|h| h == &m.slug);
                let supports_fast = m.capabilities.supports_fast || m.capabilities.supports_fast_mode;
                ModelVm {
                    id: m.slug.clone(),
                    label: m.name.clone(),
                    short_label: m.short_name.clone().unwrap_or_else(|| m.name.clone()),
                    provider_id: snap.instance_id.clone(),
                    favorite: settings
                        .model_favorites
                        .iter()
                        .any(|f| f.provider == snap.instance_id && f.model == m.slug),
                    visible: model_enabled,
                    capabilities: ModelCapabilitiesVm {
                        supports_effort: !m.capabilities.reasoning_efforts.is_empty(),
                        supports_fast,
                        supports_vision: m.capabilities.supports_images,
                        context_window: m.capabilities.context_window.unwrap_or(200_000),
                        reasoning_efforts: m.capabilities.reasoning_efforts.clone(),
                        default_effort: m.capabilities.default_effort.clone(),
                    },
                    reasoning_efforts: m.capabilities.reasoning_efforts.clone(),
                    default_effort: m.capabilities.default_effort.clone(),
                    supports_fast,
                    sub_provider: m.sub_provider.clone(),
                    is_default: m.is_default,
                    is_legacy: m.is_legacy,
                    enabled: model_enabled,
                }
            })
            .collect()
    };

    // Append user-added custom models from settings.extra["customModels"][instance_id].
    if enabled && snap.installed {
        if let Some(arr) = settings
            .extra
            .get("customModels")
            .and_then(|v| v.get(&snap.instance_id))
            .and_then(Value::as_array)
        {
            for item in arr {
                let Some(slug) = item.get("slug").and_then(Value::as_str) else {
                    continue;
                };
                if models.iter().any(|m| m.id == slug) {
                    continue;
                }
                let display = item
                    .get("displayName")
                    .and_then(Value::as_str)
                    .unwrap_or(slug);
                let model_enabled = !hidden_models.iter().any(|h| h == slug);
                models.push(ModelVm {
                    id: slug.to_string(),
                    label: display.to_string(),
                    short_label: display.to_string(),
                    provider_id: snap.instance_id.clone(),
                    favorite: settings
                        .model_favorites
                        .iter()
                        .any(|f| f.provider == snap.instance_id && f.model == slug),
                    visible: model_enabled,
                    capabilities: ModelCapabilitiesVm::default(),
                    enabled: model_enabled,
                    ..Default::default()
                });
            }
        }
    }

    let default_model = models
        .iter()
        .find(|m| m.is_default && m.enabled)
        .or_else(|| models.iter().find(|m| m.enabled))
        .map(|m| m.id.clone());

    let binary_path = cfg_override
        .and_then(|c| c.binary_path.clone())
        .or_else(|| snap.binary_path.clone())
        .unwrap_or_default();
    let launch_args = cfg_override
        .map(|c| c.extra_args.join(" "))
        .unwrap_or_default();
    let env_vars = cfg_override
        .map(|c| {
            c.env
                .iter()
                .map(|(k, v)| (k.clone(), v.clone()))
                .collect::<Vec<_>>()
        })
        .unwrap_or_default();
    let provider_paths = settings
        .extra
        .get("providerPaths")
        .and_then(|v| v.get(&snap.instance_id));
    let home_dir = provider_paths
        .and_then(|p| p.get("homeDir"))
        .and_then(Value::as_str)
        .unwrap_or_default()
        .to_string();
    let shadow_home = provider_paths
        .and_then(|p| p.get("shadowHome"))
        .and_then(Value::as_str)
        .unwrap_or_default()
        .to_string();

    ProviderVm {
        id: snap.instance_id.clone(),
        name: snap.display_name.clone(),
        kind: snap.kind.as_instance_id().to_string(),
        status,
        binary_path,
        home_dir,
        shadow_home,
        launch_args,
        env_vars,
        last_checked: format_relative_time(snap.checked_at),
        version: snap.version.clone(),
        auth_label,
        auth_detail,
        installed: snap.installed,
        enabled,
        default_model,
        models,
    }
}

/// Computes a full [`UsageVm`] from `ProviderUsageSnapshot`s (which already combine orchestration
/// turns, real local provider session transcripts, and live provider rate limits).
pub fn compute_usage_vm(
    _orchestrator: &Orchestrator,
    snaps: &[ProviderUsageSnapshot],
    metric: UsageMetric,
    period: UsagePeriod,
    env_filter: Option<String>,
    provider_filter: Option<String>,
) -> UsageVm {
    let mut vm = usage_to_vm(snaps);
    vm.metric = metric;
    vm.period = period;
    vm.env_filter = env_filter;
    vm.provider_filter = provider_filter;
    vm
}

pub fn usage_to_vm(snaps: &[ProviderUsageSnapshot]) -> UsageVm {
    let total_cost_usd: f64 = snaps.iter().map(|s| s.estimated_cost_usd).sum();
    let total_input_tokens: u64 = snaps.iter().map(|s| s.total_input_tokens).sum();
    let cache_read_tokens: u64 = snaps.iter().map(|s| s.cached_input_tokens).sum();
    let cache_write_tokens: u64 = snaps.iter().map(|s| s.cache_creation_tokens).sum();
    let output_tokens: u64 = snaps.iter().map(|s| s.total_output_tokens).sum();
    let uncached_input_tokens = total_input_tokens
        .saturating_sub(cache_read_tokens)
        .saturating_sub(cache_write_tokens);
    let total_tokens = total_input_tokens.saturating_add(output_tokens);
    let total_sessions: u32 = snaps.iter().map(|s| s.session_count).sum();

    let mut input_cost_usd = 0.0f64;
    let mut cache_read_cost_usd = 0.0f64;
    let mut cache_write_cost_usd = 0.0f64;
    let mut output_cost_usd = 0.0f64;
    let mut cache_savings_usd = 0.0f64;

    let mut model_rows = Vec::new();
    #[derive(Default)]
    struct DayAcc {
        cost_usd: f64,
        tokens: u64,
        claude_cost_usd: f64,
        codex_cost_usd: f64,
    }
    let mut daily_map: BTreeMap<String, DayAcc> = BTreeMap::new();

    for s in snaps {
        let is_claude = s.instance_id.to_ascii_lowercase().contains("claude");
        let is_codex = s.instance_id.to_ascii_lowercase().contains("codex");
        for m in &s.models {
            let (in_rate, out_rate) = approx_model_pricing(&m.model);
            let m_uncached = m
                .input_tokens
                .saturating_sub(m.cached_input_tokens)
                .saturating_sub(m.cache_creation_tokens);
            let c_in = (m_uncached as f64 / 1_000_000.0) * in_rate;
            let c_read = (m.cached_input_tokens as f64 / 1_000_000.0) * (in_rate * 0.1);
            let c_write = (m.cache_creation_tokens as f64 / 1_000_000.0) * (in_rate * 1.25);
            let c_out = (m.output_tokens as f64 / 1_000_000.0) * out_rate;
            let est_sum = c_in + c_read + c_write + c_out;
            let scale = if est_sum > 0.0 && m.estimated_cost_usd > 0.0 {
                m.estimated_cost_usd / est_sum
            } else {
                1.0
            };
            input_cost_usd += c_in * scale;
            cache_read_cost_usd += c_read * scale;
            cache_write_cost_usd += c_write * scale;
            output_cost_usd += c_out * scale;
            cache_savings_usd +=
                (m.cached_input_tokens as f64 / 1_000_000.0) * (in_rate * 0.9) * scale;

            model_rows.push(UsageModelRowVm {
                provider_id: s.instance_id.clone(),
                model_label: m.model.clone(),
                input_tokens: m.input_tokens,
                output_tokens: m.output_tokens,
                cached_tokens: m.cached_input_tokens,
                cost_usd: m.estimated_cost_usd,
            });
        }
        for d in &s.daily {
            let acc = daily_map.entry(d.date.clone()).or_default();
            acc.cost_usd += d.estimated_cost_usd;
            acc.tokens = acc
                .tokens
                .saturating_add(d.input_tokens.saturating_add(d.output_tokens));
            if is_claude {
                acc.claude_cost_usd += d.estimated_cost_usd;
            } else if is_codex {
                acc.codex_cost_usd += d.estimated_cost_usd;
            }
        }
    }

    model_rows.sort_by(|a, b| {
        b.cost_usd
            .partial_cmp(&a.cost_usd)
            .unwrap_or(std::cmp::Ordering::Equal)
    });

    let daily_points: Vec<UsageDailyPointVm> = daily_map
        .into_iter()
        .map(|(label, acc)| UsageDailyPointVm {
            label,
            cost_usd: acc.cost_usd,
            tokens: acc.tokens,
            claude_cost_usd: acc.claude_cost_usd,
            codex_cost_usd: acc.codex_cost_usd,
        })
        .collect();

    let provider_shares = snaps
        .iter()
        .map(|s| {
            let tokens = s.total_input_tokens.saturating_add(s.total_output_tokens);
            let share_pct = if total_cost_usd > 0.0 {
                ((s.estimated_cost_usd / total_cost_usd) * 100.0) as f32
            } else if total_tokens > 0 {
                ((tokens as f64 / total_tokens as f64) * 100.0) as f32
            } else {
                0.0
            };
            UsageProviderShareVm {
                provider_id: s.instance_id.clone(),
                label: s.kind.display_name().to_string(),
                cost_usd: s.estimated_cost_usd,
                tokens,
                share_pct,
                sessions: s.session_count,
            }
        })
        .collect();

    let limits = snaps
        .iter()
        .flat_map(|s| {
            s.windows.iter().map(|w| UsageLimitVm {
                provider_label: s.kind.display_name().to_string(),
                window_label: w.label.clone(),
                used_pct: w.used_percent,
                resets_in: w
                    .resets_at
                    .map(format_relative_time)
                    .unwrap_or_else(|| "—".to_string()),
            })
        })
        .collect();

    let cached_pct = if total_input_tokens > 0 {
        ((cache_read_tokens as f64 / total_input_tokens as f64) * 100.0) as f32
    } else {
        0.0
    };

    UsageVm {
        total_cost_usd,
        total_sessions,
        total_tokens,
        input_tokens: uncached_input_tokens,
        cache_read_tokens,
        cache_write_tokens,
        output_tokens,
        cached_input_tokens: cache_read_tokens,
        uncached_input_tokens,
        input_cost_usd,
        cache_read_cost_usd,
        cache_write_cost_usd,
        output_cost_usd,
        cache_savings_usd,
        cached_pct,
        provider_shares,
        daily_points,
        model_rows,
        limits,
        ..Default::default()
    }
}

fn pr_summary_to_badge_vm(pr: &PullRequestSummary) -> PrBadgeVm {
    let state = match pr.state.as_str() {
        "merged" => PrStateVm::Merged,
        "closed" => PrStateVm::Closed,
        _ if pr.is_draft => PrStateVm::Draft,
        _ => PrStateVm::Open,
    };
    PrBadgeVm {
        number: pr.number as u32,
        title: pr.title.clone(),
        state,
        checks_passed: pr.checks_status.as_deref() != Some("failing"),
        stack_count: 1,
    }
}

fn pr_summary_to_item_vm(pr: &PullRequestSummary) -> PullRequestItemVm {
    let state = match pr.state.as_str() {
        "merged" => PrStateVm::Merged,
        "closed" => PrStateVm::Closed,
        _ if pr.is_draft => PrStateVm::Draft,
        _ => PrStateVm::Open,
    };
    PullRequestItemVm {
        number: pr.number as u32,
        title: pr.title.clone(),
        author: String::new(),
        branch: pr.head_branch.clone(),
        state,
        checks_passed: pr.checks_status.as_deref() != Some("failing"),
        url: if pr.url.is_empty() {
            None
        } else {
            Some(pr.url.clone())
        },
        updated_at: "now".to_string(),
    }
}

fn issue_summary_to_item_vm(issue: &IssueSummary) -> IssueItemVm {
    IssueItemVm {
        number: issue.number as u32,
        title: issue.title.clone(),
        author: issue.author.clone().unwrap_or_default(),
        labels: issue.labels.clone(),
        open: issue.state != "closed",
        url: if issue.url.is_empty() {
            None
        } else {
            Some(issue.url.clone())
        },
        updated_at: "now".to_string(),
    }
}

pub fn diff_preview_to_vms(
    structured: &StructuredDiffPreview,
    status: Option<&VcsStatus>,
) -> Vec<DiffFileVm> {
    structured
        .parsed_files
        .iter()
        .map(|f| {
            let mut vm = diff_file_to_vm(f);
            if let Some(st) = status {
                if let Some(entry) = st.files.iter().find(|sf| sf.path == f.path) {
                    vm.staged = entry.staged;
                }
            }
            vm
        })
        .collect()
}

fn diff_file_to_vm(f: &DiffFile) -> DiffFileVm {
    let status = match f.change_type {
        DiffChangeType::New => DiffFileStatus::Added,
        DiffChangeType::Deleted => DiffFileStatus::Deleted,
        DiffChangeType::RenamePure | DiffChangeType::RenameChanged => DiffFileStatus::Renamed,
        DiffChangeType::Change => DiffFileStatus::Modified,
    };
    let lower = f.path.to_ascii_lowercase();
    let is_test_file = lower.contains("test") || lower.contains("spec");
    let hunks = f
        .hunks
        .iter()
        .map(|h| DiffHunkVm {
            header: h.header.clone(),
            lines: h
                .lines
                .iter()
                .map(|l| DiffLineVm {
                    kind: match l.kind {
                        GitDiffLineKind::Context => DiffLineKind::Context,
                        GitDiffLineKind::Addition => DiffLineKind::Added,
                        GitDiffLineKind::Deletion => DiffLineKind::Removed,
                        GitDiffLineKind::Meta => DiffLineKind::HunkHeader,
                    },
                    old_line: l.old_line,
                    new_line: l.new_line,
                    text: l.content.clone(),
                })
                .collect(),
        })
        .collect();

    DiffFileVm {
        path: f.path.clone(),
        old_path: f.previous_path.clone(),
        status,
        additions: f.additions,
        deletions: f.deletions,
        staged: false,
        collapsed: false,
        is_test_file,
        raw_patch: String::new(),
        hunks,
    }
}

pub fn entries_to_file_nodes(entries: &[WorkspaceEntry], depth: u16) -> Vec<FileNodeVm> {
    entries
        .iter()
        .map(|e| FileNodeVm {
            path: e.path.clone(),
            name: e.name.clone(),
            depth,
            is_dir: e.kind == EntryKind::Directory,
            expanded: false,
            ignored: e.ignored,
            git_status: None,
        })
        .collect()
}

pub fn file_read_to_preview_vm(
    read: &FileReadResult,
    highlight_line: Option<u32>,
) -> FilePreviewVm {
    let kind = match read.preview_kind {
        WsPreviewKind::Text => FilePreviewKind::Code,
        WsPreviewKind::Markdown => FilePreviewKind::Markdown,
        WsPreviewKind::Image => FilePreviewKind::Image,
        WsPreviewKind::Binary => FilePreviewKind::Binary,
    };
    FilePreviewVm {
        path: read.path.clone(),
        language: read.language().map(str::to_string),
        kind,
        content: read.text.clone().unwrap_or_default(),
        highlight_line,
        render_markdown_preview: kind == FilePreviewKind::Markdown,
        size_bytes: read.size_bytes,
    }
}

pub fn screen_to_grid_vm(snap: &TerminalScreenSnapshot) -> TerminalGridVm {
    let lines = snap
        .lines
        .iter()
        .map(|row| {
            row.iter()
                .map(|c| TerminalCellVm {
                    ch: c.ch,
                    fg: match c.fg {
                        TermColor::Default => TerminalColorVm::Default,
                        TermColor::Indexed(i) => TerminalColorVm::Ansi(i),
                        TermColor::Rgb(r, g, b) => TerminalColorVm::Rgb(r, g, b),
                    },
                    bg: match c.bg {
                        TermColor::Default => TerminalColorVm::Default,
                        TermColor::Indexed(i) => TerminalColorVm::Ansi(i),
                        TermColor::Rgb(r, g, b) => TerminalColorVm::Rgb(r, g, b),
                    },
                    bold: c.bold,
                    italic: c.italic,
                    underline: c.underline,
                    inverse: c.inverse,
                })
                .collect()
        })
        .collect();
    TerminalGridVm {
        rows: snap.rows,
        cols: snap.cols,
        cursor_row: snap.cursor_row,
        cursor_col: snap.cursor_col,
        cursor_visible: snap.cursor_visible,
        lines,
    }
}

fn empty_terminal_grid(rows: u16, cols: u16) -> TerminalGridVm {
    TerminalGridVm {
        rows,
        cols,
        cursor_row: 0,
        cursor_col: 0,
        cursor_visible: true,
        lines: Vec::new(),
    }
}

fn status_for_path(status: &VcsStatus, path: &str) -> Option<DiffFileStatus> {
    status.files.iter().find(|f| f.path == path).map(|f| match f.status {
        FileGitStatus::Added => DiffFileStatus::Added,
        FileGitStatus::Deleted => DiffFileStatus::Deleted,
        FileGitStatus::Renamed => DiffFileStatus::Renamed,
        FileGitStatus::Untracked => DiffFileStatus::Untracked,
        FileGitStatus::Modified | FileGitStatus::Conflicted => DiffFileStatus::Modified,
    })
}

fn apply_vcs_status_to_state(state: &mut UiState, status: &VcsStatus) {
    if let Some(ref branch) = status.branch {
        state.composer.branch = branch.clone();
        state.thread_details.branch = branch.clone();
    }
    if let Some(ref pr) = status.pr {
        let badge = pr_summary_to_badge_vm(pr);
        if !state
            .thread_details
            .linked_prs
            .iter()
            .any(|p| p.number == badge.number)
        {
            state.thread_details.linked_prs.insert(0, badge);
        }
    }
    state.thread_details.git_changed_files = status.files.len() as u32;
    state.thread_details.git_additions = status.total_insertions;
    state.thread_details.git_deletions = status.total_deletions;
    state.thread_details.git_ahead = status.ahead_count;
    state.thread_details.git_behind = status.behind_count;
    for node in &mut state.file_tree {
        node.git_status = status_for_path(status, &node.path);
    }
}

fn apply_host_metrics_to_details(
    details: &mut ThreadDetailsVm,
    metrics: &crate::app::metrics::HostResourceMetrics,
) {
    details.cpu_pct = metrics.cpu_percent;
    details.ram_used_gb = metrics.memory_used_gb();
    details.ram_total_gb = metrics.memory_total_gb();
    details.disk_free_gb = metrics.disk_free_gb();
    details.host_pressure = metrics.pressure_warning.clone();
}

pub fn settings_to_vm(
    s: &Settings,
    keybindings: &[(
        crate::config::ParsedShortcut,
        String,
        Option<crate::config::WhenExpr>,
    )],
) -> SettingsVm {
    let theme_preset = match s.theme {
        ThemeId::Stock => ThemePreset::Stock,
        ThemeId::T3Chat => ThemePreset::T3Chat,
        ThemeId::Grove => ThemePreset::Grove,
        ThemeId::Ocean => ThemePreset::Ocean,
        ThemeId::Ember => ThemePreset::Ember,
        ThemeId::Iris => ThemePreset::Iris,
    };
    let appearance = match s.appearance {
        CfgAppearance::System => AppearanceMode::System,
        CfgAppearance::Dark => AppearanceMode::Dark,
        CfgAppearance::Light => AppearanceMode::Light,
    };
    let chat_width = match s.chat_width {
        CfgChatWidth::Comfortable => ChatWidth::Comfortable,
        CfgChatWidth::Wide => ChatWidth::Wide,
        CfgChatWidth::Full => ChatWidth::Full,
    };
    let diff_layout = match s.diff_layout {
        CfgDiffLayout::Stacked => DiffLayoutMode::Stacked,
        CfgDiffLayout::Split => DiffLayoutMode::Split,
    };
    let diff_color_scheme = match s.diff_color_scheme {
        CfgDiffColorScheme::RedGreen => DiffColorScheme::RedGreen,
        CfgDiffColorScheme::BlueOrange => DiffColorScheme::BlueOrange,
    };
    let tool_visibility = match s.tool_call_visibility {
        CfgToolVisibility::ShowAll => ToolCallVisibility::ShowAll,
        CfgToolVisibility::HideSuccessful => ToolCallVisibility::HideSuccessful,
        CfgToolVisibility::HideAll => ToolCallVisibility::HideAll,
        CfgToolVisibility::Zen => ToolCallVisibility::Zen,
    };
    let send_shortcut = match s.send_shortcut {
        CfgSendShortcut::Enter => SendShortcut::Enter,
        CfgSendShortcut::ModEnter => SendShortcut::ModEnter,
        CfgSendShortcut::ModEnterMultiline => SendShortcut::ModEnterMultiline,
    };
    let follow_up_behavior = match s.follow_up_behavior {
        CfgFollowUp::Queue => FollowUpBehavior::Queue,
        CfgFollowUp::Steer => FollowUpBehavior::Steer,
    };
    let effort_display = match s.effort_display {
        CfgEffortDisplay::Label => EffortDisplay::Label,
        CfgEffortDisplay::Bars => EffortDisplay::Bars,
    };
    let timestamp_format = match s.timestamp_format {
        CfgTimestampFormat::Locale => TimestampFormat::Locale,
        CfgTimestampFormat::TwelveHour => TimestampFormat::H12,
        CfgTimestampFormat::TwentyFourHour => TimestampFormat::H24,
    };
    let sidebar_mode = match s.sidebar_view_mode {
        SidebarViewMode::Inbox => SidebarMode::Inbox,
        SidebarViewMode::Folders => SidebarMode::ProjectFolders,
    };
    let kb_rows = keybindings
        .iter()
        .map(|(sc, cmd, _when)| KeybindingRowVm {
            command: cmd.clone(),
            label: cmd.clone(),
            chord: format_shortcut(sc),
            when_clause: None,
            customized: false,
        })
        .collect();

    let extra_bool = |key: &str, default: bool| -> bool {
        s.extra
            .get(key)
            .and_then(Value::as_bool)
            .unwrap_or(default)
    };
    let extra_str = |key: &str| -> String {
        s.extra
            .get(key)
            .and_then(Value::as_str)
            .unwrap_or_default()
            .to_string()
    };
    let default_runtime_mode = match s.default_runtime_mode.as_str() {
        "auto-accept-edits" => PermissionMode::AutoAcceptEdits,
        "auto" => PermissionMode::Auto,
        "full-access" => PermissionMode::FullAccess,
        _ => PermissionMode::ApprovalRequired,
    };
    let default_thread_env_mode = match s.default_thread_env_mode.as_str() {
        "worktree" | "new-worktree" => WorkspaceEnvMode::NewWorktree,
        _ => WorkspaceEnvMode::Local,
    };
    let sidebar_grouping = match s.sidebar_grouping {
        SidebarGroupingMode::Repository => "repository".to_string(),
        SidebarGroupingMode::RepositoryPath => "repository_path".to_string(),
        SidebarGroupingMode::Separate => "separate".to_string(),
    };

    SettingsVm {
        appearance,
        theme_preset,
        contrast_pct: s.contrast as u16,
        glass_opacity_pct: s.glass_opacity as u16,
        chat_width,
        typography: TypographyConfig {
            interface_px: s.interface_font_size as f32,
            prompt_px: s.prompt_font_size as f32,
            code_px: s.code_font_size as f32,
            terminal_px: s.terminal_font_size as f32,
            ..Default::default()
        },
        send_shortcut,
        follow_up_behavior,
        tool_visibility,
        effort_display,
        timestamp_format,
        sidebar_mode,
        auto_settle_days: s.auto_settle_after_days,
        default_editor: s.favorite_editor.clone(),
        diff_layout,
        diff_color_scheme,
        default_runtime_mode,
        default_thread_env_mode,
        sidebar_grouping,
        diff_hide_whitespace: extra_bool("diffHideWhitespace", false),
        diff_default_expanded: extra_bool("diffDefaultExpanded", true),
        open_prs_in_app: extra_bool("openPrsInApp", true),
        notifications_enabled: extra_bool("notificationsEnabled", true),
        confirm_delete_thread: extra_bool("confirmDeleteThread", true),
        confirm_discard_changes: extra_bool("confirmDiscardChanges", true),
        font_smoothing: s.font_smoothing,
        font_family: s.font_family.clone().unwrap_or_default(),
        mono_font_family: s.mono_font_family.clone().unwrap_or_default(),
        keep_awake: extra_bool("keepAwake", false),
        worktree_base_dir: extra_str("worktreeBaseDir"),
        auto_cleanup_worktrees: extra_bool("autoCleanupWorktrees", false),
        voice_enabled: extra_bool("voiceEnabled", false),
        snapshots_enabled: extra_bool("snapshotsEnabled", true),
        browser_preview_enabled: extra_bool("browserPreviewEnabled", true),
        labs_multi_model: extra_bool("labsMultiModel", false),
        diff_hide_test_files: s.diff_hide_test_files,
        diff_wrap_lines: s.diff_wrap_lines,
        keybindings: kb_rows,
        ..Default::default()
    }
}

fn format_shortcut(sc: &crate::config::ParsedShortcut) -> String {
    let mut parts = Vec::new();
    if sc.mod_key {
        parts.push("Mod".to_string());
    }
    if sc.ctrl {
        parts.push("Ctrl".to_string());
    }
    if sc.alt {
        parts.push("Alt".to_string());
    }
    if sc.shift {
        parts.push("Shift".to_string());
    }
    if sc.meta {
        parts.push("Meta".to_string());
    }
    parts.push(sc.key.to_ascii_uppercase());
    parts.join("+")
}

pub fn apply_settings_vm_to_settings(vm: &SettingsVm, s: &mut Settings) {
    s.theme = match vm.theme_preset {
        ThemePreset::Stock => ThemeId::Stock,
        ThemePreset::T3Chat => ThemeId::T3Chat,
        ThemePreset::Grove => ThemeId::Grove,
        ThemePreset::Ocean => ThemeId::Ocean,
        ThemePreset::Ember => ThemeId::Ember,
        ThemePreset::Iris => ThemeId::Iris,
    };
    s.appearance = match vm.appearance {
        AppearanceMode::System => CfgAppearance::System,
        AppearanceMode::Dark => CfgAppearance::Dark,
        AppearanceMode::Light => CfgAppearance::Light,
    };
    s.contrast = vm.contrast_pct.clamp(50, 200) as u8;
    s.glass_opacity = vm.glass_opacity_pct.clamp(40, 100) as u8;
    s.interface_font_size = vm.typography.interface_px.round().clamp(12.0, 20.0) as u8;
    s.prompt_font_size = vm.typography.prompt_px.round().clamp(12.0, 20.0) as u8;
    s.code_font_size = vm.typography.code_px.round().clamp(10.0, 18.0) as u8;
    s.terminal_font_size = vm.typography.terminal_px.round().clamp(8.0, 20.0) as u8;
    s.chat_width = match vm.chat_width {
        ChatWidth::Comfortable => CfgChatWidth::Comfortable,
        ChatWidth::Wide => CfgChatWidth::Wide,
        ChatWidth::Full => CfgChatWidth::Full,
    };
    s.diff_layout = match vm.diff_layout {
        DiffLayoutMode::Stacked => CfgDiffLayout::Stacked,
        DiffLayoutMode::Split => CfgDiffLayout::Split,
    };
    s.diff_color_scheme = match vm.diff_color_scheme {
        DiffColorScheme::RedGreen => CfgDiffColorScheme::RedGreen,
        DiffColorScheme::BlueOrange => CfgDiffColorScheme::BlueOrange,
    };
    s.diff_hide_test_files = vm.diff_hide_test_files;
    s.diff_wrap_lines = vm.diff_wrap_lines;
    s.tool_call_visibility = match vm.tool_visibility {
        ToolCallVisibility::ShowAll => CfgToolVisibility::ShowAll,
        ToolCallVisibility::HideSuccessful => CfgToolVisibility::HideSuccessful,
        ToolCallVisibility::HideAll => CfgToolVisibility::HideAll,
        ToolCallVisibility::Zen => CfgToolVisibility::Zen,
    };
    s.send_shortcut = match vm.send_shortcut {
        SendShortcut::Enter => CfgSendShortcut::Enter,
        SendShortcut::ModEnter => CfgSendShortcut::ModEnter,
        SendShortcut::ModEnterMultiline => CfgSendShortcut::ModEnterMultiline,
    };
    s.follow_up_behavior = match vm.follow_up_behavior {
        FollowUpBehavior::Queue => CfgFollowUp::Queue,
        FollowUpBehavior::Steer => CfgFollowUp::Steer,
    };
    s.effort_display = match vm.effort_display {
        EffortDisplay::Label => CfgEffortDisplay::Label,
        EffortDisplay::Bars => CfgEffortDisplay::Bars,
    };
    s.timestamp_format = match vm.timestamp_format {
        TimestampFormat::Locale => CfgTimestampFormat::Locale,
        TimestampFormat::H12 => CfgTimestampFormat::TwelveHour,
        TimestampFormat::H24 => CfgTimestampFormat::TwentyFourHour,
    };
    s.sidebar_view_mode = match vm.sidebar_mode {
        SidebarMode::Inbox => SidebarViewMode::Inbox,
        SidebarMode::ProjectFolders => SidebarViewMode::Folders,
    };
    s.sidebar_grouping = match vm.sidebar_grouping.as_str() {
        "repository_path" => SidebarGroupingMode::RepositoryPath,
        "separate" => SidebarGroupingMode::Separate,
        _ => SidebarGroupingMode::Repository,
    };
    s.default_runtime_mode = match vm.default_runtime_mode {
        PermissionMode::ApprovalRequired => "approval-required".to_string(),
        PermissionMode::AutoAcceptEdits => "auto-accept-edits".to_string(),
        PermissionMode::Auto => "auto".to_string(),
        PermissionMode::FullAccess => "full-access".to_string(),
    };
    s.default_thread_env_mode = match vm.default_thread_env_mode {
        WorkspaceEnvMode::Local => "local".to_string(),
        WorkspaceEnvMode::NewWorktree | WorkspaceEnvMode::PreviousWorktree => {
            "worktree".to_string()
        }
    };
    s.auto_settle_after_days = vm.auto_settle_days;
    s.favorite_editor = vm.default_editor.clone();
    s.font_smoothing = vm.font_smoothing;
    s.font_family = if vm.font_family.trim().is_empty() {
        None
    } else {
        Some(vm.font_family.trim().to_string())
    };
    s.mono_font_family = if vm.mono_font_family.trim().is_empty() {
        None
    } else {
        Some(vm.mono_font_family.trim().to_string())
    };

    s.extra.insert(
        "diffHideWhitespace".to_string(),
        Value::Bool(vm.diff_hide_whitespace),
    );
    s.extra.insert(
        "diffDefaultExpanded".to_string(),
        Value::Bool(vm.diff_default_expanded),
    );
    s.extra.insert(
        "openPrsInApp".to_string(),
        Value::Bool(vm.open_prs_in_app),
    );
    s.extra.insert(
        "notificationsEnabled".to_string(),
        Value::Bool(vm.notifications_enabled),
    );
    s.extra.insert(
        "confirmDeleteThread".to_string(),
        Value::Bool(vm.confirm_delete_thread),
    );
    s.extra.insert(
        "confirmDiscardChanges".to_string(),
        Value::Bool(vm.confirm_discard_changes),
    );
    s.extra
        .insert("keepAwake".to_string(), Value::Bool(vm.keep_awake));
    s.extra.insert(
        "worktreeBaseDir".to_string(),
        Value::String(vm.worktree_base_dir.clone()),
    );
    s.extra.insert(
        "autoCleanupWorktrees".to_string(),
        Value::Bool(vm.auto_cleanup_worktrees),
    );
    s.extra
        .insert("voiceEnabled".to_string(), Value::Bool(vm.voice_enabled));
    s.extra.insert(
        "snapshotsEnabled".to_string(),
        Value::Bool(vm.snapshots_enabled),
    );
    s.extra.insert(
        "browserPreviewEnabled".to_string(),
        Value::Bool(vm.browser_preview_enabled),
    );
    s.extra.insert(
        "labsMultiModel".to_string(),
        Value::Bool(vm.labs_multi_model),
    );
}
