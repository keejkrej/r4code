use std::collections::BTreeMap;
use std::path::PathBuf;
use std::sync::{Arc, Mutex, RwLock};
use std::time::{Duration, Instant};

use chrono::Utc;

use crate::orchestration::cli::{ACPAdapter, Executor};
use crate::orchestration::orchestrator::Orchestrator;
use crate::orchestration::pubsub::{BroadcastBus, Subscription};
use crate::providers::cache::{
    default_r4code_state_dir, default_t3code_dir, load_provider_enabled_overrides,
    read_r4code_provider_cache, read_t3code_provider_cache, write_provider_cache,
};
use crate::providers::catalog::{
    default_models_for, default_slash_commands_for, merge_live_models, supported_runtime_modes_for,
};
use crate::providers::probe::{
    login_command_for, logout_command_for, probe_auth_with_binary, probe_binary,
    probe_provider_live, run_auth_subcommand, spawn_login_subcommand,
};
use crate::providers::types::{
    ProviderAuthInfo, ProviderAuthStatus, ProviderHealthState, ProviderInstanceConfig,
    ProviderKind, ProviderRegistryError, ProviderSnapshot, ProviderUsageSnapshot, UsageLimitWindow,
    UsagePeriodFilter,
};
use crate::providers::usage::{
    aggregate_usage_with_options, scan_local_usage_records, UsageAggregationOptions,
    UsageEventRecord,
};

const LOCAL_USAGE_CACHE_TTL: Duration = Duration::from_secs(15);

struct LocalUsageCache {
    records: Vec<UsageEventRecord>,
    fetched_at: Instant,
}

pub struct ProviderRegistry {
    executor: Arc<Executor>,
    configs: RwLock<BTreeMap<String, ProviderInstanceConfig>>,
    snapshots: RwLock<BTreeMap<String, ProviderSnapshot>>,
    bus: BroadcastBus<Vec<ProviderSnapshot>>,
    state_dir: Option<PathBuf>,
    include_local_usage: bool,
    local_usage_cache: Mutex<Option<LocalUsageCache>>,
}

impl ProviderRegistry {
    /// Creates a production [`ProviderRegistry`] hydrated with persisted enabled flags
    /// (`~/.r4code/settings.json` with cold-start fallback to `~/.t3/userdata/settings.json`)
    /// and cached provider snapshots (`~/.r4code/caches/<id>.json` with cold-start read-only
    /// bootstrap from `~/.t3/caches/<id>.json`) so frame 1 already displays real models while
    /// background live probing runs.
    pub fn new(executor: Arc<Executor>) -> Self {
        Self::with_directories(
            executor,
            default_r4code_state_dir(),
            default_t3code_dir(),
            true,
        )
    }

    /// Creates an isolated [`ProviderRegistry`] that does not read or write host caches,
    /// `~/.t3`, or local session transcripts (ideal for deterministic unit tests).
    pub fn new_isolated(executor: Arc<Executor>) -> Self {
        Self::with_directories(executor, None, None, false)
    }

    pub fn with_directories(
        executor: Arc<Executor>,
        state_dir: Option<PathBuf>,
        t3code_dir: Option<PathBuf>,
        include_local_usage: bool,
    ) -> Self {
        let enabled_overrides =
            load_provider_enabled_overrides(state_dir.as_deref(), t3code_dir.as_deref());
        let mut configs = BTreeMap::new();
        let mut snapshots = BTreeMap::new();
        let now = Utc::now();

        for &kind in ProviderKind::ALL {
            let mut cfg = ProviderInstanceConfig::default_for(kind);
            if let Some(&enabled) = enabled_overrides.get(&kind) {
                cfg.enabled = enabled;
            }
            let snap = Self::hydrate_initial_snapshot(
                &cfg,
                state_dir.as_deref(),
                t3code_dir.as_deref(),
                now,
            );
            configs.insert(cfg.instance_id.clone(), cfg);
            snapshots.insert(snap.instance_id.clone(), snap);
        }

        Self {
            executor,
            configs: RwLock::new(configs),
            snapshots: RwLock::new(snapshots),
            bus: BroadcastBus::new(),
            state_dir,
            include_local_usage,
            local_usage_cache: Mutex::new(None),
        }
    }

    fn hydrate_initial_snapshot(
        cfg: &ProviderInstanceConfig,
        state_dir: Option<&std::path::Path>,
        t3code_dir: Option<&std::path::Path>,
        now: chrono::DateTime<Utc>,
    ) -> ProviderSnapshot {
        if !cfg.enabled {
            return Self::offline_snapshot(cfg, now);
        }
        let cached = state_dir
            .and_then(|dir| read_r4code_provider_cache(dir, &cfg.instance_id))
            .or_else(|| {
                t3code_dir.and_then(|dir| {
                    read_t3code_provider_cache(dir, &cfg.instance_id, cfg.kind)
                })
            });

        if let Some(mut snap) = cached {
            snap.enabled = cfg.enabled;
            if let Some(ref custom_name) = cfg.display_name {
                snap.display_name = custom_name.clone();
            }
            if snap.slash_commands.is_empty() {
                snap.slash_commands = default_slash_commands_for(cfg.kind);
            }
            if snap.supported_runtime_modes.is_empty() {
                snap.supported_runtime_modes = supported_runtime_modes_for(cfg.kind);
            }
            if !snap.installed || !snap.enabled {
                snap.models.clear();
            }
            return snap;
        }

        Self::offline_snapshot(cfg, now)
    }

    fn offline_snapshot(
        cfg: &ProviderInstanceConfig,
        checked_at: chrono::DateTime<Utc>,
    ) -> ProviderSnapshot {
        ProviderSnapshot {
            instance_id: cfg.instance_id.clone(),
            kind: cfg.kind,
            display_name: cfg
                .display_name
                .clone()
                .unwrap_or_else(|| cfg.kind.display_name().to_string()),
            enabled: cfg.enabled,
            state: if cfg.enabled {
                ProviderHealthState::Warning
            } else {
                ProviderHealthState::Disabled
            },
            installed: false,
            binary_path: None,
            version: None,
            status_message: if cfg.enabled {
                Some("Not yet probed".to_string())
            } else {
                Some("Disabled".to_string())
            },
            auth: ProviderAuthInfo::default(),
            // NEVER inject hardcoded models for uninstalled or disabled providers.
            models: Vec::new(),
            slash_commands: default_slash_commands_for(cfg.kind),
            supported_runtime_modes: supported_runtime_modes_for(cfg.kind),
            usage_limits: Vec::new(),
            checked_at,
        }
    }

    pub fn executor(&self) -> &Arc<Executor> {
        &self.executor
    }

    pub fn upsert_instance(&self, config: ProviderInstanceConfig) {
        let instance_id = config.instance_id.clone();
        // If this is a custom ACP-backed instance not already registered on Executor, wire it.
        if config.kind == ProviderKind::AcpRegistry {
            if let Some(ref bin) = config.binary_override {
                self.executor.register(
                    instance_id.clone(),
                    ACPAdapter {
                        binary: bin.clone(),
                        args: if config.extra_args.is_empty() {
                            vec!["acp".to_string()]
                        } else {
                            config.extra_args.clone()
                        },
                        driver_kind: instance_id.clone(),
                        load_method: "session/load".to_string(),
                        mode: "ask".to_string(),
                        ..Default::default()
                    },
                );
            }
        }
        let now = Utc::now();
        let snap = Self::offline_snapshot(&config, now);
        {
            let mut guard = self.configs.write().unwrap_or_else(|e| e.into_inner());
            guard.insert(instance_id.clone(), config);
        }
        {
            let mut guard = self.snapshots.write().unwrap_or_else(|e| e.into_inner());
            guard.entry(instance_id).or_insert(snap);
        }
        self.bus.publish(self.list());
    }

    pub fn remove_instance(&self, instance_id: &str) -> bool {
        let removed = {
            let mut guard = self.configs.write().unwrap_or_else(|e| e.into_inner());
            guard.remove(instance_id).is_some()
        };
        if removed {
            {
                let mut guard = self.snapshots.write().unwrap_or_else(|e| e.into_inner());
                guard.remove(instance_id);
            }
            self.bus.publish(self.list());
        }
        removed
    }

    pub fn set_enabled(&self, instance_id: &str, enabled: bool) {
        {
            let mut guard = self.configs.write().unwrap_or_else(|e| e.into_inner());
            if let Some(cfg) = guard.get_mut(instance_id) {
                cfg.enabled = enabled;
            }
        }
        {
            let mut guard = self.snapshots.write().unwrap_or_else(|e| e.into_inner());
            if let Some(snap) = guard.get_mut(instance_id) {
                snap.enabled = enabled;
                snap.state = if !enabled {
                    ProviderHealthState::Disabled
                } else if snap.installed {
                    ProviderHealthState::Ready
                } else {
                    ProviderHealthState::Warning
                };
                if !enabled {
                    snap.status_message = Some("Disabled".to_string());
                    snap.models.clear();
                }
            }
        }
        self.bus.publish(self.list());
    }

    /// Refreshes all configured providers in parallel with **real live model, auth, version, and
    /// rate-limit discovery** (`query_live_models = true`), persisting each updated snapshot to
    /// `~/.r4code/caches/<instanceId>.json`.
    pub fn refresh_all(&self, cwd: &str) -> Vec<ProviderSnapshot> {
        let configs: Vec<ProviderInstanceConfig> = {
            let guard = self.configs.read().unwrap_or_else(|e| e.into_inner());
            guard.values().cloned().collect()
        };
        let refreshed: Vec<ProviderSnapshot> = std::thread::scope(|s| {
            let handles: Vec<_> = configs
                .iter()
                .map(|cfg| s.spawn(move || self.probe_instance(cfg, cwd, true)))
                .collect();
            handles
                .into_iter()
                .filter_map(|h| h.join().ok())
                .collect()
        });
        {
            let mut guard = self.snapshots.write().unwrap_or_else(|e| e.into_inner());
            for snap in &refreshed {
                if let Some(ref state_dir) = self.state_dir {
                    let _ = write_provider_cache(state_dir, snap);
                }
                guard.insert(snap.instance_id.clone(), snap.clone());
            }
        }
        let all = self.list();
        self.bus.publish(all.clone());
        all
    }

    pub fn refresh_one(
        &self,
        instance_id: &str,
        cwd: &str,
    ) -> Result<ProviderSnapshot, ProviderRegistryError> {
        let cfg = {
            let guard = self.configs.read().unwrap_or_else(|e| e.into_inner());
            guard.get(instance_id).cloned()
        }
        .ok_or_else(|| ProviderRegistryError::NotFound(instance_id.to_string()))?;

        let snap = self.probe_instance(&cfg, cwd, true);
        if let Some(ref state_dir) = self.state_dir {
            let _ = write_provider_cache(state_dir, &snap);
        }
        {
            let mut guard = self.snapshots.write().unwrap_or_else(|e| e.into_inner());
            guard.insert(snap.instance_id.clone(), snap.clone());
        }
        self.bus.publish(self.list());
        Ok(snap)
    }

    fn probe_instance(
        &self,
        cfg: &ProviderInstanceConfig,
        cwd: &str,
        query_live_models: bool,
    ) -> ProviderSnapshot {
        let now = Utc::now();
        if !cfg.enabled {
            return Self::offline_snapshot(cfg, now);
        }

        let previous_models = {
            let guard = self.snapshots.read().unwrap_or_else(|e| e.into_inner());
            guard
                .get(&cfg.instance_id)
                .filter(|s| s.installed && s.enabled)
                .map(|s| s.models.clone())
                .unwrap_or_default()
        };

        let bin = probe_binary(cfg);
        if !bin.installed {
            return ProviderSnapshot {
                instance_id: cfg.instance_id.clone(),
                kind: cfg.kind,
                display_name: cfg
                    .display_name
                    .clone()
                    .unwrap_or_else(|| cfg.kind.display_name().to_string()),
                enabled: true,
                state: ProviderHealthState::Warning,
                installed: false,
                binary_path: None,
                version: None,
                status_message: bin.error,
                auth: ProviderAuthInfo::default(),
                // NEVER inject models for uninstalled providers.
                models: Vec::new(),
                slash_commands: default_slash_commands_for(cfg.kind),
                supported_runtime_modes: supported_runtime_modes_for(cfg.kind),
                usage_limits: Vec::new(),
                checked_at: now,
            };
        }

        let resolved_bin = bin.binary_path.as_deref().unwrap_or_default();
        let mut auth = probe_auth_with_binary(cfg.kind, cfg, Some(resolved_bin));
        let mut version = bin.version;
        let mut usage_limits = Vec::new();
        let mut live_error: Option<String> = None;

        let models = if query_live_models {
            let live = probe_provider_live(cfg, resolved_bin, cwd);
            if let Some(auth_ovr) = live.auth_override {
                auth = auth_ovr;
            }
            if version.is_none() {
                version = live.version_override;
            }
            usage_limits = live.usage_limits;
            live_error = live.error;

            if !live.models.is_empty() {
                merge_live_models(cfg.kind, live.models)
            } else if cfg.kind == ProviderKind::Claude {
                // Claude Code uses the curated t3code manifest catalog.
                default_models_for(ProviderKind::Claude)
            } else if !previous_models.is_empty() {
                // Preserve valid cached models (e.g., Cursor SDK cache when `--list-models`
                // returns empty or transient RPC timeout).
                previous_models
            } else {
                Vec::new()
            }
        } else if cfg.kind == ProviderKind::Claude {
            default_models_for(ProviderKind::Claude)
        } else {
            previous_models
        };

        // Determine honest health state — never fake `Ready` when unauthenticated or when Pi/RPC
        // failed completely with zero models.
        let (state, status_message) = if auth.status == ProviderAuthStatus::Unauthenticated {
            let msg = match cfg.kind {
                ProviderKind::Claude => {
                    "Not signed in to Claude. Run `claude auth login`.".to_string()
                }
                ProviderKind::Codex => "Not signed in to Codex. Run `codex login`.".to_string(),
                ProviderKind::Antigravity => {
                    "Sign in with Google to use Antigravity.".to_string()
                }
                ProviderKind::Cursor => "Not signed in to Cursor. Run `cursor-agent login`.".to_string(),
                _ => "Sign in required".to_string(),
            };
            (ProviderHealthState::Error, Some(msg))
        } else if cfg.kind == ProviderKind::Pi && models.is_empty() {
            (
                ProviderHealthState::Error,
                live_error.or_else(|| Some("Pi RPC probe failed to discover models".to_string())),
            )
        } else if let Some(err) = live_error.filter(|_| models.is_empty()) {
            (ProviderHealthState::Warning, Some(err))
        } else {
            (ProviderHealthState::Ready, None)
        };

        ProviderSnapshot {
            instance_id: cfg.instance_id.clone(),
            kind: cfg.kind,
            display_name: cfg
                .display_name
                .clone()
                .unwrap_or_else(|| cfg.kind.display_name().to_string()),
            enabled: true,
            state,
            installed: true,
            binary_path: bin.binary_path,
            version,
            status_message,
            auth,
            models,
            slash_commands: default_slash_commands_for(cfg.kind),
            supported_runtime_modes: supported_runtime_modes_for(cfg.kind),
            usage_limits,
            checked_at: now,
        }
    }

    pub fn list(&self) -> Vec<ProviderSnapshot> {
        let guard = self.snapshots.read().unwrap_or_else(|e| e.into_inner());
        let mut out: Vec<ProviderSnapshot> = guard.values().cloned().collect();
        // Preserve canonical ProviderKind::ALL ordering first, then custom instances alphabetically.
        out.sort_by(|a, b| {
            let pos = |k: ProviderKind| {
                ProviderKind::ALL
                    .iter()
                    .position(|x| *x == k)
                    .unwrap_or(usize::MAX)
            };
            pos(a.kind)
                .cmp(&pos(b.kind))
                .then_with(|| a.instance_id.cmp(&b.instance_id))
        });
        out
    }

    pub fn get(&self, instance_id: &str) -> Option<ProviderSnapshot> {
        let guard = self.snapshots.read().unwrap_or_else(|e| e.into_inner());
        guard.get(instance_id).cloned()
    }

    pub fn start_login(&self, instance_id: &str) -> Result<String, ProviderRegistryError> {
        let cfg = {
            let guard = self.configs.read().unwrap_or_else(|e| e.into_inner());
            guard.get(instance_id).cloned()
        }
        .ok_or_else(|| ProviderRegistryError::NotFound(instance_id.to_string()))?;

        let bin = probe_binary(&cfg);
        let binary = bin.binary_path.ok_or_else(|| {
            ProviderRegistryError::AuthFailed(format!(
                "provider binary for {} is not installed",
                cfg.instance_id
            ))
        })?;
        let args = login_command_for(cfg.kind).ok_or_else(|| {
            ProviderRegistryError::AuthFailed(format!(
                "{} does not support CLI login subcommand",
                cfg.kind.display_name()
            ))
        })?;
        spawn_login_subcommand(&binary, args)
    }

    pub fn logout(&self, instance_id: &str) -> Result<(), ProviderRegistryError> {
        let cfg = {
            let guard = self.configs.read().unwrap_or_else(|e| e.into_inner());
            guard.get(instance_id).cloned()
        }
        .ok_or_else(|| ProviderRegistryError::NotFound(instance_id.to_string()))?;

        let bin = probe_binary(&cfg);
        let binary = bin.binary_path.ok_or_else(|| {
            ProviderRegistryError::AuthFailed(format!(
                "provider binary for {} is not installed",
                cfg.instance_id
            ))
        })?;
        let args = logout_command_for(cfg.kind).ok_or_else(|| {
            ProviderRegistryError::AuthFailed(format!(
                "{} does not support CLI logout subcommand",
                cfg.kind.display_name()
            ))
        })?;
        let _ = run_auth_subcommand(&binary, args)?;
        Ok(())
    }

    fn cached_rate_limits(&self) -> BTreeMap<String, Vec<UsageLimitWindow>> {
        let guard = self.snapshots.read().unwrap_or_else(|e| e.into_inner());
        let mut map = BTreeMap::new();
        for snap in guard.values() {
            if !snap.usage_limits.is_empty() {
                map.insert(snap.instance_id.clone(), snap.usage_limits.clone());
            }
        }
        map
    }

    fn local_usage_records(&self, force_refresh: bool) -> Vec<UsageEventRecord> {
        if !self.include_local_usage {
            return Vec::new();
        }
        let mut guard = self
            .local_usage_cache
            .lock()
            .unwrap_or_else(|e| e.into_inner());
        if !force_refresh {
            if let Some(ref cached) = *guard {
                if cached.fetched_at.elapsed() < LOCAL_USAGE_CACHE_TTL {
                    return cached.records.clone();
                }
            }
        }
        let records = scan_local_usage_records(None, None);
        *guard = Some(LocalUsageCache {
            records: records.clone(),
            fetched_at: Instant::now(),
        });
        records
    }

    /// Invalidates the local usage scan cache so the next `usage_summary` re-scans disk.
    pub fn invalidate_usage_cache(&self) {
        if let Ok(mut guard) = self.local_usage_cache.lock() {
            *guard = None;
        }
    }

    /// Aggregates usage across `r4code` orchestration turns, real local provider session logs
    /// (`~/.claude/projects`, `~/.codex/sessions`, `~/.pi/agent/sessions`,
    /// `~/.local/share/opencode`), and live provider rate limits (e.g. Codex).
    pub fn usage_summary(&self, orchestrator: &Orchestrator) -> Vec<ProviderUsageSnapshot> {
        self.usage_summary_filtered(orchestrator, UsagePeriodFilter::All, None, false)
    }

    /// Filtered variant supporting period (`24h`/`7d`/`30d`/`90d`/`all`), optional provider
    /// filter, and forced disk rescan.
    pub fn usage_summary_filtered(
        &self,
        orchestrator: &Orchestrator,
        period: UsagePeriodFilter,
        provider_filter: Option<&str>,
        force_refresh: bool,
    ) -> Vec<ProviderUsageSnapshot> {
        let local_records = self.local_usage_records(force_refresh);
        let rate_limits = self.cached_rate_limits();
        let since = period.cutoff(Utc::now());
        aggregate_usage_with_options(
            orchestrator,
            &UsageAggregationOptions {
                since,
                provider_filter: provider_filter.map(str::to_string),
                local_records: &local_records,
                rate_limits: &rate_limits,
            },
        )
    }

    pub fn subscribe(&self) -> Subscription<Vec<ProviderSnapshot>> {
        self.bus.subscribe()
    }
}
