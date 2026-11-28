use std::collections::{BTreeSet, HashMap};
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, mpsc};
use std::thread;
use std::time::{Duration, Instant};

use notify::{Event, RecommendedWatcher, RecursiveMode, Watcher};

use crate::orchestration::pubsub::{BroadcastBus, Subscription};
use crate::workspace::tree::to_rel_slash;
use crate::workspace::types::{WorkspaceError, WorkspaceWatchEvent};

struct WatchEntry {
    bus: Arc<BroadcastBus<WorkspaceWatchEvent>>,
    stop: Arc<AtomicBool>,
    // Keeps the OS watcher alive until the entry is torn down.
    _watcher: Mutex<Option<RecommendedWatcher>>,
}

/// Debounced `notify`-backed filesystem watcher emitting `WorkspaceWatchEvent`s over `Subscription`.
pub struct WorkspaceWatcher {
    debounce: Duration,
    entries: Arc<Mutex<HashMap<PathBuf, Arc<WatchEntry>>>>,
}

impl Default for WorkspaceWatcher {
    fn default() -> Self {
        Self::new(Duration::from_millis(120))
    }
}

impl WorkspaceWatcher {
    pub fn new(debounce: Duration) -> Self {
        let effective = if debounce.is_zero() {
            Duration::from_millis(50)
        } else {
            debounce
        };
        Self {
            debounce: effective,
            entries: Arc::new(Mutex::new(HashMap::new())),
        }
    }

    pub fn watch(
        &self,
        cwd: PathBuf,
    ) -> Result<Subscription<WorkspaceWatchEvent>, WorkspaceError> {
        let canonical_root = fs::canonicalize(&cwd).map_err(|err| {
            if err.kind() == std::io::ErrorKind::NotFound {
                WorkspaceError::NotFound(cwd.display().to_string())
            } else {
                WorkspaceError::Io(err)
            }
        })?;

        let entry = {
            let mut map = self.entries.lock().unwrap_or_else(|e| e.into_inner());
            if let Some(existing) = map.get(&canonical_root)
                && !existing.stop.load(Ordering::Relaxed)
            {
                Arc::clone(existing)
            } else {
                let created = start_watch_entry(canonical_root.clone(), self.debounce)?;
                map.insert(canonical_root.clone(), Arc::clone(&created));
                created
            }
        };

        Ok(entry.bus.subscribe())
    }

    pub fn active_watch_count(&self) -> usize {
        let map = self.entries.lock().unwrap_or_else(|e| e.into_inner());
        map.values()
            .filter(|e| !e.stop.load(Ordering::Relaxed))
            .count()
    }
}

impl Drop for WorkspaceWatcher {
    fn drop(&mut self) {
        let mut map = self.entries.lock().unwrap_or_else(|e| e.into_inner());
        for (_, entry) in map.drain() {
            entry.stop.store(true, Ordering::Relaxed);
            if let Ok(mut guard) = entry._watcher.lock() {
                guard.take();
            }
        }
    }
}

fn start_watch_entry(
    canonical_root: PathBuf,
    debounce: Duration,
) -> Result<Arc<WatchEntry>, WorkspaceError> {
    let bus = Arc::new(BroadcastBus::<WorkspaceWatchEvent>::new());
    let stop = Arc::new(AtomicBool::new(false));
    let (raw_tx, raw_rx) = mpsc::channel::<notify::Result<Event>>();

    let mut watcher = notify::recommended_watcher(move |res| {
        let _ = raw_tx.send(res);
    })
    .map_err(|e| WorkspaceError::WatchError(e.to_string()))?;

    watcher
        .watch(&canonical_root, RecursiveMode::Recursive)
        .map_err(|e| WorkspaceError::WatchError(e.to_string()))?;

    let bus_bg = Arc::clone(&bus);
    let stop_bg = Arc::clone(&stop);
    let root_bg = canonical_root.clone();

    thread::Builder::new()
        .name("r4code-workspace-watcher".to_string())
        .spawn(move || {
            run_debounce_loop(root_bg, debounce, raw_rx, bus_bg, stop_bg);
        })
        .map_err(WorkspaceError::Io)?;

    Ok(Arc::new(WatchEntry {
        bus,
        stop,
        _watcher: Mutex::new(Some(watcher)),
    }))
}

fn run_debounce_loop(
    root: PathBuf,
    debounce: Duration,
    raw_rx: mpsc::Receiver<notify::Result<Event>>,
    bus: Arc<BroadcastBus<WorkspaceWatchEvent>>,
    stop: Arc<AtomicBool>,
) {
    let mut pending: BTreeSet<String> = BTreeSet::new();
    let mut deadline: Option<Instant> = None;
    let max_batch_wait = (debounce * 4).max(Duration::from_millis(250));
    let mut batch_started: Option<Instant> = None;

    while !stop.load(Ordering::Relaxed) {
        let wait_timeout = match deadline {
            Some(dl) => dl
                .saturating_duration_since(Instant::now())
                .min(Duration::from_millis(50)),
            None => Duration::from_millis(100),
        };

        match raw_rx.recv_timeout(wait_timeout) {
            Ok(Ok(event)) => {
                let mut added = false;
                for path in event.paths {
                    if let Some(rel) = normalize_changed_path(&root, &path) {
                        // Ignore internal `.git/` churn; VcsStatusWatcher handles git metadata.
                        if rel == ".git" || rel.starts_with(".git/") {
                            continue;
                        }
                        pending.insert(rel);
                        added = true;
                    }
                }
                if added {
                    let now = Instant::now();
                    if batch_started.is_none() {
                        batch_started = Some(now);
                    }
                    deadline = Some(now + debounce);
                }
            }
            Ok(Err(_)) => {}
            Err(mpsc::RecvTimeoutError::Timeout) => {}
            Err(mpsc::RecvTimeoutError::Disconnected) => break,
        }

        let should_flush = !pending.is_empty()
            && (deadline.is_some_and(|dl| Instant::now() >= dl)
                || batch_started.is_some_and(|start| start.elapsed() >= max_batch_wait));

        if should_flush {
            let changed_paths: Vec<String> = std::mem::take(&mut pending).into_iter().collect();
            deadline = None;
            batch_started = None;
            bus.publish(WorkspaceWatchEvent {
                cwd: root.clone(),
                changed_paths,
            });
        }
    }
}

fn normalize_changed_path(root: &Path, path: &Path) -> Option<String> {
    if let Some(rel) = to_rel_slash(root, path) {
        return Some(rel);
    }
    if let Ok(canon) = fs::canonicalize(path)
        && let Some(rel) = to_rel_slash(root, &canon)
    {
        return Some(rel);
    }
    // Handle Windows \\?\ verbatim prefix mismatch between canonical root and notify event path.
    let root_lossy = root.to_string_lossy();
    let path_lossy = path.to_string_lossy();
    let root_str = strip_verbatim_prefix(&root_lossy);
    let path_str = strip_verbatim_prefix(&path_lossy);
    let root_norm = root_str.replace('\\', "/");
    let path_norm = path_str.replace('\\', "/");

    #[cfg(windows)]
    let stripped = {
        let r_low = root_norm.to_ascii_lowercase();
        let p_low = path_norm.to_ascii_lowercase();
        if p_low == r_low {
            Some(String::new())
        } else if p_low.starts_with(&format!("{r_low}/")) {
            Some(path_norm[root_norm.len() + 1..].to_string())
        } else {
            None
        }
    };

    #[cfg(not(windows))]
    let stripped = {
        if path_norm == root_norm {
            Some(String::new())
        } else if let Some(rest) = path_norm.strip_prefix(&format!("{root_norm}/")) {
            Some(rest.to_string())
        } else {
            None
        }
    };

    stripped
}

fn strip_verbatim_prefix(s: &str) -> &str {
    s.strip_prefix(r"\\?\").unwrap_or(s)
}
