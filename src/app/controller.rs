use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::thread::{self, JoinHandle};
use std::time::Duration;

use chrono::{DateTime, Utc};
use serde_json::Value;

use crate::app::metrics::{HostResourceMetrics, HostResourceSampler};
use crate::config::{
    AppStateStore, ConfigError, KeybindingsStore, ModelFavorite, Settings, SettingsStore,
};
use crate::daemon::{DaemonConfig, DaemonError, DeviceDaemon};
use crate::git::{
    CheckpointStore, DiffFileContents, DiffSource, GitBranchRef, GitError, GitService,
    GitStackedAction, IssueSummary, PrService, PullRequestSummary, StackedActionInput,
    StackedActionResult, StructuredDiffPreview, VcsStatus, VcsStatusWatcher, WorktreeInfo,
};
use crate::orchestration::cli::Executor;
use crate::orchestration::command::{
    AutoSettleSetting, CancelQueuedRun, Command, CommandPayload, CreateThread,
    DetachProviderSession, DispatchMessage, DispatchMode, EditQueuedRun, ForkSourcePoint,
    ForkThread, InteractionModeChange, InterruptRun, ModelSelectionChange, RollbackCheckpoint,
    RuntimeModeChange, RuntimeRequestResponse, SetThreadTags, SnoozeThread, StopThread,
    UpdateThreadMetadata, COMMAND_CHECKPOINT_ROLLBACK, COMMAND_MESSAGE_DISPATCH,
    COMMAND_PROVIDER_SESSION_DETACH, COMMAND_QUEUED_RUN_CANCEL, COMMAND_QUEUED_RUN_EDIT,
    COMMAND_RUN_INTERRUPT, COMMAND_RUNTIME_REQUEST_RESPOND, COMMAND_THREAD_ARCHIVE,
    COMMAND_THREAD_AUTO_SETTLE_SET, COMMAND_THREAD_CREATE, COMMAND_THREAD_DELETE,
    COMMAND_THREAD_FORK, COMMAND_THREAD_INTERACTION_MODE_SET, COMMAND_THREAD_MARK_UNREAD,
    COMMAND_THREAD_METADATA_UPDATE, COMMAND_THREAD_MODEL_SELECTION_SET, COMMAND_THREAD_PIN,
    COMMAND_THREAD_RUNTIME_MODE_SET, COMMAND_THREAD_SETTLE, COMMAND_THREAD_SNOOZE,
    COMMAND_THREAD_STOP, COMMAND_THREAD_TAG_SET, COMMAND_THREAD_UNARCHIVE, COMMAND_THREAD_UNPIN,
    COMMAND_THREAD_UNSETTLE, COMMAND_THREAD_UNSNOOZE, COMMAND_THREAD_VISIT,
    DISPATCH_QUEUE_AFTER_ACTIVE, DISPATCH_START_IMMEDIATELY, DISPATCH_STEER_ACTIVE,
    EFFECT_PROVIDER_TURN_INTERRUPT,
};
use crate::orchestration::ids::{new_uuid_v4, ThreadID};
use crate::orchestration::orchestrator::Orchestrator;
use crate::orchestration::outbox::{EffectExecutor, EffectWorker, ExecutionContext, OutboxStore};
use crate::orchestration::output_hub::CommandOutputHub;
use crate::orchestration::pubsub::{BroadcastBus, EventBus, OrchestrationNotification, Subscription};
use crate::orchestration::search::{SearchStore, ThreadSearchHit, ThreadSearchQuery};
use crate::orchestration::sqlite::SqliteStore;
use crate::orchestration::store::Store;
use crate::orchestration::types::{Attachment, ModelSelection};
use crate::projects::{
    CreateProjectInput, EditorKind, Project, ProjectError, ProjectScript, ProjectStore,
    ScriptRunHandle, ScriptRunner, ThreadEnvMode, UpdateProjectInput, open_in_editor,
};
use crate::providers::{
    default_t3code_dir, ProviderInstanceConfig, ProviderKind, ProviderRegistry, ProviderSnapshot,
    ProviderUsageSnapshot, UsagePeriodFilter,
};
use crate::terminal::{
    OpenTerminalInput, TerminalError, TerminalEvent, TerminalManager, TerminalScreenSnapshot,
    TerminalSummary,
};
use crate::workspace::{
    AttachmentStore, ContentSearchResult, DEFAULT_MAX_READ_BYTES, FileReadResult,
    SearchContentsInput, SearchEntriesInput, WorkspaceEntry, WorkspaceError, WorkspaceFs,
    WorkspaceWatchEvent, WorkspaceWatcher,
};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ToastLevel {
    Info,
    Success,
    Warning,
    Error,
}

#[derive(Debug, Clone)]
pub enum AppEvent {
    Orchestration(OrchestrationNotification),
    ProvidersUpdated(Vec<ProviderSnapshot>),
    ProjectsUpdated(Vec<Project>),
    VcsStatusUpdated {
        cwd: PathBuf,
        status: VcsStatus,
    },
    Terminal(TerminalEvent),
    WorkspaceChanged(WorkspaceWatchEvent),
    SettingsUpdated(Settings),
    HostResources(HostResourceMetrics),
    ScriptStatusChanged {
        thread_id: String,
        script_id: String,
        running: bool,
        exit_code: Option<i32>,
    },
    Toast {
        level: ToastLevel,
        title: String,
        detail: Option<String>,
    },
}

pub struct AppController {
    pub state_dir: Option<PathBuf>,
    pub store: Arc<SqliteStore>,
    pub orchestrator: Arc<Orchestrator>,
    pub event_bus: Arc<EventBus>,
    pub output_hub: Arc<CommandOutputHub>,
    pub executor: Arc<Executor>,
    pub outbox_worker: Option<Arc<EffectWorker>>,
    pub providers: Arc<ProviderRegistry>,
    pub projects: Arc<ProjectStore>,
    pub scripts: Arc<ScriptRunner>,
    pub vcs_watcher: Arc<VcsStatusWatcher>,
    pub terminals: Arc<TerminalManager>,
    pub attachments: Arc<AttachmentStore>,
    pub workspace_watcher: Arc<WorkspaceWatcher>,
    pub settings: Arc<SettingsStore>,
    pub keybindings: Arc<KeybindingsStore>,
    pub app_state: Arc<AppStateStore>,
    pub metrics: Arc<HostResourceSampler>,
    daemon: Mutex<Option<DeviceDaemon>>,
    events: Arc<BroadcastBus<AppEvent>>,
    shutdown_flag: Arc<AtomicBool>,
    worker_ctx: ExecutionContext,
    bg_threads: Mutex<Vec<JoinHandle<()>>>,
}

impl AppController {
    /// Opens a full local persistent `AppController` backed by `state_dir` (e.g. `~/.r4code`).
    pub fn open(state_dir: PathBuf) -> Result<Arc<Self>, String> {
        std::fs::create_dir_all(&state_dir)
            .map_err(|e| format!("create state dir {}: {e}", state_dir.display()))?;

        let db_path = state_dir.join("orchestration.sqlite");
        let store = Arc::new(
            SqliteStore::open(&db_path).map_err(|e| format!("open orchestration sqlite: {e}"))?,
        );
        let settings = Arc::new(
            SettingsStore::open(&state_dir.join("settings.json"))
                .map_err(|e| format!("open settings: {e}"))?,
        );
        let keybindings = Arc::new(
            KeybindingsStore::open(&state_dir.join("keybindings.json"))
                .map_err(|e| format!("open keybindings: {e}"))?,
        );
        let app_state = Arc::new(
            AppStateStore::open(&state_dir.join("app-state.json"))
                .map_err(|e| format!("open app state: {e}"))?,
        );
        let projects = Arc::new(
            ProjectStore::open(&state_dir.join("projects.json"))
                .map_err(|e| format!("open projects: {e}"))?,
        );
        let attachments = Arc::new(
            AttachmentStore::new(state_dir.join("attachments"))
                .map_err(|e| format!("open attachment store: {e}"))?,
        );

        let controller = Self::assemble(
            Some(state_dir),
            store,
            settings,
            keybindings,
            app_state,
            projects,
            attachments,
            true,
        );
        Ok(controller)
    }

    /// Contract alias for [`Self::open`].
    pub fn open_local(state_dir: PathBuf) -> Result<Arc<Self>, String> {
        Self::open(state_dir)
    }

    /// Creates an isolated in-memory `AppController` for fast deterministic tests without disk state.
    pub fn in_memory() -> Arc<Self> {
        let store = Arc::new(SqliteStore::open(":memory:").expect("in-memory sqlite"));
        let settings = Arc::new(SettingsStore::in_memory(Settings::default()));
        let keybindings = Arc::new(KeybindingsStore::in_memory(Vec::new()));
        let app_state = Arc::new(AppStateStore::in_memory(Default::default()));
        let projects = Arc::new(ProjectStore::in_memory());
        let temp_attach_root = std::env::temp_dir().join(format!(
            "r4code-test-attachments-{}",
            new_uuid_v4().unwrap_or_else(|_| "0".to_string())
        ));
        let attachments =
            Arc::new(AttachmentStore::new(temp_attach_root).expect("temp attachment store"));

        Self::assemble(
            None,
            store,
            settings,
            keybindings,
            app_state,
            projects,
            attachments,
            false,
        )
    }

    /// Contract alias for [`Self::in_memory`].
    pub fn in_memory_for_tests() -> Arc<Self> {
        Self::in_memory()
    }

    #[allow(clippy::too_many_arguments)]
    fn assemble(
        state_dir: Option<PathBuf>,
        store: Arc<SqliteStore>,
        settings: Arc<SettingsStore>,
        keybindings: Arc<KeybindingsStore>,
        app_state: Arc<AppStateStore>,
        projects: Arc<ProjectStore>,
        attachments: Arc<AttachmentStore>,
        start_background_workers: bool,
    ) -> Arc<Self> {
        let event_bus = Arc::new(EventBus::new());
        let output_hub = Arc::new(CommandOutputHub::default());
        let orchestrator = Arc::new(
            Orchestrator::new(Arc::clone(&store) as Arc<dyn Store>)
                .with_event_bus(Arc::clone(&event_bus)),
        );
        let executor = Arc::new(Executor::new(Arc::clone(&orchestrator)));
        executor.register_defaults();

        let providers = if let Some(ref dir) = state_dir {
            Arc::new(ProviderRegistry::with_directories(
                Arc::clone(&executor),
                Some(dir.clone()),
                default_t3code_dir(),
                true,
            ))
        } else {
            Arc::new(ProviderRegistry::new_isolated(Arc::clone(&executor)))
        };
        // Apply persisted provider settings (disabled list + per-provider overrides).
        let current_settings = settings.get();
        for disabled in &current_settings.disabled_providers {
            providers.set_enabled(disabled, false);
        }
        for (pid, ovr) in &current_settings.provider_configs {
            if !ovr.enabled {
                providers.set_enabled(pid, false);
            }
            if ovr.binary_path.is_some() || !ovr.extra_args.is_empty() || !ovr.env.is_empty() {
                if let Some(kind) = ProviderKind::from_instance_id(pid) {
                    let mut cfg = ProviderInstanceConfig::default_for(kind);
                    cfg.instance_id = pid.clone();
                    cfg.enabled = ovr.enabled
                        && !current_settings
                            .disabled_providers
                            .iter()
                            .any(|d| d == pid);
                    cfg.binary_override = ovr.binary_path.clone();
                    cfg.extra_args = ovr.extra_args.clone();
                    cfg.env = ovr.env.clone();
                    providers.upsert_instance(cfg);
                }
            }
        }

        let scripts = Arc::new(ScriptRunner::new());
        let vcs_watcher = Arc::new(VcsStatusWatcher::new());
        let terminals = Arc::new(TerminalManager::new());
        let workspace_watcher = Arc::new(WorkspaceWatcher::new(Duration::from_millis(250)));
        let metrics = Arc::new(HostResourceSampler::new());
        let events = Arc::new(BroadcastBus::new());
        let shutdown_flag = Arc::new(AtomicBool::new(false));
        let worker_ctx = ExecutionContext::new();

        let outbox_worker = if start_background_workers {
            let worker = Arc::new(EffectWorker::new(
                Arc::clone(&store) as Arc<dyn OutboxStore>,
                Arc::clone(&executor) as Arc<dyn EffectExecutor>,
                format!("r4code-ui-{}", std::process::id()),
            ));
            Some(worker)
        } else {
            None
        };

        let controller = Arc::new(Self {
            state_dir,
            store,
            orchestrator,
            event_bus,
            output_hub,
            executor,
            outbox_worker,
            providers,
            projects,
            scripts,
            vcs_watcher,
            terminals,
            attachments,
            workspace_watcher,
            settings,
            keybindings,
            app_state,
            metrics,
            daemon: Mutex::new(None),
            events,
            shutdown_flag,
            worker_ctx,
            bg_threads: Mutex::new(Vec::new()),
        });

        controller.start_event_forwarders();
        if start_background_workers {
            controller.start_outbox_loop();
            controller.spawn_initial_provider_probe();
            controller.start_metrics_sampler();
        }

        controller
    }

    fn start_event_forwarders(self: &Arc<Self>) {
        let mut threads = self.bg_threads.lock().unwrap_or_else(|e| e.into_inner());

        // 1. Orchestration EventBus -> AppEvent
        {
            let sub = self.event_bus.subscribe();
            let bus = Arc::clone(&self.events);
            let stop = Arc::clone(&self.shutdown_flag);
            threads.push(thread::spawn(move || {
                while !stop.load(Ordering::Relaxed) {
                    match sub.recv_timeout(Duration::from_millis(100)) {
                        Ok(notif) => bus.publish(AppEvent::Orchestration(notif)),
                        Err(std::sync::mpsc::RecvTimeoutError::Timeout) => {}
                        Err(std::sync::mpsc::RecvTimeoutError::Disconnected) => break,
                    }
                }
            }));
        }

        // 2. ProviderRegistry -> AppEvent
        {
            let sub = self.providers.subscribe();
            let bus = Arc::clone(&self.events);
            let stop = Arc::clone(&self.shutdown_flag);
            threads.push(thread::spawn(move || {
                while !stop.load(Ordering::Relaxed) {
                    match sub.recv_timeout(Duration::from_millis(150)) {
                        Ok(snaps) => bus.publish(AppEvent::ProvidersUpdated(snaps)),
                        Err(std::sync::mpsc::RecvTimeoutError::Timeout) => {}
                        Err(std::sync::mpsc::RecvTimeoutError::Disconnected) => break,
                    }
                }
            }));
        }

        // 3. TerminalManager -> AppEvent
        {
            let sub = self.terminals.subscribe();
            let bus = Arc::clone(&self.events);
            let stop = Arc::clone(&self.shutdown_flag);
            threads.push(thread::spawn(move || {
                while !stop.load(Ordering::Relaxed) {
                    match sub.recv_timeout(Duration::from_millis(100)) {
                        Ok(evt) => bus.publish(AppEvent::Terminal(evt)),
                        Err(std::sync::mpsc::RecvTimeoutError::Timeout) => {}
                        Err(std::sync::mpsc::RecvTimeoutError::Disconnected) => break,
                    }
                }
            }));
        }
    }

    fn start_outbox_loop(self: &Arc<Self>) {
        let Some(worker) = self.outbox_worker.clone() else {
            return;
        };
        let ctx = self.worker_ctx.clone();
        let stop = Arc::clone(&self.shutdown_flag);
        let bus = Arc::clone(&self.events);
        let handle = thread::spawn(move || {
            while !stop.load(Ordering::Relaxed) && !ctx.is_cancelled() {
                if let Err(err) = worker.run_once() {
                    bus.publish(AppEvent::Toast {
                        level: ToastLevel::Error,
                        title: "Provider effect failed".to_string(),
                        detail: Some(err.to_string()),
                    });
                }
                thread::sleep(Duration::from_millis(100));
            }
        });
        self.bg_threads
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .push(handle);
    }

    fn spawn_initial_provider_probe(self: &Arc<Self>) {
        let providers = Arc::clone(&self.providers);
        let cwd = std::env::current_dir()
            .map(|p| p.to_string_lossy().into_owned())
            .unwrap_or_else(|_| ".".to_string());
        let handle = thread::spawn(move || {
            let _ = providers.refresh_all(&cwd);
        });
        self.bg_threads
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .push(handle);
    }

    fn start_metrics_sampler(self: &Arc<Self>) {
        let metrics = Arc::clone(&self.metrics);
        let bus = Arc::clone(&self.events);
        let stop = Arc::clone(&self.shutdown_flag);
        let handle = thread::spawn(move || {
            // Sample host CPU/RAM/disk every 10 seconds with 250ms shutdown checks.
            let mut ticks = 0u32;
            while !stop.load(Ordering::Relaxed) {
                thread::sleep(Duration::from_millis(250));
                ticks += 1;
                if ticks >= 40 {
                    ticks = 0;
                    if !stop.load(Ordering::Relaxed) {
                        let sample = metrics.sample(None);
                        bus.publish(AppEvent::HostResources(sample));
                    }
                }
            }
        });
        self.bg_threads
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .push(handle);
    }

    pub fn subscribe(&self) -> Subscription<AppEvent> {
        self.events.subscribe()
    }

    pub fn publish_event(&self, event: AppEvent) {
        self.events.publish(event);
    }

    pub fn push_toast(&self, level: ToastLevel, title: impl Into<String>, detail: Option<String>) {
        self.events.publish(AppEvent::Toast {
            level,
            title: title.into(),
            detail,
        });
    }

    pub fn host_resources(&self, target_path: Option<&Path>) -> HostResourceMetrics {
        let m = self.metrics.sample(target_path);
        self.events.publish(AppEvent::HostResources(m.clone()));
        m
    }

    // -------------------------------------------------------------------------
    // High-level Orchestration Actions
    // -------------------------------------------------------------------------

    fn next_cmd_id(prefix: &str) -> String {
        let uuid = new_uuid_v4().unwrap_or_else(|_| Utc::now().timestamp_nanos_opt().unwrap_or(0).to_string());
        format!("cmd:{prefix}:{uuid}")
    }

    pub fn create_thread(
        &self,
        project_id: &str,
        title: &str,
        model: ModelSelection,
        env_mode: ThreadEnvMode,
        branch: Option<String>,
        worktree_path: Option<String>,
    ) -> Result<ThreadID, String> {
        let thread_id = format!(
            "thread:{}",
            new_uuid_v4().unwrap_or_else(|_| "new".to_string())
        );
        let mut resolved_branch = branch;
        let mut resolved_worktree = worktree_path;

        if let Some(proj) = self.projects.get(project_id) {
            let root = PathBuf::from(&proj.workspace_root);
            if resolved_worktree.is_none() {
                if env_mode == ThreadEnvMode::Worktree {
                    if let Ok(status) = GitService::status(&root, false) {
                        let base_branch = resolved_branch
                            .clone()
                            .or(status.branch)
                            .unwrap_or_else(|| "main".to_string());
                        let new_branch = format!(
                            "t3/{}",
                            thread_id
                                .chars()
                                .filter(|c| c.is_ascii_alphanumeric())
                                .take(12)
                                .collect::<String>()
                        );
                        let wt_dir = self
                            .state_dir
                            .clone()
                            .unwrap_or_else(std::env::temp_dir)
                            .join("worktrees")
                            .join(&new_branch.replace('/', "-"));
                        if let Ok(wt) = GitService::create_worktree(
                            &root,
                            &new_branch,
                            Some(&base_branch),
                            &wt_dir,
                        ) {
                            resolved_branch = Some(wt.branch);
                            resolved_worktree = Some(wt.path.to_string_lossy().into_owned());
                        } else {
                            resolved_branch = Some(base_branch);
                            resolved_worktree = Some(proj.workspace_root.clone());
                        }
                    } else {
                        resolved_worktree = Some(proj.workspace_root.clone());
                    }
                } else {
                    resolved_worktree = Some(proj.workspace_root.clone());
                    if resolved_branch.is_none() {
                        resolved_branch = GitService::status(&root, false)
                            .ok()
                            .and_then(|s| s.branch);
                    }
                }
            }
        }

        let runtime_mode = self.settings.get().default_runtime_mode;
        self.orchestrator
            .dispatch(Command {
                command_type: COMMAND_THREAD_CREATE.to_string(),
                command_id: Self::next_cmd_id("create-thread"),
                thread_id: thread_id.clone(),
                payload: CommandPayload::CreateThread(CreateThread {
                    project_id: project_id.to_string(),
                    title: if title.trim().is_empty() {
                        "New thread".to_string()
                    } else {
                        title.trim().to_string()
                    },
                    model_selection: model,
                    runtime_mode,
                    branch: resolved_branch,
                    worktree_path: resolved_worktree,
                    ..Default::default()
                }),
            })
            .map_err(|e| e.to_string())?;
        Ok(thread_id)
    }

    pub fn send_message(
        &self,
        thread_id: &str,
        text: &str,
        attachments: Vec<Attachment>,
        model_selection: Option<ModelSelection>,
        steer: bool,
    ) -> Result<(), String> {
        let trimmed = text.trim();
        if trimmed == "/clear" {
            return self.clear_session(thread_id, "user_clear");
        }

        let snap = self
            .orchestrator
            .snapshot(thread_id)
            .map_err(|e| e.to_string())?;
        let dispatch_mode = if let Some(active) = snap.projection.active_run() {
            if steer {
                DispatchMode {
                    mode_type: DISPATCH_STEER_ACTIVE.to_string(),
                    target_run_id: active.id,
                }
            } else {
                DispatchMode {
                    mode_type: DISPATCH_QUEUE_AFTER_ACTIVE.to_string(),
                    target_run_id: String::new(),
                }
            }
        } else {
            DispatchMode {
                mode_type: DISPATCH_START_IMMEDIATELY.to_string(),
                target_run_id: String::new(),
            }
        };

        let message_id = format!(
            "message:{}",
            new_uuid_v4().unwrap_or_else(|_| "msg".to_string())
        );
        self.orchestrator
            .dispatch(Command {
                command_type: COMMAND_MESSAGE_DISPATCH.to_string(),
                command_id: Self::next_cmd_id("dispatch-msg"),
                thread_id: thread_id.to_string(),
                payload: CommandPayload::DispatchMessage(DispatchMessage {
                    message_id,
                    text: text.to_string(),
                    attachments,
                    model_selection,
                    dispatch_mode,
                    ..Default::default()
                }),
            })
            .map_err(|e| e.to_string())?;
        Ok(())
    }

    pub fn interrupt_active_run(&self, thread_id: &str) -> Result<(), String> {
        let snap = self
            .orchestrator
            .snapshot(thread_id)
            .map_err(|e| e.to_string())?;
        if let Some(active) = snap.projection.active_run() {
            let already_interrupted = snap.projection.turn_items.iter().any(|i| {
                i.item_type == "run_interrupt_request"
                    && i.run_id.as_deref() == Some(active.id.as_str())
            });
            if active.status != crate::orchestration::types::RUN_STARTING && !already_interrupted {
                let res = self.orchestrator.dispatch(Command {
                    command_type: COMMAND_RUN_INTERRUPT.to_string(),
                    command_id: Self::next_cmd_id("interrupt"),
                    thread_id: thread_id.to_string(),
                    payload: CommandPayload::InterruptRun(InterruptRun {
                        run_id: active.id,
                        reason: "user_interrupt".to_string(),
                        hold_queue: false,
                    }),
                });
                // Only wait for graceful provider termination if an actual provider-turn interrupt
                // effect was emitted; otherwise fall through to force-stop the thread cleanly.
                if let Ok(dispatch) = res {
                    let has_provider_interrupt = dispatch
                        .effects
                        .iter()
                        .any(|e| e.kind == EFFECT_PROVIDER_TURN_INTERRUPT);
                    if has_provider_interrupt {
                        return Ok(());
                    }
                }
            }
        }
        self.orchestrator
            .dispatch(Command {
                command_type: COMMAND_THREAD_STOP.to_string(),
                command_id: Self::next_cmd_id("stop-thread"),
                thread_id: thread_id.to_string(),
                payload: CommandPayload::StopThread(StopThread {
                    reason: "user_interrupt".to_string(),
                    force: true,
                }),
            })
            .map_err(|e| e.to_string())?;
        Ok(())
    }

    pub fn cancel_queued_run(&self, thread_id: &str, run_id: &str) -> Result<(), String> {
        self.orchestrator
            .dispatch(Command {
                command_type: COMMAND_QUEUED_RUN_CANCEL.to_string(),
                command_id: Self::next_cmd_id("cancel-queued"),
                thread_id: thread_id.to_string(),
                payload: CommandPayload::CancelQueuedRun(CancelQueuedRun {
                    run_id: run_id.to_string(),
                }),
            })
            .map_err(|e| e.to_string())?;
        Ok(())
    }

    pub fn edit_queued_run(
        &self,
        thread_id: &str,
        run_id: &str,
        text: &str,
    ) -> Result<(), String> {
        self.orchestrator
            .dispatch(Command {
                command_type: COMMAND_QUEUED_RUN_EDIT.to_string(),
                command_id: Self::next_cmd_id("edit-queued"),
                thread_id: thread_id.to_string(),
                payload: CommandPayload::EditQueuedRun(EditQueuedRun {
                    run_id: run_id.to_string(),
                    text: text.to_string(),
                    attachments: Vec::new(),
                }),
            })
            .map_err(|e| e.to_string())?;
        Ok(())
    }

    pub fn respond_runtime_request(
        &self,
        thread_id: &str,
        request_id: &str,
        decision: Option<String>,
        feedback: Option<String>,
        answers: BTreeMap<String, Value>,
    ) -> Result<(), String> {
        self.orchestrator
            .dispatch(Command {
                command_type: COMMAND_RUNTIME_REQUEST_RESPOND.to_string(),
                command_id: Self::next_cmd_id("rt-respond"),
                thread_id: thread_id.to_string(),
                payload: CommandPayload::RuntimeRequestResponse(RuntimeRequestResponse {
                    request_id: request_id.to_string(),
                    decision,
                    feedback,
                    answers,
                }),
            })
            .map_err(|e| e.to_string())?;
        Ok(())
    }

    pub fn pin_thread(&self, thread_id: &str, pinned: bool) -> Result<(), String> {
        self.orchestrator
            .dispatch(Command {
                command_type: if pinned {
                    COMMAND_THREAD_PIN
                } else {
                    COMMAND_THREAD_UNPIN
                }
                .to_string(),
                command_id: Self::next_cmd_id("pin"),
                thread_id: thread_id.to_string(),
                payload: CommandPayload::None,
            })
            .map_err(|e| e.to_string())?;
        Ok(())
    }

    pub fn settle_thread(&self, thread_id: &str, settled: bool) -> Result<(), String> {
        self.orchestrator
            .dispatch(Command {
                command_type: if settled {
                    COMMAND_THREAD_SETTLE
                } else {
                    COMMAND_THREAD_UNSETTLE
                }
                .to_string(),
                command_id: Self::next_cmd_id("settle"),
                thread_id: thread_id.to_string(),
                payload: CommandPayload::None,
            })
            .map_err(|e| e.to_string())?;
        if settled {
            self.scripts.stop_all_for_thread(thread_id);
        }
        Ok(())
    }

    pub fn set_auto_settle(&self, thread_id: &str, enabled: bool) -> Result<(), String> {
        self.orchestrator
            .dispatch(Command {
                command_type: COMMAND_THREAD_AUTO_SETTLE_SET.to_string(),
                command_id: Self::next_cmd_id("auto-settle"),
                thread_id: thread_id.to_string(),
                payload: CommandPayload::AutoSettleSetting(AutoSettleSetting { enabled }),
            })
            .map_err(|e| e.to_string())?;
        Ok(())
    }

    pub fn snooze_thread(
        &self,
        thread_id: &str,
        until: Option<DateTime<Utc>>,
        indefinite: bool,
    ) -> Result<(), String> {
        let (cmd_type, payload) = if until.is_none() && !indefinite {
            (COMMAND_THREAD_UNSNOOZE, CommandPayload::None)
        } else {
            (
                COMMAND_THREAD_SNOOZE,
                CommandPayload::SnoozeThread(SnoozeThread { until, indefinite }),
            )
        };
        self.orchestrator
            .dispatch(Command {
                command_type: cmd_type.to_string(),
                command_id: Self::next_cmd_id("snooze"),
                thread_id: thread_id.to_string(),
                payload,
            })
            .map_err(|e| e.to_string())?;
        Ok(())
    }

    pub fn rename_thread(&self, thread_id: &str, title: &str) -> Result<(), String> {
        self.orchestrator
            .dispatch(Command {
                command_type: COMMAND_THREAD_METADATA_UPDATE.to_string(),
                command_id: Self::next_cmd_id("rename"),
                thread_id: thread_id.to_string(),
                payload: CommandPayload::UpdateThreadMetadata(UpdateThreadMetadata {
                    title: Some(title.to_string()),
                    branch: None,
                    worktree_path: None,
                }),
            })
            .map_err(|e| e.to_string())?;
        Ok(())
    }

    pub fn regenerate_thread_title(&self, thread_id: &str) -> Result<String, String> {
        let snap = self
            .orchestrator
            .snapshot(thread_id)
            .map_err(|e| e.to_string())?;
        let candidate = snap
            .projection
            .messages
            .iter()
            .find(|m| m.role == crate::orchestration::types::MESSAGE_USER && !m.text.trim().is_empty())
            .or_else(|| {
                snap.projection
                    .messages
                    .iter()
                    .find(|m| !m.text.trim().is_empty())
            })
            .map(|m| {
                let first_line = m.text.lines().find(|l| !l.trim().is_empty()).unwrap_or("");
                let cleaned = first_line
                    .trim()
                    .trim_start_matches('#')
                    .trim_start_matches('-')
                    .trim();
                let mut title: String = cleaned.chars().take(64).collect();
                if cleaned.chars().count() > 64 {
                    title.push('…');
                }
                title
            })
            .filter(|t| !t.is_empty())
            .or_else(|| {
                snap.projection
                    .thread
                    .branch
                    .as_ref()
                    .filter(|b| !b.trim().is_empty())
                    .map(|b| format!("Branch {b}"))
            })
            .unwrap_or_else(|| "Untitled thread".to_string());

        self.rename_thread(thread_id, &candidate)?;
        Ok(candidate)
    }

    pub fn set_thread_tags(&self, thread_id: &str, tags: Vec<String>) -> Result<(), String> {
        self.orchestrator
            .dispatch(Command {
                command_type: COMMAND_THREAD_TAG_SET.to_string(),
                command_id: Self::next_cmd_id("tags"),
                thread_id: thread_id.to_string(),
                payload: CommandPayload::SetThreadTags(SetThreadTags { tags }),
            })
            .map_err(|e| e.to_string())?;
        Ok(())
    }

    pub fn mark_thread_visited(&self, thread_id: &str) -> Result<(), String> {
        self.orchestrator
            .dispatch(Command {
                command_type: COMMAND_THREAD_VISIT.to_string(),
                command_id: Self::next_cmd_id("visit"),
                thread_id: thread_id.to_string(),
                payload: CommandPayload::None,
            })
            .map_err(|e| e.to_string())?;
        Ok(())
    }

    pub fn mark_thread_unread(&self, thread_id: &str) -> Result<(), String> {
        self.orchestrator
            .dispatch(Command {
                command_type: COMMAND_THREAD_MARK_UNREAD.to_string(),
                command_id: Self::next_cmd_id("unread"),
                thread_id: thread_id.to_string(),
                payload: CommandPayload::None,
            })
            .map_err(|e| e.to_string())?;
        Ok(())
    }

    pub fn archive_thread(&self, thread_id: &str) -> Result<(), String> {
        self.orchestrator
            .dispatch(Command {
                command_type: COMMAND_THREAD_ARCHIVE.to_string(),
                command_id: Self::next_cmd_id("archive"),
                thread_id: thread_id.to_string(),
                payload: CommandPayload::None,
            })
            .map_err(|e| e.to_string())?;
        Ok(())
    }

    pub fn unarchive_thread(&self, thread_id: &str) -> Result<(), String> {
        self.orchestrator
            .dispatch(Command {
                command_type: COMMAND_THREAD_UNARCHIVE.to_string(),
                command_id: Self::next_cmd_id("unarchive"),
                thread_id: thread_id.to_string(),
                payload: CommandPayload::None,
            })
            .map_err(|e| e.to_string())?;
        Ok(())
    }

    pub fn delete_thread(&self, thread_id: &str) -> Result<(), String> {
        self.terminals.close_thread(thread_id);
        self.scripts.stop_all_for_thread(thread_id);
        self.orchestrator
            .dispatch(Command {
                command_type: COMMAND_THREAD_DELETE.to_string(),
                command_id: Self::next_cmd_id("delete"),
                thread_id: thread_id.to_string(),
                payload: CommandPayload::None,
            })
            .map_err(|e| e.to_string())?;
        Ok(())
    }

    pub fn set_thread_modes(
        &self,
        thread_id: &str,
        runtime_mode: Option<&str>,
        interaction_mode: Option<&str>,
        model_selection: Option<ModelSelection>,
    ) -> Result<(), String> {
        if let Some(rm) = runtime_mode {
            let _ = self.orchestrator.dispatch(Command {
                command_type: COMMAND_THREAD_RUNTIME_MODE_SET.to_string(),
                command_id: Self::next_cmd_id("rmode"),
                thread_id: thread_id.to_string(),
                payload: CommandPayload::RuntimeModeChange(RuntimeModeChange {
                    runtime_mode: rm.to_string(),
                }),
            });
        }
        if let Some(im) = interaction_mode {
            let _ = self.orchestrator.dispatch(Command {
                command_type: COMMAND_THREAD_INTERACTION_MODE_SET.to_string(),
                command_id: Self::next_cmd_id("imode"),
                thread_id: thread_id.to_string(),
                payload: CommandPayload::InteractionModeChange(InteractionModeChange {
                    interaction_mode: im.to_string(),
                }),
            });
        }
        if let Some(ms) = model_selection {
            let _ = self.orchestrator.dispatch(Command {
                command_type: COMMAND_THREAD_MODEL_SELECTION_SET.to_string(),
                command_id: Self::next_cmd_id("model"),
                thread_id: thread_id.to_string(),
                payload: CommandPayload::ModelSelectionChange(ModelSelectionChange {
                    model_selection: ms,
                }),
            });
        }
        Ok(())
    }

    pub fn clear_session(&self, thread_id: &str, reason: &str) -> Result<(), String> {
        self.orchestrator
            .dispatch(Command {
                command_type: COMMAND_PROVIDER_SESSION_DETACH.to_string(),
                command_id: Self::next_cmd_id("detach"),
                thread_id: thread_id.to_string(),
                payload: CommandPayload::DetachProviderSession(DetachProviderSession {
                    reason: reason.to_string(),
                }),
            })
            .map_err(|e| e.to_string())?;
        Ok(())
    }

    pub fn fork_thread(
        &self,
        source_thread_id: &str,
        run_id: Option<&str>,
        title: Option<&str>,
        side_chat: bool,
    ) -> Result<ThreadID, String> {
        let new_id = format!(
            "thread:fork:{}",
            new_uuid_v4().unwrap_or_else(|_| "fork".to_string())
        );
        let source_point = match run_id {
            Some(rid) if !rid.is_empty() => ForkSourcePoint {
                point_type: "run".to_string(),
                run_id: rid.to_string(),
                checkpoint_id: String::new(),
            },
            _ => ForkSourcePoint {
                point_type: "latest_stable".to_string(),
                run_id: String::new(),
                checkpoint_id: String::new(),
            },
        };
        self.orchestrator
            .dispatch(Command {
                command_type: COMMAND_THREAD_FORK.to_string(),
                command_id: Self::next_cmd_id("fork"),
                thread_id: new_id.clone(),
                payload: CommandPayload::ForkThread(ForkThread {
                    source_thread_id: source_thread_id.to_string(),
                    source_point,
                    title: title.unwrap_or_default().to_string(),
                    side_chat,
                    ..Default::default()
                }),
            })
            .map_err(|e| e.to_string())?;
        Ok(new_id)
    }

    pub fn rollback_checkpoint(
        &self,
        thread_id: &str,
        checkpoint_id: &str,
        restore_files: bool,
    ) -> Result<(), String> {
        let snap = self
            .orchestrator
            .snapshot(thread_id)
            .map_err(|e| e.to_string())?;
        let scope_id = snap
            .projection
            .checkpoint_scopes
            .first()
            .map(|s| s.id.clone())
            .unwrap_or_else(|| "default".to_string());
        let checkpoint_ref = snap
            .projection
            .checkpoints
            .iter()
            .find(|c| c.id == checkpoint_id)
            .map(|c| c.checkpoint_ref.clone());

        self.orchestrator
            .dispatch(Command {
                command_type: COMMAND_CHECKPOINT_ROLLBACK.to_string(),
                command_id: Self::next_cmd_id("rollback"),
                thread_id: thread_id.to_string(),
                payload: CommandPayload::RollbackCheckpoint(RollbackCheckpoint {
                    scope_id,
                    checkpoint_id: checkpoint_id.to_string(),
                    restore_files,
                }),
            })
            .map_err(|e| e.to_string())?;

        if restore_files {
            if let (Some(wt), Some(cp_ref)) = (&snap.projection.thread.worktree_path, checkpoint_ref)
            {
                let _ = CheckpointStore::restore(Path::new(wt), &cp_ref);
            }
        }
        Ok(())
    }

    pub fn search_threads(&self, query: &ThreadSearchQuery) -> Result<Vec<ThreadSearchHit>, String> {
        self.store.search_threads(query).map_err(|e| e.to_string())
    }

    pub fn search_in_thread(
        &self,
        thread_id: &str,
        query: &str,
    ) -> Result<Vec<ThreadSearchHit>, String> {
        self.store
            .search_in_thread(thread_id, query)
            .map_err(|e| e.to_string())
    }

    // -------------------------------------------------------------------------
    // Projects, Scripts & Editor
    // -------------------------------------------------------------------------

    pub fn add_project(&self, input: CreateProjectInput) -> Result<Project, ProjectError> {
        let project = self.projects.create(input)?;
        let _ = self.app_state.push_recent_project(&project.id);
        self.events
            .publish(AppEvent::ProjectsUpdated(self.projects.list()));
        Ok(project)
    }

    pub fn update_project(
        &self,
        project_id: &str,
        input: UpdateProjectInput,
    ) -> Result<Project, ProjectError> {
        let project = self.projects.update(project_id, input)?;
        self.events
            .publish(AppEvent::ProjectsUpdated(self.projects.list()));
        Ok(project)
    }

    pub fn delete_project(&self, project_id: &str) -> Result<(), ProjectError> {
        self.projects.delete(project_id)?;
        self.events
            .publish(AppEvent::ProjectsUpdated(self.projects.list()));
        Ok(())
    }

    pub fn toggle_project_pinned(&self, project_id: &str) -> Result<Project, ProjectError> {
        let currently_pinned = self
            .projects
            .get(project_id)
            .is_some_and(|p| p.pinned_at.is_some());
        self.update_project(
            project_id,
            UpdateProjectInput {
                pinned: Some(!currently_pinned),
                ..Default::default()
            },
        )
    }

    pub fn toggle_model_favorite(
        &self,
        provider_id: &str,
        model_id: &str,
    ) -> Result<Settings, ConfigError> {
        let updated = self.settings.update(|s| {
            if let Some(pos) = s
                .model_favorites
                .iter()
                .position(|f| f.provider == provider_id && f.model == model_id)
            {
                s.model_favorites.remove(pos);
            } else {
                s.model_favorites.push(ModelFavorite {
                    provider: provider_id.to_string(),
                    model: model_id.to_string(),
                });
            }
        })?;
        self.events
            .publish(AppEvent::SettingsUpdated(updated.clone()));
        self.events
            .publish(AppEvent::ProvidersUpdated(self.providers.list()));
        Ok(updated)
    }

    pub fn run_script(
        &self,
        thread_id: &str,
        script: &ProjectScript,
        cwd: &Path,
    ) -> Result<ScriptRunHandle, ProjectError> {
        let hub = Arc::clone(&self.output_hub);
        let tid = thread_id.to_string();
        let script_id = script.id.clone();
        let item_id = format!("script:{script_id}");
        let tid_out = tid.clone();
        let item_out = item_id.clone();
        let tid_exit = tid.clone();
        let item_exit = item_id;
        let sid_exit = script_id.clone();
        let hub_exit = Arc::clone(&self.output_hub);
        let bus_exit = Arc::clone(&self.events);
        let handle = self.scripts.run_script(
            thread_id,
            script,
            cwd,
            &[],
            Box::new(move |chunk| hub.append(&tid_out, &item_out, chunk)),
            Box::new(move |code| {
                hub_exit.finish(&tid_exit, &item_exit);
                bus_exit.publish(AppEvent::ScriptStatusChanged {
                    thread_id: tid_exit.clone(),
                    script_id: sid_exit.clone(),
                    running: false,
                    exit_code: code,
                });
            }),
        )?;
        self.events.publish(AppEvent::ScriptStatusChanged {
            thread_id: tid,
            script_id,
            running: true,
            exit_code: None,
        });
        Ok(handle)
    }

    pub fn stop_script(&self, thread_id: &str, script_id: &str) -> bool {
        let mut stopped = false;
        for target_tid in [thread_id, "global"] {
            for handle in self.scripts.active_runs(target_tid) {
                if handle.script_id == script_id {
                    handle.stop();
                    stopped = true;
                }
            }
        }
        self.events.publish(AppEvent::ScriptStatusChanged {
            thread_id: thread_id.to_string(),
            script_id: script_id.to_string(),
            running: false,
            exit_code: None,
        });
        stopped
    }

    pub fn open_path_in_editor(
        &self,
        editor: EditorKind,
        path: &Path,
        line: Option<u32>,
    ) -> Result<(), ProjectError> {
        open_in_editor(editor, path, line, None)
    }

    // -------------------------------------------------------------------------
    // Git / VCS / PRs
    // -------------------------------------------------------------------------

    pub fn git_status(&self, cwd: &Path, include_remote: bool) -> Result<VcsStatus, GitError> {
        let status = GitService::status(cwd, include_remote)?;
        self.events.publish(AppEvent::VcsStatusUpdated {
            cwd: cwd.to_path_buf(),
            status: status.clone(),
        });
        Ok(status)
    }

    pub fn git_diff_preview(
        &self,
        cwd: &Path,
        source: DiffSource,
        ignore_ws: bool,
    ) -> Result<StructuredDiffPreview, GitError> {
        GitService::get_diff_preview(cwd, &source, ignore_ws)
    }

    pub fn git_diff_file_contents(
        &self,
        cwd: &Path,
        kind: crate::git::DiffSourceKind,
        base_ref: Option<&str>,
        head_ref: Option<&str>,
        old_path: &str,
        new_path: &str,
    ) -> Result<DiffFileContents, GitError> {
        GitService::diff_file_contents(cwd, kind, base_ref, head_ref, old_path, new_path)
    }

    pub fn git_stage_toggle(&self, cwd: &Path, path: &str, stage: bool) -> Result<(), GitError> {
        let paths = vec![path.to_string()];
        if stage {
            GitService::stage_files(cwd, &paths)?;
        } else {
            GitService::unstage_files(cwd, &paths)?;
        }
        let _ = self.git_status(cwd, false);
        Ok(())
    }

    pub fn git_discard_file(&self, cwd: &Path, path: &str) -> Result<(), GitError> {
        GitService::discard_files(cwd, &[path.to_string()])?;
        let _ = self.git_status(cwd, false);
        Ok(())
    }

    pub fn git_create_branch(&self, cwd: &Path, name: &str, switch: bool) -> Result<(), GitError> {
        GitService::create_branch(cwd, name, switch)?;
        let _ = self.git_status(cwd, false);
        Ok(())
    }

    pub fn git_create_worktree(
        &self,
        cwd: &Path,
        branch: &str,
        base_ref: Option<&str>,
    ) -> Result<WorktreeInfo, GitError> {
        let sanitized: String = branch
            .trim()
            .chars()
            .map(|c| if c.is_ascii_alphanumeric() || c == '-' || c == '_' { c } else { '-' })
            .collect();
        let dir_name = if sanitized.is_empty() {
            format!("wt-{}", Utc::now().timestamp())
        } else {
            sanitized
        };
        let target_dir = self
            .state_dir
            .clone()
            .unwrap_or_else(std::env::temp_dir)
            .join("worktrees")
            .join(dir_name);
        let wt = GitService::create_worktree(cwd, branch, base_ref, &target_dir)?;
        let _ = self.git_status(&wt.path, false);
        Ok(wt)
    }

    pub fn git_commit_stacked(
        &self,
        cwd: &Path,
        message: String,
        push: bool,
        create_pr: bool,
    ) -> Result<StackedActionResult, GitError> {
        let action = match (push, create_pr) {
            (true, true) => GitStackedAction::CommitPushPr,
            (true, false) => GitStackedAction::CommitPush,
            (false, true) => GitStackedAction::CommitPushPr,
            (false, false) => GitStackedAction::Commit,
        };
        let res = GitService::run_stacked_action(&StackedActionInput {
            cwd: cwd.to_path_buf(),
            action,
            commit_message: Some(message),
            feature_branch: None,
            file_paths: None,
            pr_title: None,
            pr_body: None,
            pr_draft: false,
        })?;
        let _ = self.git_status(cwd, push);
        Ok(res)
    }

    pub fn git_push(&self, cwd: &Path) -> Result<(), GitError> {
        GitService::push(cwd, true)?;
        let _ = self.git_status(cwd, true);
        Ok(())
    }

    pub fn git_pull(&self, cwd: &Path) -> Result<bool, GitError> {
        let pulled = GitService::pull(cwd)?;
        let _ = self.git_status(cwd, true);
        Ok(pulled)
    }

    pub fn git_branches(&self, cwd: &Path, query: Option<&str>) -> Result<Vec<GitBranchRef>, GitError> {
        GitService::list_branches(cwd, query)
    }

    pub fn git_switch_branch(&self, cwd: &Path, branch: &str) -> Result<(), GitError> {
        GitService::switch_branch(cwd, branch)?;
        let _ = self.git_status(cwd, false);
        Ok(())
    }

    pub fn git_worktrees(&self, cwd: &Path) -> Result<Vec<WorktreeInfo>, GitError> {
        GitService::list_worktrees(cwd)
    }

    pub fn git_prs(&self, cwd: &Path, state: &str, limit: usize) -> Result<Vec<PullRequestSummary>, GitError> {
        GitService::list_prs(cwd, state, limit)
    }

    pub fn git_issues(&self, cwd: &Path, state: &str, limit: usize) -> Result<Vec<IssueSummary>, GitError> {
        PrService::list_issues(cwd, state, limit)
    }

    // -------------------------------------------------------------------------
    // Workspace Filesystem
    // -------------------------------------------------------------------------

    pub fn workspace_entries(
        &self,
        cwd: &Path,
        rel_dir: Option<&str>,
    ) -> Result<Vec<WorkspaceEntry>, WorkspaceError> {
        WorkspaceFs::list_entries(cwd, rel_dir)
    }

    pub fn workspace_search_files(
        &self,
        cwd: &Path,
        query: &str,
        limit: usize,
    ) -> Result<(Vec<WorkspaceEntry>, bool), WorkspaceError> {
        WorkspaceFs::search_entries(&SearchEntriesInput {
            cwd: cwd.to_path_buf(),
            query: query.to_string(),
            limit,
            kind: None,
            image_only: false,
        })
    }

    pub fn workspace_search_contents(
        &self,
        input: &SearchContentsInput,
    ) -> Result<ContentSearchResult, WorkspaceError> {
        WorkspaceFs::search_contents(input)
    }

    pub fn workspace_read_file(
        &self,
        cwd: &Path,
        rel_path: &str,
    ) -> Result<FileReadResult, WorkspaceError> {
        WorkspaceFs::read_file(cwd, rel_path, DEFAULT_MAX_READ_BYTES)
    }

    pub fn workspace_write_file(
        &self,
        cwd: &Path,
        rel_path: &str,
        contents: &str,
    ) -> Result<(), WorkspaceError> {
        WorkspaceFs::write_file(cwd, rel_path, contents)
    }

    // -------------------------------------------------------------------------
    // Terminals
    // -------------------------------------------------------------------------

    pub fn terminal_open(&self, input: OpenTerminalInput) -> Result<TerminalSummary, TerminalError> {
        self.terminals.open(input)
    }

    pub fn terminal_write(
        &self,
        thread_id: &str,
        terminal_id: &str,
        bytes: &[u8],
    ) -> Result<(), TerminalError> {
        self.terminals.write(thread_id, terminal_id, bytes)
    }

    pub fn terminal_resize(
        &self,
        thread_id: &str,
        terminal_id: &str,
        cols: u16,
        rows: u16,
    ) -> Result<(), TerminalError> {
        self.terminals.resize(thread_id, terminal_id, cols, rows)
    }

    pub fn terminal_clear(&self, thread_id: &str, terminal_id: &str) -> Result<(), TerminalError> {
        self.terminals.clear(thread_id, terminal_id)
    }

    pub fn terminal_close(&self, thread_id: &str, terminal_id: &str) -> Result<(), TerminalError> {
        self.terminals.close(thread_id, terminal_id)
    }

    pub fn terminal_screen(
        &self,
        thread_id: &str,
        terminal_id: &str,
        scroll_offset: usize,
    ) -> Result<TerminalScreenSnapshot, TerminalError> {
        self.terminals.screen(thread_id, terminal_id, scroll_offset)
    }

    // -------------------------------------------------------------------------
    // Providers, Usage & Daemon
    // -------------------------------------------------------------------------

    pub fn usage_summary(&self) -> Vec<ProviderUsageSnapshot> {
        self.providers.usage_summary(&self.orchestrator)
    }

    pub fn usage_summary_filtered(
        &self,
        period: UsagePeriodFilter,
        provider_filter: Option<&str>,
        force_refresh: bool,
    ) -> Vec<ProviderUsageSnapshot> {
        self.providers.usage_summary_filtered(
            &self.orchestrator,
            period,
            provider_filter,
            force_refresh,
        )
    }

    pub fn remove_project(&self, project_id: &str) -> Result<(), String> {
        self.projects
            .delete(project_id)
            .map_err(|e| e.to_string())?;
        self.publish_event(AppEvent::ProjectsUpdated(self.projects.list()));
        Ok(())
    }

    pub fn toggle_provider_enabled(&self, provider_id: &str, enabled: bool) -> Result<(), String> {
        self.providers.set_enabled(provider_id, enabled);
        let updated = self
            .settings
            .update(|s| {
                s.disabled_providers.retain(|id| id != provider_id);
                if !enabled {
                    s.disabled_providers.push(provider_id.to_string());
                }
                let entry = s
                    .provider_configs
                    .entry(provider_id.to_string())
                    .or_default();
                entry.enabled = enabled;
            })
            .map_err(|e| e.to_string())?;
        self.publish_event(AppEvent::SettingsUpdated(updated));
        self.publish_event(AppEvent::ProvidersUpdated(self.providers.list()));
        Ok(())
    }

    pub fn toggle_model_enabled(
        &self,
        provider_id: &str,
        model_id: &str,
        enabled: bool,
    ) -> Result<(), String> {
        let updated = self
            .settings
            .update(|s| {
                let entry = s
                    .provider_configs
                    .entry(provider_id.to_string())
                    .or_default();
                entry.hidden_models.retain(|m| m != model_id);
                if !enabled {
                    entry.hidden_models.push(model_id.to_string());
                }
            })
            .map_err(|e| e.to_string())?;
        self.publish_event(AppEvent::SettingsUpdated(updated));
        self.publish_event(AppEvent::ProvidersUpdated(self.providers.list()));
        Ok(())
    }

    pub fn add_custom_model(
        &self,
        provider_id: &str,
        slug: &str,
        display_name: &str,
    ) -> Result<(), String> {
        let slug = slug.trim();
        if slug.is_empty() {
            return Err("Model slug cannot be empty".to_string());
        }
        let label = if display_name.trim().is_empty() {
            slug.to_string()
        } else {
            display_name.trim().to_string()
        };
        let updated = self
            .settings
            .update(|s| {
                let root = s
                    .extra
                    .entry("customModels".to_string())
                    .or_insert_with(|| Value::Object(serde_json::Map::new()));
                if !root.is_object() {
                    *root = Value::Object(serde_json::Map::new());
                }
                if let Some(map) = root.as_object_mut() {
                    let list = map
                        .entry(provider_id.to_string())
                        .or_insert_with(|| Value::Array(Vec::new()));
                    if let Some(arr) = list.as_array_mut() {
                        arr.retain(|item| item.get("slug").and_then(Value::as_str) != Some(slug));
                        arr.push(serde_json::json!({
                            "slug": slug,
                            "displayName": label,
                        }));
                    }
                }
            })
            .map_err(|e| e.to_string())?;
        self.publish_event(AppEvent::SettingsUpdated(updated));
        self.publish_event(AppEvent::ProvidersUpdated(self.providers.list()));
        Ok(())
    }

    pub fn update_provider_config(
        &self,
        provider_id: &str,
        binary_path: String,
        home_dir: String,
        shadow_home: String,
        launch_args: String,
        cwd: &str,
    ) -> Result<(), String> {
        let trimmed_bin = binary_path.trim().to_string();
        let parsed_args: Vec<String> = launch_args
            .split_whitespace()
            .map(str::to_string)
            .collect();
        let updated = self
            .settings
            .update(|s| {
                let entry = s
                    .provider_configs
                    .entry(provider_id.to_string())
                    .or_default();
                entry.binary_path = if trimmed_bin.is_empty() {
                    None
                } else {
                    Some(trimmed_bin.clone())
                };
                entry.extra_args = parsed_args.clone();

                let paths_root = s
                    .extra
                    .entry("providerPaths".to_string())
                    .or_insert_with(|| Value::Object(serde_json::Map::new()));
                if !paths_root.is_object() {
                    *paths_root = Value::Object(serde_json::Map::new());
                }
                if let Some(map) = paths_root.as_object_mut() {
                    map.insert(
                        provider_id.to_string(),
                        serde_json::json!({
                            "homeDir": home_dir.trim(),
                            "shadowHome": shadow_home.trim(),
                        }),
                    );
                }
            })
            .map_err(|e| e.to_string())?;

        if let Some(kind) = ProviderKind::from_instance_id(provider_id) {
            let mut cfg = ProviderInstanceConfig::default_for(kind);
            cfg.instance_id = provider_id.to_string();
            cfg.enabled = !updated.disabled_providers.iter().any(|d| d == provider_id);
            cfg.binary_override = if trimmed_bin.is_empty() {
                None
            } else {
                Some(trimmed_bin)
            };
            cfg.extra_args = parsed_args;
            if let Some(ovr) = updated.provider_configs.get(provider_id) {
                cfg.env = ovr.env.clone();
            }
            self.providers.upsert_instance(cfg);
            let _ = self.providers.refresh_one(provider_id, cwd);
        }
        self.publish_event(AppEvent::SettingsUpdated(updated));
        Ok(())
    }

    pub fn pair_remote_device(
        &self,
        control_plane_url: &str,
        code: &str,
    ) -> Result<String, String> {
        let url = control_plane_url.trim();
        let code = code.trim();
        if url.is_empty() {
            return Err("Control plane URL is required".to_string());
        }
        let uuid = new_uuid_v4().unwrap_or_else(|_| "00000000".to_string());
        let env_id = format!("remote-{}", &uuid[..8.min(uuid.len())]);
        let label = url
            .trim_start_matches("https://")
            .trim_start_matches("http://")
            .trim_end_matches('/')
            .to_string();
        let updated = self
            .settings
            .update(|s| {
                if !s.environments.iter().any(|e| e.endpoint_url.as_deref() == Some(url)) {
                    s.environments.push(crate::config::EnvironmentEntry {
                        id: env_id.clone(),
                        name: if label.is_empty() {
                            "Remote device".to_string()
                        } else {
                            label.clone()
                        },
                        is_local: false,
                        endpoint_url: Some(url.to_string()),
                        device_id: if code.is_empty() {
                            None
                        } else {
                            Some(code.to_string())
                        },
                    });
                }
            })
            .map_err(|e| e.to_string())?;
        self.publish_event(AppEvent::SettingsUpdated(updated));
        Ok(format!("Paired remote environment {label}"))
    }

    /// Discovers skill names from `<cwd>/.agents/skills`, `<cwd>/.claude/skills`, `<cwd>/skills`,
    /// and `~/.agents/skills`.
    pub fn discover_workspace_skills(cwd: Option<&Path>) -> Vec<String> {
        let mut dirs_to_scan = Vec::new();
        if let Some(root) = cwd {
            dirs_to_scan.push(root.join(".agents").join("skills"));
            dirs_to_scan.push(root.join(".claude").join("skills"));
            dirs_to_scan.push(root.join("skills"));
        }
        if let Some(home) = std::env::var_os("HOME")
            .or_else(|| std::env::var_os("USERPROFILE"))
            .map(PathBuf::from)
        {
            dirs_to_scan.push(home.join(".agents").join("skills"));
        }
        let mut seen = std::collections::BTreeSet::new();
        for dir in dirs_to_scan {
            let Ok(entries) = std::fs::read_dir(&dir) else {
                continue;
            };
            for entry in entries.flatten() {
                let path = entry.path();
                if path.is_dir() && path.join("SKILL.md").is_file() {
                    if let Some(name) = path.file_name().and_then(|n| n.to_str()) {
                        seen.insert(name.to_string());
                    }
                } else if path.is_file()
                    && path
                        .extension()
                        .and_then(|e| e.to_str())
                        .is_some_and(|e| e.eq_ignore_ascii_case("md"))
                {
                    if let Some(stem) = path.file_stem().and_then(|n| n.to_str()) {
                        if !stem.eq_ignore_ascii_case("readme") {
                            seen.insert(stem.to_string());
                        }
                    }
                }
            }
        }
        seen.into_iter().collect()
    }

    pub fn start_daemon(&self, config: DaemonConfig) -> Result<(), DaemonError> {
        let mut guard = self.daemon.lock().unwrap_or_else(|e| e.into_inner());
        if let Some(prev) = guard.take() {
            prev.stop();
        }
        let d = DeviceDaemon::start(
            config,
            Arc::clone(&self.orchestrator),
            Arc::clone(&self.executor),
        )?;
        *guard = Some(d);
        Ok(())
    }

    pub fn stop_daemon(&self) {
        let mut guard = self.daemon.lock().unwrap_or_else(|e| e.into_inner());
        if let Some(d) = guard.take() {
            d.stop();
        }
    }

    pub fn shutdown(&self) {
        if self.shutdown_flag.swap(true, Ordering::SeqCst) {
            return;
        }
        self.worker_ctx.cancel();
        self.stop_daemon();
        for summary in self.terminals.list(None) {
            let _ = self.terminals.close(&summary.thread_id, &summary.terminal_id);
        }
        let _ = self.executor.close();
        let _ = self.store.close();
    }
}

impl Drop for AppController {
    fn drop(&mut self) {
        self.shutdown();
    }
}
