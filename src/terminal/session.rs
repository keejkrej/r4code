use crate::terminal::screen::ScreenBuffer;
use crate::terminal::types::{
    BroadcastBus, DEFAULT_COLS, DEFAULT_ROWS, OpenTerminalInput, TerminalError, TerminalEvent,
    TerminalScreenSnapshot, TerminalStatus, TerminalSummary,
};
use chrono::{DateTime, Utc};
use portable_pty::{ChildKiller, CommandBuilder, MasterPty, PtySize, native_pty_system};
use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

const ACTIVITY_WINDOW: Duration = Duration::from_secs(2);
const EXIT_DRAIN_GRACE: Duration = Duration::from_millis(60);

struct SessionMeta {
    cwd: String,
    label: String,
    status: TerminalStatus,
    pid: Option<u32>,
    exit_code: Option<i32>,
    cols: u16,
    rows: u16,
    updated_at: DateTime<Utc>,
    last_activity: Option<Instant>,
}

struct SessionShared {
    thread_id: String,
    terminal_id: String,
    meta: Mutex<SessionMeta>,
    screen: Mutex<ScreenBuffer>,
    master: Mutex<Option<Box<dyn MasterPty + Send>>>,
    writer: Mutex<Option<Box<dyn Write + Send>>>,
    killer: Mutex<Option<Box<dyn ChildKiller + Send + Sync>>>,
    sequence: AtomicU64,
    closed: AtomicBool,
    hub: Arc<BroadcastBus<TerminalEvent>>,
}

impl SessionShared {
    fn summary(&self) -> TerminalSummary {
        let meta = self.meta.lock().unwrap_or_else(|e| e.into_inner());
        let has_running_subprocess = meta.status == TerminalStatus::Running
            && meta
                .last_activity
                .is_some_and(|t| t.elapsed() < ACTIVITY_WINDOW);
        TerminalSummary {
            thread_id: self.thread_id.clone(),
            terminal_id: self.terminal_id.clone(),
            cwd: meta.cwd.clone(),
            label: meta.label.clone(),
            status: meta.status,
            pid: meta.pid,
            exit_code: meta.exit_code,
            has_running_subprocess,
            cols: meta.cols,
            rows: meta.rows,
            updated_at: meta.updated_at,
        }
    }

    fn shutdown_handles(&self) {
        if let Some(mut killer) = self.killer.lock().unwrap_or_else(|e| e.into_inner()).take() {
            let _ = killer.kill();
        }
        // Dropping writer sends EOF; dropping master closes ConPTY / PTY fd so the reader exits.
        let _ = self.writer.lock().unwrap_or_else(|e| e.into_inner()).take();
        let _ = self.master.lock().unwrap_or_else(|e| e.into_inner()).take();
    }
}

pub struct TerminalSession {
    shared: Arc<SessionShared>,
}

impl TerminalSession {
    pub(crate) fn spawn(
        input: OpenTerminalInput,
        hub: Arc<BroadcastBus<TerminalEvent>>,
    ) -> Result<Self, TerminalError> {
        let cols = if input.cols == 0 {
            DEFAULT_COLS
        } else {
            input.cols
        };
        let rows = if input.rows == 0 {
            DEFAULT_ROWS
        } else {
            input.rows
        };

        let cwd = resolve_cwd(&input.cwd)?;
        let shell_cmd = resolve_shell(input.shell.as_deref());
        let label = default_label(&shell_cmd, &input.terminal_id);

        let pty_system = native_pty_system();
        let pair = pty_system
            .openpty(PtySize {
                rows,
                cols,
                pixel_width: 0,
                pixel_height: 0,
            })
            .map_err(|e| TerminalError::SpawnFailed(format!("openpty failed: {e}")))?;

        let mut cmd = build_shell_command(&shell_cmd, &cwd, &input.env);
        // Ensure sane TERM default unless caller overrode it.
        if !input.env.iter().any(|(k, _)| k.eq_ignore_ascii_case("TERM")) {
            cmd.env("TERM", "xterm-256color");
        }

        let mut child = pair
            .slave
            .spawn_command(cmd)
            .map_err(|e| TerminalError::SpawnFailed(format!("spawn {shell_cmd:?} failed: {e}")))?;

        // Drop slave immediately so master sees EOF when child exits.
        drop(pair.slave);

        let pid = child.process_id();
        let killer = child.clone_killer();
        let mut reader = pair
            .master
            .try_clone_reader()
            .map_err(|e| TerminalError::SpawnFailed(format!("clone pty reader failed: {e}")))?;
        let writer = pair
            .master
            .take_writer()
            .map_err(|e| TerminalError::SpawnFailed(format!("take pty writer failed: {e}")))?;

        let now = Utc::now();
        let mut pending_initial_command = input
            .initial_command
            .filter(|cmd| !cmd.is_empty())
            .map(|cmd| format!("{cmd}{}", line_ending()).into_bytes());
        let initial_activity = pending_initial_command.as_ref().map(|_| Instant::now());

        let shared = Arc::new(SessionShared {
            thread_id: input.thread_id,
            terminal_id: input.terminal_id,
            meta: Mutex::new(SessionMeta {
                cwd: cwd.to_string_lossy().to_string(),
                label,
                status: TerminalStatus::Running,
                pid,
                exit_code: None,
                cols,
                rows,
                updated_at: now,
                last_activity: initial_activity,
            }),
            screen: Mutex::new(ScreenBuffer::with_default_scrollback(cols, rows)),
            master: Mutex::new(Some(pair.master)),
            writer: Mutex::new(Some(writer)),
            killer: Mutex::new(Some(killer)),
            sequence: AtomicU64::new(0),
            closed: AtomicBool::new(false),
            hub,
        });

        // Reader thread: streams PTY output into the VT screen buffer, replies to VT queries
        // (such as ConPTY's initial DSR `\x1b[6n` cursor position query), and broadcasts Output events.
        {
            let shared = Arc::clone(&shared);
            let _ = std::thread::Builder::new()
                .name(format!("pty-read-{}", shared.terminal_id))
                .spawn(move || {
                    let mut buf = [0u8; 8192];
                    loop {
                        match reader.read(&mut buf) {
                            Ok(0) => break,
                            Ok(n) => {
                                let prev_title;
                                let next_title;
                                let responses;
                                {
                                    let mut screen =
                                        shared.screen.lock().unwrap_or_else(|e| e.into_inner());
                                    prev_title = screen.title();
                                    screen.process(&buf[..n]);
                                    next_title = screen.title();
                                    responses = screen.drain_responses();
                                }
                                if !responses.is_empty() || pending_initial_command.is_some() {
                                    let mut wguard =
                                        shared.writer.lock().unwrap_or_else(|e| e.into_inner());
                                    if let Some(w) = wguard.as_mut() {
                                        for reply in &responses {
                                            let _ = w.write_all(reply);
                                        }
                                        if let Some(init_bytes) = pending_initial_command.take() {
                                            let _ = w.write_all(&init_bytes);
                                        }
                                        let _ = w.flush();
                                    }
                                }
                                let seq = shared.sequence.fetch_add(1, Ordering::SeqCst) + 1;
                                let mut title_changed = false;
                                {
                                    let mut meta =
                                        shared.meta.lock().unwrap_or_else(|e| e.into_inner());
                                    meta.updated_at = Utc::now();
                                    meta.last_activity = Some(Instant::now());
                                    if next_title != prev_title
                                        && let Some(ref title) = next_title
                                    {
                                        meta.label = title.clone();
                                        title_changed = true;
                                    }
                                }
                                shared.hub.publish(TerminalEvent::Output {
                                    thread_id: shared.thread_id.clone(),
                                    terminal_id: shared.terminal_id.clone(),
                                    sequence: seq,
                                });
                                if title_changed {
                                    shared
                                        .hub
                                        .publish(TerminalEvent::MetadataChanged(shared.summary()));
                                }
                            }
                            Err(err) if err.kind() == std::io::ErrorKind::Interrupted => continue,
                            Err(_) => break,
                        }
                    }
                });
        }

        // Waiter thread: awaits child exit, captures exit status, drains briefly, then drops PTY handles.
        {
            let shared = Arc::clone(&shared);
            let _ = std::thread::Builder::new()
                .name(format!("pty-wait-{}", shared.terminal_id))
                .spawn(move || {
                    let wait_res = child.wait();
                    // Allow the reader thread a brief window to flush final ConPTY pipe bytes.
                    if !shared.closed.load(Ordering::SeqCst) {
                        std::thread::sleep(EXIT_DRAIN_GRACE);
                    }
                    let (status, exit_code) = match wait_res {
                        Ok(st) => (TerminalStatus::Exited, Some(st.exit_code() as i32)),
                        Err(_) => (TerminalStatus::Error, None),
                    };
                    {
                        let mut meta = shared.meta.lock().unwrap_or_else(|e| e.into_inner());
                        if meta.status == TerminalStatus::Running
                            || meta.status == TerminalStatus::Starting
                        {
                            meta.status = status;
                            meta.exit_code = exit_code;
                            meta.last_activity = None;
                            meta.updated_at = Utc::now();
                        }
                    }
                    // Release handles so ConPTY pipe definitely closes and reader thread terminates.
                    let _ = shared.killer.lock().unwrap_or_else(|e| e.into_inner()).take();
                    let _ = shared.writer.lock().unwrap_or_else(|e| e.into_inner()).take();
                    let _ = shared.master.lock().unwrap_or_else(|e| e.into_inner()).take();

                    if !shared.closed.load(Ordering::SeqCst) {
                        shared
                            .hub
                            .publish(TerminalEvent::MetadataChanged(shared.summary()));
                    }
                });
        }

        let session = Self { shared };
        session
            .shared
            .hub
            .publish(TerminalEvent::MetadataChanged(session.summary()));
        Ok(session)
    }

    pub fn summary(&self) -> TerminalSummary {
        self.shared.summary()
    }

    pub fn is_running(&self) -> bool {
        let meta = self.shared.meta.lock().unwrap_or_else(|e| e.into_inner());
        matches!(meta.status, TerminalStatus::Starting | TerminalStatus::Running)
            && !self.shared.closed.load(Ordering::SeqCst)
    }

    pub fn write(&self, bytes: &[u8]) -> Result<(), TerminalError> {
        if self.shared.closed.load(Ordering::SeqCst) {
            return Err(TerminalError::Closed {
                thread_id: self.shared.thread_id.clone(),
                terminal_id: self.shared.terminal_id.clone(),
            });
        }
        let mut guard = self.shared.writer.lock().unwrap_or_else(|e| e.into_inner());
        let Some(writer) = guard.as_mut() else {
            return Err(TerminalError::Closed {
                thread_id: self.shared.thread_id.clone(),
                terminal_id: self.shared.terminal_id.clone(),
            });
        };
        writer
            .write_all(bytes)
            .and_then(|()| writer.flush())
            .map_err(|e| TerminalError::Io(e.to_string()))?;
        let mut meta = self.shared.meta.lock().unwrap_or_else(|e| e.into_inner());
        meta.last_activity = Some(Instant::now());
        meta.updated_at = Utc::now();
        Ok(())
    }

    pub fn resize(&self, cols: u16, rows: u16) -> Result<(), TerminalError> {
        if cols == 0 || rows == 0 {
            return Err(TerminalError::InvalidDimensions { cols, rows });
        }
        {
            let master_guard = self.shared.master.lock().unwrap_or_else(|e| e.into_inner());
            if let Some(master) = master_guard.as_ref() {
                master
                    .resize(PtySize {
                        rows,
                        cols,
                        pixel_width: 0,
                        pixel_height: 0,
                    })
                    .map_err(|e| TerminalError::Io(format!("pty resize failed: {e}")))?;
            }
        }
        {
            let mut screen = self.shared.screen.lock().unwrap_or_else(|e| e.into_inner());
            screen.resize(cols, rows);
        }
        {
            let mut meta = self.shared.meta.lock().unwrap_or_else(|e| e.into_inner());
            meta.cols = cols;
            meta.rows = rows;
            meta.updated_at = Utc::now();
        }
        let seq = self.shared.sequence.fetch_add(1, Ordering::SeqCst) + 1;
        self.shared.hub.publish(TerminalEvent::Output {
            thread_id: self.shared.thread_id.clone(),
            terminal_id: self.shared.terminal_id.clone(),
            sequence: seq,
        });
        self.shared
            .hub
            .publish(TerminalEvent::MetadataChanged(self.summary()));
        Ok(())
    }

    pub fn clear(&self) {
        {
            let mut screen = self.shared.screen.lock().unwrap_or_else(|e| e.into_inner());
            screen.clear();
        }
        let seq = self.shared.sequence.fetch_add(1, Ordering::SeqCst) + 1;
        self.shared.hub.publish(TerminalEvent::Output {
            thread_id: self.shared.thread_id.clone(),
            terminal_id: self.shared.terminal_id.clone(),
            sequence: seq,
        });
    }

    pub fn set_scrollback(&self, offset: usize) -> usize {
        let mut screen = self.shared.screen.lock().unwrap_or_else(|e| e.into_inner());
        screen.set_scrollback(offset)
    }

    pub fn snapshot(&self, scroll_offset_override: Option<usize>) -> TerminalScreenSnapshot {
        let seq = self.shared.sequence.load(Ordering::SeqCst);
        let mut screen = self.shared.screen.lock().unwrap_or_else(|e| e.into_inner());
        screen.snapshot(scroll_offset_override, seq)
    }

    pub fn close(&self) {
        let was_closed = self.shared.closed.swap(true, Ordering::SeqCst);
        self.shared.shutdown_handles();
        if !was_closed {
            {
                let mut meta = self.shared.meta.lock().unwrap_or_else(|e| e.into_inner());
                if meta.status == TerminalStatus::Running
                    || meta.status == TerminalStatus::Starting
                {
                    meta.status = TerminalStatus::Exited;
                }
                meta.last_activity = None;
                meta.updated_at = Utc::now();
            }
            self.shared.hub.publish(TerminalEvent::Closed {
                thread_id: self.shared.thread_id.clone(),
                terminal_id: self.shared.terminal_id.clone(),
            });
        }
    }
}

impl Drop for TerminalSession {
    fn drop(&mut self) {
        self.shared.closed.store(true, Ordering::SeqCst);
        self.shared.shutdown_handles();
    }
}

fn resolve_cwd(cwd: &Path) -> Result<PathBuf, TerminalError> {
    let resolved = if cwd.as_os_str().is_empty() {
        std::env::current_dir().map_err(|e| TerminalError::InvalidCwd(e.to_string()))?
    } else {
        cwd.to_path_buf()
    };
    if !resolved.is_dir() {
        return Err(TerminalError::InvalidCwd(format!(
            "directory does not exist: {}",
            resolved.display()
        )));
    }
    Ok(resolved)
}

pub(crate) fn resolve_shell(requested: Option<&str>) -> String {
    if let Some(shell) = requested.map(str::trim).filter(|s| !s.is_empty()) {
        return shell.to_string();
    }

    #[cfg(windows)]
    {
        for candidate in ["pwsh.exe", "powershell.exe"] {
            if find_in_path(candidate) {
                return candidate.to_string();
            }
        }
        std::env::var("COMSPEC")
            .ok()
            .filter(|s| !s.trim().is_empty())
            .unwrap_or_else(|| "cmd.exe".to_string())
    }

    #[cfg(not(windows))]
    {
        std::env::var("SHELL")
            .ok()
            .filter(|s| !s.trim().is_empty())
            .unwrap_or_else(|| "/bin/sh".to_string())
    }
}

#[cfg(windows)]
fn find_in_path(exe: &str) -> bool {
    let Some(path_var) = std::env::var_os("PATH") else {
        return false;
    };
    for dir in std::env::split_paths(&path_var) {
        let candidate = dir.join(exe);
        if candidate.is_file() {
            return true;
        }
    }
    false
}

fn build_shell_command(shell: &str, cwd: &Path, env: &[(String, String)]) -> CommandBuilder {
    let mut cmd = CommandBuilder::new(shell);
    cmd.cwd(cwd);
    for (k, v) in env {
        cmd.env(k, v);
    }
    cmd
}

fn default_label(shell: &str, terminal_id: &str) -> String {
    let base = Path::new(shell)
        .file_stem()
        .and_then(|s| s.to_str())
        .filter(|s| !s.is_empty())
        .unwrap_or(terminal_id);
    base.to_string()
}

fn line_ending() -> &'static str {
    #[cfg(windows)]
    {
        "\r\n"
    }
    #[cfg(not(windows))]
    {
        "\n"
    }
}
