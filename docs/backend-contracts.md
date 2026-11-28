# r4code Backend Contracts (`t3code` v0.1.14 Parity)

This document defines the exact public Rust module contracts (types, enums, error types, traits, method signatures, file boundaries, and dependency DAG) for `r4code`'s backend subsystems. Parallel builders implement each module independently against these contracts so `src/app/` and `src/ui/` can bind immediately with zero file collisions.

---

## Global Conventions & Dependency DAG

- **Rust Edition**: 2024 (`rustc 1.100+`), Windows + macOS + Linux compatible.
- **Concurrency model**: Blocking/threaded `Send + Sync` services (`Arc`, `Mutex`/`RwLock`, `std::thread`, `std::sync::mpsc`) — **no `tokio` runtime required**. Long-running operations run on worker threads and push updates via subscriber channels (`Subscription<T>`). Rune's UI thread polls/drains updates or receives wakeups cleanly without blocking frames.
- **Wire / Persistence format**: `#[serde(rename_all = "camelCase")]` with `#[serde(default)]` on every persisted/wire struct for forward compatibility with `t3code` v0.1.14 JSON schemas.
- **State directory**: Default `~/.r4code/` (Windows: `%USERPROFILE%\.r4code\`, overridable via `R4CODE_HOME` or constructor argument for isolated tests).
- **Atomic writes**: JSON files (`settings.json`, `keybindings.json`, `app-state.json`, `projects.json`) write to `<path>.tmp.<pid>.<rand>` and rename atomically.

### Allowed Module Dependency Graph (Acyclic)

```text
Level 0 (no internal deps):  config, workspace, controlplane
Level 1:                     git, terminal, orchestration (existing + extensions)
Level 2:                     projects (uses git::Worktree/t3.json types or path strings, terminal optional via callback)
                             providers (wraps orchestration::cli + orchestration::types)
Level 3:                     daemon (uses controlplane + orchestration + providers)
Level 4:                     app (unified AppController wiring all Level 0-3 services)
Level 5:                     ui (binds ONLY to app + config + orchestration::types + git/projects/terminal/workspace/providers DTOs)
```

Builders MUST NOT introduce cycles across levels.

---

## 1. `src/orchestration/` — Orchestration v2 Parity Extensions

**Owner files**:
- New files: `src/orchestration/lifecycle.rs`, `src/orchestration/pubsub.rs`, `src/orchestration/search.rs`, `src/orchestration/output_hub.rs`
- Additive edits only: `src/orchestration/types.rs`, `src/orchestration/command.rs`, `src/orchestration/event.rs`, `src/orchestration/projection.rs`, `src/orchestration/orchestrator.rs`, `src/orchestration/queue.rs`, `src/orchestration/sqlite/mod.rs`, `src/orchestration/mod.rs`
- Must keep all existing unit tests & `r4code-mcp` passing unchanged.

### 1.1 Additive Fields on `Thread` (`types.rs`)

Add with `#[serde(default, skip_serializing_if = "Option::is_none")]` (or `Vec::is_empty` / `is_false`) so existing serialized events remain 100% backward-compatible:

```rust
// Added to pub struct Thread:
pub pinned_at: Option<DateTime<Utc>>,
pub pin_order_key: Option<String>,
pub active_order_key: Option<String>,
pub snoozed_until: Option<DateTime<Utc>>,       // Some(dt) for timed snooze
pub snoozed_indefinitely: bool,                 // true for indefinite snooze
pub auto_settle_disabled_at: Option<DateTime<Utc>>,
pub unread: bool,
pub tags: Vec<String>,
pub linked_pull_requests: Vec<LinkedPullRequestRef>,
pub linked_issues: Vec<LinkedIssueRef>,
```

Supporting structs:

```rust
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct LinkedPullRequestRef {
    pub provider: String, // "github" | "gitlab" | ...
    pub repository: String,
    pub number: u64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub title: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub url: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub state: Option<String>, // "open" | "closed" | "merged"
    #[serde(default)]
    pub is_draft: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct LinkedIssueRef {
    pub provider: String, // "github" | "linear" | "jira"
    pub key: String,      // "#42" | "ENG-123"
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub title: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub url: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub state: Option<String>,
}
```

### 1.2 New Command Constants & Payloads (`command.rs` + `lifecycle.rs`)

```rust
pub const COMMAND_THREAD_SETTLE: &str = "thread.settle";
pub const COMMAND_THREAD_AUTO_SETTLE: &str = "thread.auto-settle";
pub const COMMAND_THREAD_UNSETTLE: &str = "thread.unsettle";
pub const COMMAND_THREAD_AUTO_SETTLE_SET: &str = "thread.auto-settle.set";
pub const COMMAND_THREAD_SNOOZE: &str = "thread.snooze";
pub const COMMAND_THREAD_UNSNOOZE: &str = "thread.unsnooze";
pub const COMMAND_THREAD_PIN: &str = "thread.pin";
pub const COMMAND_THREAD_UNPIN: &str = "thread.unpin";
pub const COMMAND_THREAD_PIN_REORDER: &str = "thread.pin.reorder";
pub const COMMAND_THREAD_ACTIVE_REORDER: &str = "thread.active.reorder";
pub const COMMAND_THREAD_TAG_SET: &str = "thread.tag.set";
pub const COMMAND_THREAD_VISIT: &str = "thread.visit";
pub const COMMAND_THREAD_MARK_UNREAD: &str = "thread.mark-unread";
pub const COMMAND_THREAD_METADATA_UPDATE: &str = "thread.metadata.update";
pub const COMMAND_THREAD_INTERACTION_MODE_SET: &str = "thread.interaction-mode.set";
pub const COMMAND_THREAD_MODEL_SELECTION_SET: &str = "thread.model-selection.set";
pub const COMMAND_PROVIDER_SESSION_DETACH: &str = "provider-session.detach"; // `/clear`
pub const COMMAND_QUEUED_RUN_EDIT: &str = "queued-run.edit";
pub const COMMAND_QUEUED_RUN_REORDER: &str = "queued-run.reorder";
pub const COMMAND_QUEUED_RUN_START: &str = "queued-run.start";
pub const COMMAND_QUEUED_MESSAGE_PROMOTE_TO_STEER: &str = "queued-message.promote-to-steer";
pub const COMMAND_CHECKPOINT_ROLLBACK: &str = "checkpoint.rollback";
pub const COMMAND_THREAD_MERGE_BACK: &str = "thread.merge_back";
pub const COMMAND_SUBAGENT_STOP: &str = "subagent.stop";
pub const COMMAND_THREAD_STOP: &str = "thread.stop"; // force-stop active runs/subagents

// Additional EffectKind:
pub const EFFECT_CHECKPOINT_ROLLBACK: &str = "checkpoint.rollback";
pub const EFFECT_SUBAGENT_STOP: &str = "subagent.stop";
```

Payload structs (all `#[serde(rename_all = "camelCase")]`, `Clone, Debug, PartialEq, Eq, Serialize, Deserialize, Default`):

```rust
pub struct SnoozeThread {
    pub until: Option<DateTime<Utc>>, // None when indefinite == true
    #[serde(default)]
    pub indefinite: bool,
}
pub struct AutoSettleSetting {
    pub enabled: bool,
}
pub struct ReorderThread {
    pub order_key: String, // fractional/lexicographic key
}
pub struct SetThreadTags {
    pub tags: Vec<String>,
}
pub struct UpdateThreadMetadata {
    pub title: Option<String>,
    pub branch: Option<Option<String>>,
    pub worktree_path: Option<Option<String>>,
}
pub struct InteractionModeChange {
    pub interaction_mode: InteractionMode,
}
pub struct ModelSelectionChange {
    pub model_selection: ModelSelection,
}
pub struct DetachProviderSession {
    pub reason: String, // e.g. "user_clear"
}
pub struct EditQueuedRun {
    pub run_id: RunID,
    pub text: String,
    #[serde(default)]
    pub attachments: Vec<Attachment>,
}
pub struct ReorderQueuedRuns {
    pub run_ids: Vec<RunID>, // desired order of queued runs in thread
}
pub struct StartQueuedRun {
    pub run_id: RunID,
}
pub struct PromoteQueuedToSteer {
    pub run_id: RunID,
    pub target_run_id: RunID,
}
pub struct RollbackCheckpoint {
    pub scope_id: CheckpointScopeID,
    pub checkpoint_id: CheckpointID,
    pub restore_files: bool,
}
pub struct MergeBackThread {
    pub target_thread_id: ThreadID,
    pub summary: String,
}
pub struct StopSubagent {
    pub subagent_id: NodeID,
    pub reason: String,
}
pub struct StopThread {
    pub reason: String,
    #[serde(default)]
    pub force: bool,
}
```

Corresponding `CommandPayload` enum variants map 1:1 to these structs; parameterless commands (`thread.settle`, `thread.auto-settle`, `thread.unsettle`, `thread.unsnooze`, `thread.pin`, `thread.unpin`, `thread.visit`, `thread.mark-unread`) accept `CommandPayload::None`.

New `Event` constants (note most thread events already exist in `event.rs` lines 11-49; add only missing ones):
- `EVENT_THREAD_TAGS_UPDATED = "thread.tags-updated"`
- `EVENT_THREAD_REORDERED = "thread.reordered"`
- `EVENT_THREAD_AUTO_SETTLE_UPDATED = "thread.auto-settle-updated"`
- `EVENT_THREAD_STOPPED = "thread.stopped"`

### 1.3 Live Event Bus (`src/orchestration/pubsub.rs`)

```rust
#[derive(Debug, Clone)]
pub enum OrchestrationNotification {
    EventsCommitted {
        thread_id: ThreadID,
        sequence: u64,
        events: Vec<StoredEvent>,
    },
    ProjectionUpdated {
        thread_id: ThreadID,
        sequence: u64,
    },
    CommandOutput {
        thread_id: ThreadID,
        item_id: TurnItemID,
        frame: CommandOutputFrame,
    },
}

pub struct Subscription<T> {
    id: u64,
    rx: std::sync::mpsc::Receiver<T>,
    unsubscribe: Box<dyn FnOnce() + Send>,
}
impl<T> Subscription<T> {
    pub fn try_recv(&self) -> Result<T, std::sync::mpsc::TryRecvError>;
    pub fn recv_timeout(&self, timeout: std::time::Duration) -> Result<T, std::sync::mpsc::RecvTimeoutError>;
    pub fn drain(&self) -> Vec<T>;
}

pub struct EventBus { /* Arc<Mutex<Vec<(u64, Sender<OrchestrationNotification>)>>> */ }
impl EventBus {
    pub fn new() -> Self;
    pub fn subscribe(&self) -> Subscription<OrchestrationNotification>;
    pub fn publish(&self, notif: OrchestrationNotification);
}
```

Add `pub fn with_event_bus(self, bus: Arc<EventBus>) -> Self` and `pub fn subscribe(&self) -> Option<Subscription<OrchestrationNotification>>` on `Orchestrator`; emit `EventsCommitted` automatically after every successful `commit()` in `dispatch()` and `ingest()`.

### 1.4 Command Output Streaming Hub (`src/orchestration/output_hub.rs`)

Unpersisted bounded tail stream for live tool/shell rows (mirrors `CommandOutputHub.ts`):

```rust
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CommandOutputFrame {
    pub mode: CommandOutputMode, // Replace | Append
    pub data: String,
    pub running: bool,
    pub truncated: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum CommandOutputMode { Replace, Append }

pub struct CommandOutputHub { /* bounded ring buffer per (thread_id, item_id), default 128 KiB */ }
impl CommandOutputHub {
    pub fn new(max_bytes_per_item: usize) -> Self;
    pub fn append(&self, thread_id: &str, item_id: &str, chunk: &str);
    pub fn finish(&self, thread_id: &str, item_id: &str);
    pub fn snapshot(&self, thread_id: &str, item_id: &str) -> Option<CommandOutputFrame>;
    pub fn subscribe(&self, thread_id: &str, item_id: &str) -> Subscription<CommandOutputFrame>;
    pub fn clear_thread(&self, thread_id: &str);
}
```

### 1.5 SQLite Projection Cache & Full-Text Search (`src/orchestration/sqlite/mod.rs` + `search.rs`)

Add two tables in `SqliteStore::migrate()`:
1. `orchestration_projections (thread_id TEXT PRIMARY KEY, sequence INTEGER NOT NULL, project_id TEXT NOT NULL, title TEXT NOT NULL, updated_at TEXT NOT NULL, archived_at TEXT, settled_at TEXT, pinned_at TEXT, deleted_at TEXT, projection_json TEXT NOT NULL)` — updated atomically inside `SqliteStore::commit()` so `snapshot()` and `list()` are O(1) indexed reads instead of replaying every event!
2. `orchestration_search_fts USING fts5(thread_id UNINDEXED, message_id UNINDEXED, title, body, tokenize='unicode61')` — updated on `thread.created`, `thread.metadata-updated`, `message.updated` (supporting exact `"quoted phrase"` queries).

```rust
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ThreadSearchHit {
    pub thread_id: ThreadID,
    pub project_id: ProjectID,
    pub title: String,
    pub message_id: Option<MessageID>,
    pub snippet: String,
    pub rank: i64,
    pub updated_at: DateTime<Utc>,
}

#[derive(Debug, Clone, Default)]
pub struct ThreadSearchQuery {
    pub query: String,
    pub project_id: Option<ProjectID>,
    pub include_archived: bool,
    pub limit: usize,
}

pub trait SearchStore: Send + Sync {
    fn search_threads(&self, query: &ThreadSearchQuery) -> Result<Vec<ThreadSearchHit>, Error>;
    fn search_in_thread(&self, thread_id: &str, query: &str) -> Result<Vec<ThreadSearchHit>, Error>;
}
```

Implement `SearchStore` for both `SqliteStore` (using FTS5) and `MemoryStore` (substring/phrase matcher).

---

## 2. `src/providers/` — Provider Registry, Health, Auth & Catalog

**Owner files**: `src/providers/{mod.rs, types.rs, registry.rs, probe.rs, catalog.rs, usage.rs}`

Wraps `crate::orchestration::cli::Executor` and provides the rich `ServerProvider`-equivalent metadata needed by the UI model picker, composer controls, settings/providers panel, and usage view.

```rust
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum ProviderKind {
    Codex,
    Claude,
    Pi,
    Antigravity, // "agy"
    Fx,
    Cursor,
    OpenCode,
    Grok,
    Kiro,
    Muse,
    AcpRegistry,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum ProviderHealthState { Ready, Warning, Error, Disabled }

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum ProviderAuthStatus { Authenticated, Unauthenticated, Unknown }

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct ProviderAuthInfo {
    pub status: ProviderAuthStatus, // default Unknown
    pub method: Option<String>,     // "oauth" | "api-key" | "cli-session"
    pub label: Option<String>,
    pub email: Option<String>,
    pub endpoint: Option<String>,
    pub can_logout: bool,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct ModelCapabilitiesInfo {
    pub reasoning_efforts: Vec<String>,   // e.g. ["low","medium","high","xhigh"]
    pub default_effort: Option<String>,
    pub supports_fast_mode: bool,
    pub supports_thinking: bool,
    pub supports_images: bool,
    pub context_window: Option<u64>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ProviderModelInfo {
    pub slug: String,
    pub name: String,
    pub short_name: Option<String>,
    pub sub_provider: Option<String>,
    pub is_default: bool,
    pub is_custom: bool,
    pub is_legacy: bool,
    pub badge: Option<String>, // e.g. "new"
    pub capabilities: ModelCapabilitiesInfo,
    pub options: Vec<crate::orchestration::cli::ModelOption>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ProviderSlashCommand {
    pub name: String,
    pub description: Option<String>,
    pub input_hint: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ProviderSnapshot {
    pub instance_id: String,
    pub kind: ProviderKind,
    pub display_name: String,
    pub state: ProviderHealthState,
    pub installed: bool,
    pub binary_path: Option<String>,
    pub version: Option<String>,
    pub status_message: Option<String>,
    pub auth: ProviderAuthInfo,
    pub models: Vec<ProviderModelInfo>,
    pub slash_commands: Vec<ProviderSlashCommand>,
    pub supported_runtime_modes: Vec<String>,
    pub checked_at: DateTime<Utc>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct UsageLimitWindow {
    pub label: String,           // e.g. "5h window", "Weekly"
    pub used_percent: f32,       // 0.0..=100.0
    pub resets_at: Option<DateTime<Utc>>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ProviderUsageSnapshot {
    pub instance_id: String,
    pub kind: ProviderKind,
    pub windows: Vec<UsageLimitWindow>,
    pub total_input_tokens: u64,
    pub total_output_tokens: u64,
    pub estimated_cost_usd: f64,
    pub updated_at: DateTime<Utc>,
}

#[derive(Debug, thiserror::Error)] // or manual Display + Error if avoiding thiserror
pub enum ProviderRegistryError {
    NotFound(String),
    ProbeFailed(String),
    AuthFailed(String),
}
```

Public service API (`registry.rs`):

```rust
pub struct ProviderRegistry { /* wraps Arc<cli::Executor>, cached Vec<ProviderSnapshot>, subscriber list */ }

impl ProviderRegistry {
    pub fn new(executor: Arc<crate::orchestration::cli::Executor>) -> Self;
    /// Probes installed CLIs (codex, claude, pi, agy, fx, cursor, opencode, etc.) on a background thread or synchronously.
    pub fn refresh_all(&self, cwd: &str) -> Vec<ProviderSnapshot>;
    pub fn refresh_one(&self, instance_id: &str, cwd: &str) -> Result<ProviderSnapshot, ProviderRegistryError>;
    pub fn list(&self) -> Vec<ProviderSnapshot>;
    pub fn get(&self, instance_id: &str) -> Option<ProviderSnapshot>;
    pub fn set_enabled(&self, instance_id: &str, enabled: bool);
    /// Launches CLI login command (e.g. `codex login`, `claude login`) or returns auth URL.
    pub fn start_login(&self, instance_id: &str) -> Result<String, ProviderRegistryError>;
    pub fn logout(&self, instance_id: &str) -> Result<(), ProviderRegistryError>;
    pub fn usage_summary(&self, orchestrator: &crate::orchestration::Orchestrator) -> Vec<ProviderUsageSnapshot>;
    pub fn subscribe(&self) -> crate::orchestration::pubsub::Subscription<Vec<ProviderSnapshot>>;
}
```

**Notes for builder**:
- `codex`, `claude`, `pi`, `agy`, `fx` map directly to the 5 working `orchestration::cli` adapters (`Executor::register_defaults`).
- `cursor`, `opencode`, `grok`, `kiro`, `muse`, `acp-registry` must be represented in `ProviderKind` and probed via `resolve_provider_binary` + `--version`; ACP-compatible binaries can optionally register an `ACPAdapter` instance on `Executor`.
- Fallback static model catalogs (Claude Sonnet/Opus/Haiku, Codex GPT-5.x, Pi, Agy, Fx) ensure the model picker renders accurate models & reasoning efforts even before/when a CLI is offline.

---

## 3. `src/projects/` — Projects, `t3.json`, Worktree Hooks & Scripts

**Owner files**: `src/projects/{mod.rs, types.rs, store.rs, t3_file.rs, scripts.rs, editor.rs}`

```rust
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum ProjectScriptIcon { Play, Test, Lint, Configure, Build, Debug }

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ProjectScript {
    pub id: String,
    pub name: String,
    pub command: String,
    pub icon: ProjectScriptIcon,
    #[serde(default)]
    pub run_on_worktree_create: bool,
    #[serde(default)]
    pub run_on_settle: bool,
    #[serde(default)]
    pub stop_on_settle: bool,
    #[serde(default = "default_true")]
    pub r#async: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub preview_url: Option<String>,
    #[serde(default)]
    pub auto_open_preview: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TrackedFolder {
    pub path: String,
    pub name: String,
    #[serde(default)]
    pub discovered: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "camelCase")]
pub enum ProjectIcon {
    Lucide { name: String, color: String },
    Emoji { emoji: String },
    Monogram { text: String, color: String },
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "kebab-case")]
pub enum ThreadEnvMode { #[default] Local, Worktree }

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "kebab-case")]
pub enum WorktreeSubmodules { #[default] Recursive, TopLevel, None }

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Project {
    pub id: String,
    pub title: String,
    pub workspace_root: String,
    pub repository_key: Option<String>, // normalized remote URL identity for grouping
    pub favicon_path: Option<String>,
    pub project_icon: Option<ProjectIcon>,
    pub default_model_selection: Option<crate::orchestration::types::ModelSelection>,
    pub default_thread_env_mode: Option<ThreadEnvMode>,
    pub auto_pull: bool,
    pub scripts: Vec<ProjectScript>,
    pub tracked_folders: Vec<TrackedFolder>,
    pub is_scratch: bool,
    pub pinned_at: Option<DateTime<Utc>>,
    pub archived_at: Option<DateTime<Utc>>,
    pub created_at: DateTime<Utc>,
    pub updated_at: DateTime<Utc>,
    pub deleted_at: Option<DateTime<Utc>>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct T3ProjectFile {
    pub icon_path: Option<String>,
    pub default_thread_env_mode: Option<ThreadEnvMode>,
    pub worktree_submodules: Option<WorktreeSubmodules>,
    #[serde(default)]
    pub ignore_repositories: Vec<String>,
    pub worktree_sparse_patterns_path: Option<String>,
    #[serde(default)]
    pub scripts: Vec<ProjectScript>,
}

#[derive(Debug, Clone, Default)]
pub struct CreateProjectInput {
    pub title: Option<String>, // defaults to workspace_root basename
    pub workspace_root: String,
    pub create_if_missing: bool,
    pub default_model_selection: Option<crate::orchestration::types::ModelSelection>,
    pub default_thread_env_mode: Option<ThreadEnvMode>,
    pub scripts: Vec<ProjectScript>,
}

#[derive(Debug, Clone, Default)]
pub struct UpdateProjectInput {
    pub title: Option<String>,
    pub workspace_root: Option<String>,
    pub default_model_selection: Option<Option<crate::orchestration::types::ModelSelection>>,
    pub default_thread_env_mode: Option<Option<ThreadEnvMode>>,
    pub auto_pull: Option<bool>,
    pub project_icon: Option<Option<ProjectIcon>>,
    pub favicon_path: Option<Option<String>>,
    pub scripts: Option<Vec<ProjectScript>>,
    pub tracked_folders: Option<Vec<TrackedFolder>>,
    pub pinned: Option<bool>,
    pub archived: Option<bool>,
}
```

Public service API (`store.rs`, `t3_file.rs`, `scripts.rs`, `editor.rs`):

```rust
pub struct ProjectStore { /* SQLite or atomic JSON in state_dir/projects.json + RwLock */ }
impl ProjectStore {
    pub fn open(path: &Path) -> Result<Self, ProjectError>;
    pub fn in_memory() -> Self;
    pub fn list(&self) -> Vec<Project>;
    pub fn get(&self, id: &str) -> Option<Project>;
    pub fn find_by_workspace_root(&self, root: &str) -> Option<Project>;
    pub fn create(&self, input: CreateProjectInput) -> Result<Project, ProjectError>;
    pub fn update(&self, id: &str, input: UpdateProjectInput) -> Result<Project, ProjectError>;
    pub fn delete(&self, id: &str) -> Result<(), ProjectError>;
    pub fn ensure_scratch(&self, scratch_root: &Path) -> Result<Project, ProjectError>;
    /// Reads `<workspace_root>/t3.json` if present; invalid JSON logs warning and returns Ok(None).
    pub fn load_t3_file(workspace_root: &Path) -> Result<Option<T3ProjectFile>, ProjectError>;
    /// Merges stored project scripts with checked-in `t3.json` scripts.
    pub fn effective_scripts(&self, project_id: &str) -> Vec<ProjectScript>;
    /// Auto-discovers nested git repositories inside `workspace_root` (up to depth 2).
    pub fn discover_tracked_folders(workspace_root: &Path, ignore: &[String]) -> Vec<TrackedFolder>;
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum EditorKind { Cursor, VsCode, Zed, Windsurf, Finder, Terminal, Custom }

pub fn detect_installed_editors() -> Vec<EditorKind>;
pub fn open_in_editor(editor: EditorKind, path: &Path, line: Option<u32>, custom_cmd: Option<&str>) -> Result<(), ProjectError>;

/// Runs lifecycle scripts (`runOnWorktreeCreate`, `runOnSettle`) and streams stdout/stderr via callback.
pub struct ScriptRunHandle { pub script_id: String, pub pid: Option<u32> }
pub fn run_project_script(
    script: &ProjectScript,
    cwd: &Path,
    extra_env: &[(String, String)],
    on_output: Box<dyn Fn(&str) + Send + Sync>,
    on_exit: Box<dyn Fn(Option<i32>) + Send + Sync>,
) -> Result<ScriptRunHandle, ProjectError>;
```

---

## 4. `src/git/` — Git / VCS, Diffs, Worktrees, Checkpoints & PRs

**Owner files**: `src/git/{mod.rs, types.rs, runner.rs, service.rs, diff.rs, checkpoint.rs, watcher.rs, pr.rs}`

Uses safe `std::process::Command` invocation of `git` (and `gh` for PRs/issues) with argument arrays (never shell interpolation), bounded output caps, and Windows `CREATE_NO_WINDOW` flag to prevent console flash.

```rust
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct WorkingTreeFileStat {
    pub path: String,
    pub previous_path: Option<String>,
    pub status: FileGitStatus, // Modified | Added | Deleted | Renamed | Untracked | Conflicted
    pub staged: bool,
    pub unstaged: bool,
    pub insertions: u32,
    pub deletions: u32,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "kebab-case")]
pub enum FileGitStatus { #[default] Modified, Added, Deleted, Renamed, Untracked, Conflicted }

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct VcsStatus {
    pub is_repo: bool,
    pub repo_root: Option<String>,
    pub branch: Option<String>,
    pub is_default_branch: bool,
    pub has_primary_remote: bool,
    pub has_upstream: bool,
    pub ahead_count: u32,
    pub behind_count: u32,
    pub files: Vec<WorkingTreeFileStat>,
    pub total_insertions: u32,
    pub total_deletions: u32,
    pub branch_base_ref: Option<String>,
    pub branch_insertions: u32,
    pub branch_deletions: u32,
    pub pr: Option<PullRequestSummary>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct GitBranchRef {
    pub name: String,
    pub is_remote: bool,
    pub remote_name: Option<String>,
    pub upstream_ref: Option<String>,
    pub current: bool,
    pub is_default: bool,
    pub worktree_path: Option<String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum DiffSourceKind { WorkingTree, BranchRange, Commit }

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DiffFileSummary {
    pub path: String,
    pub previous_path: Option<String>,
    pub change_type: DiffChangeType, // Change | RenamePure | RenameChanged | New | Deleted
    pub additions: u32,
    pub deletions: u32,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum DiffChangeType { Change, RenamePure, RenameChanged, New, Deleted }

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DiffPreview {
    pub source_kind: DiffSourceKind,
    pub title: String,
    pub base_ref: Option<String>,
    pub head_ref: Option<String>,
    pub merge_base: Option<String>,
    pub files: Vec<DiffFileSummary>,
    pub unified_diff: String,
    pub truncated: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DiffFileContents {
    pub old_contents: String,
    pub new_contents: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct BranchCommitInfo {
    pub sha: String,
    pub subject: String,
    pub committed_at: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum GitStackedAction { Commit, Push, CreatePr, CommitPush, CommitPushPr }

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct StackedActionInput {
    pub cwd: PathBuf,
    pub action: GitStackedAction,
    pub commit_message: Option<String>,
    pub feature_branch: Option<String>,
    pub file_paths: Option<Vec<String>>,
    pub pr_title: Option<String>,
    pub pr_body: Option<String>,
    pub pr_draft: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct StackedActionResult {
    pub branch_created: Option<String>,
    pub commit_sha: Option<String>,
    pub pushed: bool,
    pub pr_url: Option<String>,
    pub pr_number: Option<u64>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct WorktreeInfo {
    pub path: PathBuf,
    pub branch: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PullRequestSummary {
    pub number: u64,
    pub title: String,
    pub url: String,
    pub base_branch: String,
    pub head_branch: String,
    pub state: String, // "open" | "closed" | "merged"
    pub is_draft: bool,
    pub checks_status: Option<String>, // "passing" | "failing" | "pending"
}
```

Public service API (`service.rs`, `diff.rs`, `checkpoint.rs`, `watcher.rs`, `pr.rs`):

```rust
pub struct GitService;
impl GitService {
    pub fn status(cwd: &Path, include_remote: bool) -> Result<VcsStatus, GitError>;
    pub fn init(cwd: &Path) -> Result<(), GitError>;
    pub fn list_branches(cwd: &Path, query: Option<&str>) -> Result<Vec<GitBranchRef>, GitError>;
    pub fn create_branch(cwd: &Path, name: &str, switch: bool) -> Result<(), GitError>;
    pub fn switch_branch(cwd: &Path, name: &str) -> Result<(), GitError>;
    pub fn stage_files(cwd: &Path, paths: &[String]) -> Result<(), GitError>;
    pub fn unstage_files(cwd: &Path, paths: &[String]) -> Result<(), GitError>;
    pub fn discard_files(cwd: &Path, paths: &[String]) -> Result<(), GitError>;
    pub fn commit(cwd: &Path, message: &str, file_paths: Option<&[String]>) -> Result<String, GitError>;
    pub fn push(cwd: &Path, set_upstream: bool) -> Result<(), GitError>;
    pub fn pull(cwd: &Path) -> Result<bool, GitError>; // true if pulled, false if up-to-date
    pub fn run_stacked_action(input: &StackedActionInput) -> Result<StackedActionResult, GitError>;
    pub fn create_worktree(repo_cwd: &Path, branch: &str, base_ref: Option<&str>, target_dir: &Path) -> Result<WorktreeInfo, GitError>;
    pub fn remove_worktree(repo_cwd: &Path, worktree_path: &Path, force: bool) -> Result<(), GitError>;
    pub fn list_worktrees(repo_cwd: &Path) -> Result<Vec<WorktreeInfo>, GitError>;
    // Diff & review
    pub fn diff_preview(cwd: &Path, kind: DiffSourceKind, base_ref: Option<&str>, commit_sha: Option<&str>, ignore_ws: bool) -> Result<DiffPreview, GitError>;
    pub fn diff_file_contents(cwd: &Path, kind: DiffSourceKind, base_ref: Option<&str>, head_ref: Option<&str>, old_path: &str, new_path: &str) -> Result<DiffFileContents, GitError>;
    pub fn branch_commits(cwd: &Path, base_ref: Option<&str>, limit: usize) -> Result<Vec<BranchCommitInfo>, GitError>;
    // PRs via `gh` CLI (gracefully returns Ok(None)/Err(Unavailable) if `gh` missing)
    pub fn current_branch_pr(cwd: &Path) -> Result<Option<PullRequestSummary>, GitError>;
    pub fn list_prs(cwd: &Path, state: &str, limit: usize) -> Result<Vec<PullRequestSummary>, GitError>;
    pub fn create_pr(cwd: &Path, title: &str, body: &str, base: Option<&str>, draft: bool) -> Result<PullRequestSummary, GitError>;
}

/// Git-ref-backed checkpoints under `refs/t3code/checkpoints/<thread>/<turn>` (matching t3code CheckpointStore).
pub struct CheckpointStore;
impl CheckpointStore {
    pub fn capture(cwd: &Path, checkpoint_ref: &str) -> Result<String, GitError>; // returns commit SHA
    pub fn diff(cwd: &Path, from_ref: &str, to_ref: &str, ignore_ws: bool) -> Result<String, GitError>;
    pub fn restore(cwd: &Path, checkpoint_ref: &str) -> Result<(), GitError>;
    pub fn delete_refs(cwd: &Path, refs: &[String]) -> Result<(), GitError>;
}

/// Debounced watcher that polls/watches `.git/HEAD` + `.git/index` and emits fresh `VcsStatus`.
pub struct VcsStatusWatcher { /* background thread + subscriber map by cwd */ }
impl VcsStatusWatcher {
    pub fn new() -> Self;
    pub fn watch(&self, cwd: PathBuf) -> crate::orchestration::pubsub::Subscription<VcsStatus>;
    pub fn trigger_refresh(&self, cwd: &Path);
}
```

---

## 5. `src/terminal/` — Multi-Session PTY Manager & VT Screen Buffer

**Owner files**: `src/terminal/{mod.rs, types.rs, screen.rs, session.rs, manager.rs}`

Uses `portable-pty` (ConPTY on Windows, `openpty` on Unix) + `vt100` (or the VT crate chosen in Wave 1 `Cargo.toml`) so Rune's terminal viewport can render styled cells directly with cursor, colors, selection, and scrollback.

```rust
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum TerminalStatus { Starting, Running, Exited, Error }

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TerminalSummary {
    pub thread_id: String,
    pub terminal_id: String, // e.g. "term-1"
    pub cwd: String,
    pub label: String,
    pub status: TerminalStatus,
    pub pid: Option<u32>,
    pub exit_code: Option<i32>,
    pub has_running_subprocess: bool,
    pub cols: u16,
    pub rows: u16,
    pub updated_at: DateTime<Utc>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TermColor { Default, Indexed(u8), Rgb(u8, u8, u8) }

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TermCell {
    pub ch: char,
    pub fg: TermColor,
    pub bg: TermColor,
    pub bold: bool,
    pub italic: bool,
    pub underline: bool,
    pub inverse: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TerminalScreenSnapshot {
    pub cols: u16,
    pub rows: u16,
    pub cursor_row: u16,
    pub cursor_col: u16,
    pub cursor_visible: bool,
    pub lines: Vec<Vec<TermCell>>, // visible rows
    pub plain_lines: Vec<String>,  // convenience text lines for copy/find/tests
    pub scrollback_len: usize,
    pub title: Option<String>,
    pub sequence: u64,
}

#[derive(Debug, Clone)]
pub enum TerminalEvent {
    Output { thread_id: String, terminal_id: String, sequence: u64 },
    MetadataChanged(TerminalSummary),
    Closed { thread_id: String, terminal_id: String },
}

#[derive(Debug, Clone)]
pub struct OpenTerminalInput {
    pub thread_id: String,
    pub terminal_id: String,
    pub cwd: PathBuf,
    pub cols: u16,              // default 120
    pub rows: u16,              // default 30
    pub shell: Option<String>,  // defaults to $SHELL on Unix, pwsh/powershell/cmd on Windows
    pub env: Vec<(String, String)>,
    pub initial_command: Option<String>,
}

pub struct TerminalManager { /* Mutex<HashMap<(thread_id, terminal_id), Arc<TerminalSession>>> + pubsub */ }
impl TerminalManager {
    pub fn new() -> Self;
    pub fn open(&self, input: OpenTerminalInput) -> Result<TerminalSummary, TerminalError>;
    pub fn write(&self, thread_id: &str, terminal_id: &str, bytes: &[u8]) -> Result<(), TerminalError>;
    pub fn resize(&self, thread_id: &str, terminal_id: &str, cols: u16, rows: u16) -> Result<(), TerminalError>;
    pub fn clear(&self, thread_id: &str, terminal_id: &str) -> Result<(), TerminalError>;
    pub fn close(&self, thread_id: &str, terminal_id: &str) -> Result<(), TerminalError>;
    pub fn close_thread(&self, thread_id: &str);
    pub fn list(&self, thread_id: Option<&str>) -> Vec<TerminalSummary>;
    pub fn screen(&self, thread_id: &str, terminal_id: &str, scroll_offset: usize) -> Result<TerminalScreenSnapshot, TerminalError>;
    pub fn subscribe(&self) -> crate::orchestration::pubsub::Subscription<TerminalEvent>;
}
```

---

## 6. `src/workspace/` — File Tree, Fuzzy Search, Content Grep, Preview, Attachments & Watcher

**Owner files**: `src/workspace/{mod.rs, types.rs, tree.rs, search.rs, files.rs, attachments.rs, watcher.rs}`

Uses `ignore` (gitignore-aware walking), `regex` (content grep), and `notify` (debounced filesystem watching). All path operations MUST canonicalize and reject path traversal outside `cwd`.

```rust
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum EntryKind { File, Directory }

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct WorkspaceEntry {
    pub path: String, // forward-slash relative to workspace root
    pub name: String,
    pub kind: EntryKind,
    pub ignored: bool,
    pub size_bytes: Option<u64>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SearchEntriesInput {
    pub cwd: PathBuf,
    pub query: String,
    pub limit: usize, // default 100, cap 200
    pub kind: Option<EntryKind>,
    pub image_only: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SearchContentsInput {
    pub cwd: PathBuf,
    pub query: String,
    pub limit: usize, // default 200, cap 500
    pub case_sensitive: bool,
    pub whole_word: bool,
    pub use_regex: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ContentMatch {
    pub path: String,
    pub line_number: usize, // 1-based
    pub line_content: String,
    pub match_ranges: Vec<(usize, usize)>, // byte/char ranges in line_content
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ContentSearchResult {
    pub matches: Vec<ContentMatch>,
    pub truncated: bool,
    pub regex_fallback_error: Option<String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum FilePreviewKind { Text, Markdown, Image, Binary }

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct FileReadResult {
    pub path: String,
    pub mime_type: String,
    pub preview_kind: FilePreviewKind,
    pub size_bytes: u64,
    pub text: Option<String>, // populated for Text/Markdown up to max_bytes (default 2 MiB)
    pub truncated: bool,
}

#[derive(Debug, Clone)]
pub struct WorkspaceWatchEvent {
    pub cwd: PathBuf,
    pub changed_paths: Vec<String>,
}

pub struct WorkspaceFs;
impl WorkspaceFs {
    pub fn list_entries(cwd: &Path, rel_dir: Option<&str>) -> Result<Vec<WorkspaceEntry>, WorkspaceError>;
    pub fn list_ignored_files(cwd: &Path, query: Option<&str>, limit: usize) -> Result<Vec<WorkspaceEntry>, WorkspaceError>;
    pub fn search_entries(input: &SearchEntriesInput) -> Result<(Vec<WorkspaceEntry>, bool), WorkspaceError>;
    pub fn search_contents(input: &SearchContentsInput) -> Result<ContentSearchResult, WorkspaceError>;
    pub fn read_file(cwd: &Path, rel_path: &str, max_bytes: usize) -> Result<FileReadResult, WorkspaceError>;
    pub fn write_file(cwd: &Path, rel_path: &str, contents: &str) -> Result<(), WorkspaceError>;
    pub fn detect_mime(path: &Path, header: &[u8]) -> (String, FilePreviewKind);
}

/// Manages `~/.r4code/attachments/<id>-<sanitized_name>` blobs for composer image/file attachments.
pub struct AttachmentStore { root: PathBuf }
impl AttachmentStore {
    pub fn new(root: PathBuf) -> Result<Self, WorkspaceError>;
    pub fn save_bytes(&self, name: &str, mime_type: &str, bytes: &[u8]) -> Result<crate::orchestration::types::Attachment, WorkspaceError>;
    pub fn import_file(&self, source_path: &Path) -> Result<crate::orchestration::types::Attachment, WorkspaceError>;
    pub fn resolve_path(&self, attachment_id: &str) -> Option<PathBuf>;
    pub fn delete(&self, attachment_id: &str) -> Result<(), WorkspaceError>;
}

pub struct WorkspaceWatcher { /* notify::RecommendedWatcher + debounce thread */ }
impl WorkspaceWatcher {
    pub fn new(debounce: std::time::Duration) -> Self;
    pub fn watch(&self, cwd: PathBuf) -> Result<crate::orchestration::pubsub::Subscription<WorkspaceWatchEvent>, WorkspaceError>;
}
```

---

## 7. `src/config/` — Settings, Keybindings & Persisted App/UI State

**Owner files**: `src/config/{mod.rs, settings.rs, keybindings.rs, app_state.rs}`

### 7.1 `SettingsStore` (`settings.rs`)

Persisted atomically at `~/.r4code/settings.json`:

```rust
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "kebab-case")]
pub enum ThemeId { #[default] Stock, T3Chat, Grove, Ocean, Ember, Iris }

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "kebab-case")]
pub enum AppearanceMode { #[default] System, Dark, Light }

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "kebab-case")]
pub enum DiffLayout { #[default] Stacked, Split }

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "kebab-case")]
pub enum ChatWidth { #[default] Comfortable, Wide, Full }

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub enum ToolCallVisibility { #[default] ShowAll, HideSuccessful, HideAll, Zen }

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum SidebarGroupingMode { #[default] Repository, RepositoryPath, Separate }

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "kebab-case")]
pub enum SidebarViewMode { #[default] Inbox, Folders }

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ModelFavorite { pub provider: String, pub model: String }

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct EnvironmentEntry {
    pub id: String,
    pub name: String,
    pub is_local: bool,
    pub endpoint_url: Option<String>,
    pub device_id: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Settings {
    #[serde(default)] pub theme: ThemeId,
    #[serde(default)] pub appearance: AppearanceMode,
    #[serde(default = "default_100")] pub contrast: u8,         // 50..=200
    #[serde(default = "default_14")] pub interface_font_size: u8, // 12..=20
    #[serde(default = "default_14")] pub prompt_font_size: u8,
    #[serde(default = "default_13")] pub code_font_size: u8,
    #[serde(default = "default_12")] pub terminal_font_size: u8,
    #[serde(default)] pub font_family: Option<String>,
    #[serde(default)] pub mono_font_family: Option<String>,
    #[serde(default)] pub chat_width: ChatWidth,
    #[serde(default)] pub diff_layout: DiffLayout,
    #[serde(default)] pub tool_call_visibility: ToolCallVisibility,
    #[serde(default)] pub sidebar_grouping: SidebarGroupingMode,
    #[serde(default)] pub sidebar_view_mode: SidebarViewMode,
    #[serde(default = "default_7")] pub auto_settle_after_days: u16,
    #[serde(default)] pub default_runtime_mode: String, // "approval-required" | "auto-accept-edits" | "auto" | "full-access"
    #[serde(default)] pub default_thread_env_mode: crate::projects::ThreadEnvMode, // or String if Level 0
    #[serde(default)] pub favorite_editor: String,
    #[serde(default)] pub model_favorites: Vec<ModelFavorite>,
    #[serde(default)] pub disabled_providers: Vec<String>,
    #[serde(default)] pub environments: Vec<EnvironmentEntry>,
    #[serde(default)] pub extra: BTreeMap<String, serde_json::Value>, // forward-compatible bag
}
```
*(Important: To preserve Level 0 zero-dependency purity, `default_thread_env_mode` in `config::Settings` should be a `String` `"local" | "worktree"` or local `EnvModeSetting` enum rather than importing `crate::projects`.)*

```rust
pub struct SettingsStore { /* path + RwLock<Settings> */ }
impl SettingsStore {
    pub fn open(path: &Path) -> Result<Self, ConfigError>;
    pub fn in_memory(initial: Settings) -> Self;
    pub fn get(&self) -> Settings;
    pub fn update<F: FnOnce(&mut Settings)>(&self, f: F) -> Result<Settings, ConfigError>;
    pub fn reset_defaults(&self) -> Result<Settings, ConfigError>;
}
```

### 7.2 `KeybindingsStore` (`keybindings.rs`)

Persisted at `~/.r4code/keybindings.json`, merged over t3code defaults (`mod+k`, `mod+b`, `mod+j`, `mod+n`, `mod+alt+b`, `mod+alt+e`, `mod+shift+b`, `mod+p`, `mod+shift+f`, `mod+f`, `mod+u`, `mod+1..9`, `mod+[`/`mod+]`, `mod+z`, `script.<id>.run`):

```rust
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct KeybindingRule {
    pub key: String,     // e.g. "mod+k", "mod+shift+b"
    pub command: String, // e.g. "commandPalette.toggle"
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub when: Option<String>, // boolean expr: "composerFocus && !modalOpen"
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ParsedShortcut {
    pub key: String,
    pub mod_key: bool,
    pub ctrl: bool,
    pub alt: bool,
    pub shift: bool,
    pub meta: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum WhenExpr {
    Ident(String),
    Not(Box<WhenExpr>),
    And(Box<WhenExpr>, Box<WhenExpr>),
    Or(Box<WhenExpr>, Box<WhenExpr>),
}

pub struct KeybindingsStore { /* path + RwLock<Vec<KeybindingRule>> */ }
impl KeybindingsStore {
    pub fn default_rules() -> Vec<KeybindingRule>;
    pub fn open(path: &Path) -> Result<Self, ConfigError>;
    pub fn resolved(&self) -> Vec<(ParsedShortcut, String, Option<WhenExpr>)>;
    pub fn upsert(&self, rule: KeybindingRule) -> Result<(), ConfigError>;
    pub fn remove(&self, command: &str, key: &str) -> Result<(), ConfigError>;
    pub fn match_event(&self, shortcut: &ParsedShortcut, active_contexts: &HashSet<String>) -> Option<String>;
}
```

### 7.3 `AppStateStore` (`app_state.rs`)

Persisted at `~/.r4code/app-state.json` (debounced/atomic):

```rust
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PersistedAppState {
    pub active_environment_id: Option<String>,
    pub active_project_id: Option<String>,
    pub active_thread_id: Option<String>,
    pub sidebar_open: bool,
    pub sidebar_width: f32,           // default 260.0
    pub right_panel_open: bool,
    pub right_panel_width: f32,       // default 540.0
    pub right_panel_maximized: bool,
    pub thread_details_open: bool,
    pub terminal_drawer_open: bool,
    pub terminal_drawer_height: f32,  // default 260.0
    pub recent_project_ids: Vec<String>,
    pub collapsed_project_ids: Vec<String>,
    pub composer_drafts: BTreeMap<String, String>, // thread_id -> draft text
    pub stashed_prompts: BTreeMap<String, String>,
}
```

---

## 8. `src/daemon/` & `src/app/` — Device Daemon & Unified `AppController`

### 8.1 `src/daemon/` (`mod.rs`, `heartbeat.rs`, `server.rs`, `remote_client.rs`)

Wires the existing `src/controlplane/` library into a runnable background daemon (optional for local-only GUI startup, required for Tailscale remote access):

```rust
#[derive(Debug, Clone)]
pub struct DaemonConfig {
    pub control_plane_url: String,
    pub state_dir: PathBuf,
    pub bind_addr: String, // e.g. "127.0.0.1:7420" or Tailscale IP:7420
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum DaemonStatus { Stopped, Unpaired, Running { device_id: String, bind_addr: String }, Revoked, Error(String) }

pub struct DeviceDaemon { /* background heartbeat thread + tiny_http/std::net TcpListener guarded by controlplane::DeviceAuthorizer */ }
impl DeviceDaemon {
    pub fn start(
        config: DaemonConfig,
        orchestrator: Arc<crate::orchestration::Orchestrator>,
        executor: Arc<crate::orchestration::cli::Executor>,
    ) -> Result<Self, DaemonError>;
    pub fn status(&self) -> DaemonStatus;
    pub fn stop(&self);
}
```

### 8.2 `src/app/` (`mod.rs`, `controller.rs`, `events.rs`, `host_resources.rs`, `scenes.rs`)

Single clean facade that `src/ui/` interacts with — so UI modules never manage threads, SQLite connections, or CLI process handles directly.

```rust
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct HostResourceMetrics {
    pub cpu_percent: f32,
    pub memory_used_bytes: u64,
    pub memory_total_bytes: u64,
    pub disk_free_bytes: u64,
    pub disk_total_bytes: u64,
    pub pressure_warning: Option<String>,
}

#[derive(Debug, Clone)]
pub enum AppEvent {
    Orchestration(crate::orchestration::pubsub::OrchestrationNotification),
    ProvidersUpdated(Vec<crate::providers::ProviderSnapshot>),
    ProjectsUpdated(Vec<crate::projects::Project>),
    VcsStatusUpdated { cwd: PathBuf, status: crate::git::VcsStatus },
    Terminal(crate::terminal::TerminalEvent),
    WorkspaceChanged(crate::workspace::WorkspaceWatchEvent),
    SettingsUpdated(crate::config::Settings),
    HostResources(HostResourceMetrics),
    Toast { level: ToastLevel, title: String, detail: Option<String> },
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ToastLevel { Info, Success, Warning, Error }

pub struct AppController {
    pub orchestrator: Arc<crate::orchestration::Orchestrator>,
    pub store: Arc<crate::orchestration::sqlite::SqliteStore>,
    pub executor: Arc<crate::orchestration::cli::Executor>,
    pub outbox_worker: Option<Arc<crate::orchestration::outbox::EffectWorker>>,
    pub output_hub: Arc<crate::orchestration::output_hub::CommandOutputHub>,
    pub providers: Arc<crate::providers::ProviderRegistry>,
    pub projects: Arc<crate::projects::ProjectStore>,
    pub vcs_watcher: Arc<crate::git::VcsStatusWatcher>,
    pub terminals: Arc<crate::terminal::TerminalManager>,
    pub attachments: Arc<crate::workspace::AttachmentStore>,
    pub workspace_watcher: Arc<crate::workspace::WorkspaceWatcher>,
    pub settings: Arc<crate::config::SettingsStore>,
    pub keybindings: Arc<crate::config::KeybindingsStore>,
    pub app_state: Arc<crate::config::AppStateStore>,
}

impl AppController {
    pub fn open_local(state_dir: PathBuf) -> Result<Arc<Self>, String>;
    pub fn in_memory_for_tests() -> Arc<Self>;
    /// Multiplexed event stream for Rune's UI state bridge.
    pub fn subscribe(&self) -> crate::orchestration::pubsub::Subscription<AppEvent>;
    /// High-level UI actions (dispatches orchestration commands + triggers outbox/effects asynchronously).
    pub fn create_thread(&self, project_id: &str, title: &str, model: ModelSelection, env_mode: ThreadEnvMode) -> Result<ThreadID, String>;
    pub fn send_message(&self, thread_id: &str, text: &str, attachments: Vec<Attachment>, mode: DispatchMode) -> Result<(), String>;
    pub fn interrupt_active_run(&self, thread_id: &str) -> Result<(), String>;
    pub fn respond_runtime_request(&self, thread_id: &str, req_id: &str, decision: Option<String>, feedback: Option<String>, answers: BTreeMap<String, Value>) -> Result<(), String>;
    pub fn host_resources(&self) -> HostResourceMetrics;
    pub fn shutdown(&self);
}
```

---

## 9. Builder Ownership & Verification Checklist

| Builder Stream | Exclusive Owned Paths | Required Unit Tests |
|---|---|---|
| **B1: Orchestration v2 Ext** | `src/orchestration/{lifecycle,pubsub,search,output_hub}.rs` + additive edits in `src/orchestration/{types,command,event,projection,orchestrator,queue,sqlite/mod,mod}.rs` | All new commands + replay roundtrip + EventBus fanout + SQLite projection cache + FTS5 quoted phrase search + CommandOutputHub cap |
| **B2: Config** | `src/config/{mod,settings,keybindings,app_state}.rs` | Atomic save/reload, default keybinding parsing, `when` AST evaluator, app state persistence |
| **B3: Workspace** | `src/workspace/{mod,types,tree,search,files,attachments,watcher}.rs` | Path-traversal rejection, gitignore-respecting fuzzy search, regex/case/whole-word grep, attachment save/resolve/delete |
| **B4: Git / Checkpoints / PR** | `src/git/{mod,types,runner,service,diff,checkpoint,watcher,pr}.rs` | Real temp-repo `git init` tests: status, stage/unstage, commit, branch create/switch, worktree create/remove, working-tree/branch-range/commit diffs, checkpoint capture/diff/restore |
| **B5: Projects** | `src/projects/{mod,types,store,t3_file,scripts,editor}.rs` | CRUD/pin/archive/scratch persistence, `t3.json` valid & invalid handling, nested repo discovery, script execution |
| **B6: Terminal / PTY** | `src/terminal/{mod,types,screen,session,manager}.rs` | Open/write/read echoed output on current OS shell, resize, clear, close, multi-session isolation |
| **B7: Providers** | `src/providers/{mod,types,registry,probe,catalog,usage}.rs` | Catalog defaults for all 11 kinds, probe offline/ready state, enable/disable toggle, usage aggregation |
| **B8: App + Daemon** | `src/app/*`, `src/daemon/*` | `AppController::in_memory_for_tests()` end-to-end thread create -> dispatch -> event subscription; `DeviceDaemon` local listener 401/200 auth test |
