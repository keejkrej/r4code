use std::collections::HashMap;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, mpsc};
use std::thread;
use std::time::{Duration, Instant};

use notify::{RecommendedWatcher, RecursiveMode, Watcher};

use crate::git::service::GitService;
use crate::git::types::VcsStatus;
use crate::orchestration::pubsub::{BroadcastBus, Subscription};

enum RefreshSignal {
    FsEvent,
    Force,
    Stop,
}

struct VcsWatchEntry {
    bus: Arc<BroadcastBus<VcsStatus>>,
    signal_tx: mpsc::Sender<RefreshSignal>,
    stop: Arc<AtomicBool>,
    _watcher: Mutex<Option<RecommendedWatcher>>,
}

/// Debounced watcher that monitors `.git/HEAD`, `.git/index`, and working tree changes
/// and broadcasts fresh `VcsStatus` snapshots over `Subscription<VcsStatus>`.
pub struct VcsStatusWatcher {
    poll_interval: Duration,
    debounce: Duration,
    entries: Arc<Mutex<HashMap<PathBuf, Arc<VcsWatchEntry>>>>,
}

impl Default for VcsStatusWatcher {
    fn default() -> Self {
        Self::new()
    }
}

impl VcsStatusWatcher {
    pub fn new() -> Self {
        Self::with_intervals(Duration::from_secs(2), Duration::from_millis(120))
    }

    pub fn with_intervals(poll_interval: Duration, debounce: Duration) -> Self {
        Self {
            poll_interval: poll_interval.max(Duration::from_millis(50)),
            debounce: debounce.max(Duration::from_millis(20)),
            entries: Arc::new(Mutex::new(HashMap::new())),
        }
    }

    pub fn watch(&self, cwd: PathBuf) -> Subscription<VcsStatus> {
        let key = canonical_or_raw(&cwd);

        let entry = {
            let mut map = self.entries.lock().unwrap_or_else(|e| e.into_inner());
            if let Some(existing) = map.get(&key)
                && !existing.stop.load(Ordering::Relaxed)
            {
                Arc::clone(existing)
            } else {
                let created = start_vcs_entry(key.clone(), self.poll_interval, self.debounce);
                map.insert(key.clone(), Arc::clone(&created));
                created
            }
        };

        let sub = entry.bus.subscribe();
        // Trigger an immediate status emission so the new subscriber receives current state promptly.
        let _ = entry.signal_tx.send(RefreshSignal::Force);
        sub
    }

    pub fn trigger_refresh(&self, cwd: &Path) {
        let key = canonical_or_raw(cwd);
        let map = self.entries.lock().unwrap_or_else(|e| e.into_inner());
        if let Some(entry) = map.get(&key) {
            let _ = entry.signal_tx.send(RefreshSignal::Force);
        }
    }
}

impl Drop for VcsStatusWatcher {
    fn drop(&mut self) {
        let mut map = self.entries.lock().unwrap_or_else(|e| e.into_inner());
        for (_, entry) in map.drain() {
            entry.stop.store(true, Ordering::Relaxed);
            let _ = entry.signal_tx.send(RefreshSignal::Stop);
            if let Ok(mut guard) = entry._watcher.lock() {
                guard.take();
            }
        }
    }
}

fn canonical_or_raw(path: &Path) -> PathBuf {
    fs::canonicalize(path).unwrap_or_else(|_| path.to_path_buf())
}

fn resolve_external_gitdir(cwd: &Path) -> Option<PathBuf> {
    let git_entry = cwd.join(".git");
    if !git_entry.is_file() {
        return None;
    }
    let content = fs::read_to_string(&git_entry).ok()?;
    let gitdir = content.trim().strip_prefix("gitdir:")?.trim();
    if gitdir.is_empty() {
        return None;
    }
    let resolved = if Path::new(gitdir).is_absolute() {
        PathBuf::from(gitdir)
    } else {
        cwd.join(gitdir)
    };
    let canonical = canonical_or_raw(&resolved);
    if canonical.is_dir() && !canonical.starts_with(cwd) {
        Some(canonical)
    } else {
        None
    }
}

fn start_vcs_entry(
    cwd: PathBuf,
    poll_interval: Duration,
    debounce: Duration,
) -> Arc<VcsWatchEntry> {
    let bus = Arc::new(BroadcastBus::<VcsStatus>::new());
    let stop = Arc::new(AtomicBool::new(false));
    let (signal_tx, signal_rx) = mpsc::channel::<RefreshSignal>();

    let fs_tx = signal_tx.clone();
    let mut watcher_opt = notify::recommended_watcher(move |res: notify::Result<notify::Event>| {
        if res.is_ok() {
            let _ = fs_tx.send(RefreshSignal::FsEvent);
        }
    })
    .ok();

    if let Some(ref mut watcher) = watcher_opt {
        if cwd.exists() {
            let _ = watcher.watch(&cwd, RecursiveMode::Recursive);
        }
        // In a git worktree, `.git` is a pointer file (`gitdir: ...`) whose target lives
        // outside `cwd`. Watch the resolved gitdir so HEAD/index updates emit immediately.
        if let Some(external_git_dir) = resolve_external_gitdir(&cwd) {
            let _ = watcher.watch(&external_git_dir, RecursiveMode::Recursive);
        }
    }

    let bus_bg = Arc::clone(&bus);
    let stop_bg = Arc::clone(&stop);
    let cwd_bg = cwd;

    let _ = thread::Builder::new()
        .name("r4code-vcs-watcher".to_string())
        .spawn(move || {
            run_vcs_watch_loop(cwd_bg, poll_interval, debounce, signal_rx, bus_bg, stop_bg);
        });

    Arc::new(VcsWatchEntry {
        bus,
        signal_tx,
        stop,
        _watcher: Mutex::new(watcher_opt),
    })
}

fn run_vcs_watch_loop(
    cwd: PathBuf,
    poll_interval: Duration,
    debounce: Duration,
    signal_rx: mpsc::Receiver<RefreshSignal>,
    bus: Arc<BroadcastBus<VcsStatus>>,
    stop: Arc<AtomicBool>,
) {
    let mut last_status: Option<VcsStatus> = None;
    let mut dirty = false;
    let mut force_emit = false;
    let mut debounce_deadline: Option<Instant> = None;
    let mut last_poll = Instant::now();

    while !stop.load(Ordering::Relaxed) {
        let timeout = if force_emit {
            Duration::from_millis(0)
        } else if let Some(dl) = debounce_deadline {
            dl.saturating_duration_since(Instant::now())
                .min(Duration::from_millis(50))
        } else {
            let until_poll = poll_interval.saturating_sub(last_poll.elapsed());
            until_poll.min(Duration::from_millis(100))
        };

        match signal_rx.recv_timeout(timeout) {
            Ok(RefreshSignal::FsEvent) => {
                dirty = true;
                debounce_deadline = Some(Instant::now() + debounce);
            }
            Ok(RefreshSignal::Force) => {
                dirty = true;
                force_emit = true;
                debounce_deadline = None;
            }
            Ok(RefreshSignal::Stop) => break,
            Err(mpsc::RecvTimeoutError::Timeout) => {}
            Err(mpsc::RecvTimeoutError::Disconnected) => break,
        }

        // Drain any queued signals quickly.
        while let Ok(sig) = signal_rx.try_recv() {
            match sig {
                RefreshSignal::FsEvent => {
                    dirty = true;
                    if !force_emit {
                        debounce_deadline = Some(Instant::now() + debounce);
                    }
                }
                RefreshSignal::Force => {
                    dirty = true;
                    force_emit = true;
                    debounce_deadline = None;
                }
                RefreshSignal::Stop => {
                    stop.store(true, Ordering::Relaxed);
                    return;
                }
            }
        }

        let poll_due = last_poll.elapsed() >= poll_interval;
        let debounce_ready = dirty && debounce_deadline.is_some_and(|dl| Instant::now() >= dl);

        if force_emit || debounce_ready || poll_due {
            let emit_even_if_same = force_emit;
            dirty = false;
            force_emit = false;
            debounce_deadline = None;
            last_poll = Instant::now();

            if bus.subscriber_count() == 0 {
                continue;
            }

            if let Ok(status) = GitService::status(&cwd, false) {
                let changed = last_status.as_ref() != Some(&status);
                if emit_even_if_same || changed {
                    last_status = Some(status.clone());
                    bus.publish(status);
                }
            }
        }
    }
}
