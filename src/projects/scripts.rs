//! Project script execution, streaming output/status tracking, and worktree/settle lifecycle hooks.

use std::collections::HashMap;
use std::io::{BufRead, BufReader};
use std::path::Path;
use std::process::{Child, Command, Stdio};
use std::sync::{Arc, Condvar, Mutex};
use std::thread;

use crate::projects::ProjectError;
use crate::projects::types::ProjectScript;

#[cfg(windows)]
const CREATE_NO_WINDOW: u32 = 0x0800_0000;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ScriptStatus {
    Running,
    Exited { code: Option<i32> },
    Stopped,
    Failed(String),
}

struct SharedRunState {
    status: ScriptStatus,
    child: Option<Child>,
}

/// Handle to a running or completed project script with live status and stop/wait controls.
#[derive(Clone)]
pub struct ScriptRunHandle {
    pub script_id: String,
    pub pid: Option<u32>,
    pub stop_on_settle: bool,
    state: Arc<(Mutex<SharedRunState>, Condvar)>,
}

impl std::fmt::Debug for ScriptRunHandle {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("ScriptRunHandle")
            .field("script_id", &self.script_id)
            .field("pid", &self.pid)
            .field("status", &self.status())
            .finish()
    }
}

impl ScriptRunHandle {
    pub fn status(&self) -> ScriptStatus {
        self.state.0.lock().expect("script state lock poisoned").status.clone()
    }

    pub fn is_running(&self) -> bool {
        matches!(self.status(), ScriptStatus::Running)
    }

    /// Terminates the running script process if still active.
    pub fn stop(&self) {
        let (lock, cvar) = &*self.state;
        let mut guard = lock.lock().expect("script state lock poisoned");
        if let Some(child) = guard.child.as_mut() {
            let _ = child.kill();
            let _ = child.wait();
        }
        guard.child = None;
        if matches!(guard.status, ScriptStatus::Running) {
            guard.status = ScriptStatus::Stopped;
        }
        cvar.notify_all();
    }

    /// Blocks until the script exits or is stopped and returns its final status.
    pub fn wait(&self) -> ScriptStatus {
        let (lock, cvar) = &*self.state;
        let mut guard = lock.lock().expect("script state lock poisoned");
        while matches!(guard.status, ScriptStatus::Running) {
            guard = cvar.wait(guard).expect("script condvar wait failed");
        }
        guard.status.clone()
    }
}

fn spawn_shell_command(
    command: &str,
    cwd: &Path,
    extra_env: &[(String, String)],
) -> Result<Child, ProjectError> {
    #[cfg(windows)]
    let mut cmd = {
        use std::os::windows::process::CommandExt;
        let mut c = Command::new("cmd");
        c.args(["/C", command]);
        c.creation_flags(CREATE_NO_WINDOW);
        c
    };

    #[cfg(not(windows))]
    let mut cmd = {
        let mut c = Command::new("sh");
        c.args(["-c", command]);
        c
    };

    cmd.current_dir(cwd)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());

    for (k, v) in extra_env {
        cmd.env(k, v);
    }

    cmd.spawn()
        .map_err(|err| ProjectError::ScriptFailed(format!("failed to spawn script: {err}")))
}

/// Runs a single project script in `cwd`, streaming stdout/stderr chunks to `on_output`
/// and invoking `on_exit` when the process terminates.
pub fn run_project_script(
    script: &ProjectScript,
    cwd: &Path,
    extra_env: &[(String, String)],
    on_output: Box<dyn Fn(&str) + Send + Sync>,
    on_exit: Box<dyn Fn(Option<i32>) + Send + Sync>,
) -> Result<ScriptRunHandle, ProjectError> {
    let mut child = spawn_shell_command(&script.command, cwd, extra_env)?;
    let pid = Some(child.id());
    let stdout = child.stdout.take();
    let stderr = child.stderr.take();

    let state = Arc::new((
        Mutex::new(SharedRunState {
            status: ScriptStatus::Running,
            child: Some(child),
        }),
        Condvar::new(),
    ));
    let output_cb: Arc<dyn Fn(&str) + Send + Sync> = Arc::from(on_output);
    let exit_cb: Arc<dyn Fn(Option<i32>) + Send + Sync> = Arc::from(on_exit);

    let out_handle = stdout.map(|pipe| {
        let cb = Arc::clone(&output_cb);
        thread::spawn(move || {
            let mut reader = BufReader::new(pipe);
            let mut line = String::new();
            while reader.read_line(&mut line).unwrap_or(0) > 0 {
                cb(&line);
                line.clear();
            }
        })
    });

    let err_handle = stderr.map(|pipe| {
        let cb = Arc::clone(&output_cb);
        thread::spawn(move || {
            let mut reader = BufReader::new(pipe);
            let mut line = String::new();
            while reader.read_line(&mut line).unwrap_or(0) > 0 {
                cb(&line);
                line.clear();
            }
        })
    });

    let waiter_state = Arc::clone(&state);
    thread::spawn(move || {
        if let Some(h) = out_handle {
            let _ = h.join();
        }
        if let Some(h) = err_handle {
            let _ = h.join();
        }
        let exit_code = {
            let (lock, cvar) = &*waiter_state;
            let mut guard = lock.lock().expect("script state lock poisoned");
            let code = match guard.child.as_mut() {
                Some(child) => match child.wait() {
                    Ok(status) => {
                        let code = status.code();
                        guard.status = ScriptStatus::Exited { code };
                        code
                    }
                    Err(err) => {
                        guard.status = ScriptStatus::Failed(err.to_string());
                        None
                    }
                },
                None => None,
            };
            guard.child = None;
            cvar.notify_all();
            code
        };
        exit_cb(exit_code);
    });

    Ok(ScriptRunHandle {
        script_id: script.id.clone(),
        pid,
        stop_on_settle: script.stop_on_settle,
        state,
    })
}

/// Manages active project script handles per thread and executes worktree/settle lifecycle hooks.
#[derive(Default)]
pub struct ScriptRunner {
    runs: Mutex<HashMap<String, Vec<ScriptRunHandle>>>,
}

impl ScriptRunner {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn run_script(
        &self,
        thread_id: &str,
        script: &ProjectScript,
        cwd: &Path,
        extra_env: &[(String, String)],
        on_output: Box<dyn Fn(&str) + Send + Sync>,
        on_exit: Box<dyn Fn(Option<i32>) + Send + Sync>,
    ) -> Result<ScriptRunHandle, ProjectError> {
        let handle = run_project_script(script, cwd, extra_env, on_output, on_exit)?;
        let mut guard = self.runs.lock().expect("script runner lock poisoned");
        guard
            .entry(thread_id.to_string())
            .or_default()
            .push(handle.clone());
        Ok(handle)
    }

    /// Runs all scripts marked `run_on_worktree_create`.
    /// Scripts with `async == false` are awaited synchronously before returning; `async == true` run concurrently.
    pub fn run_on_worktree_create(
        &self,
        thread_id: &str,
        scripts: &[ProjectScript],
        cwd: &Path,
        extra_env: &[(String, String)],
        on_output: Arc<dyn Fn(&str, &str) + Send + Sync>,
        on_exit: Arc<dyn Fn(&str, Option<i32>) + Send + Sync>,
    ) -> Result<Vec<ScriptRunHandle>, ProjectError> {
        let mut handles = Vec::new();
        for script in scripts.iter().filter(|s| s.run_on_worktree_create) {
            let sid_out = script.id.clone();
            let sid_exit = script.id.clone();
            let out_cb = Arc::clone(&on_output);
            let exit_cb = Arc::clone(&on_exit);
            let handle = self.run_script(
                thread_id,
                script,
                cwd,
                extra_env,
                Box::new(move |chunk| out_cb(&sid_out, chunk)),
                Box::new(move |code| exit_cb(&sid_exit, code)),
            )?;
            if !script.r#async {
                let status = handle.wait();
                if let ScriptStatus::Failed(msg) = status {
                    return Err(ProjectError::ScriptFailed(msg));
                }
            }
            handles.push(handle);
        }
        Ok(handles)
    }

    /// Executes settle lifecycle: stops any running `stop_on_settle` scripts for `thread_id`,
    /// and (for worktree threads) runs all `run_on_settle` scripts.
    pub fn run_on_settle(
        &self,
        thread_id: &str,
        scripts: &[ProjectScript],
        cwd: &Path,
        is_worktree: bool,
        extra_env: &[(String, String)],
        on_output: Arc<dyn Fn(&str, &str) + Send + Sync>,
        on_exit: Arc<dyn Fn(&str, Option<i32>) + Send + Sync>,
    ) -> Result<Vec<ScriptRunHandle>, ProjectError> {
        {
            let guard = self.runs.lock().expect("script runner lock poisoned");
            if let Some(list) = guard.get(thread_id) {
                for handle in list {
                    if handle.stop_on_settle && handle.is_running() {
                        handle.stop();
                    }
                }
            }
        }

        if !is_worktree {
            return Ok(Vec::new());
        }

        let mut handles = Vec::new();
        for script in scripts.iter().filter(|s| s.run_on_settle) {
            let sid_out = script.id.clone();
            let sid_exit = script.id.clone();
            let out_cb = Arc::clone(&on_output);
            let exit_cb = Arc::clone(&on_exit);
            let handle = self.run_script(
                thread_id,
                script,
                cwd,
                extra_env,
                Box::new(move |chunk| out_cb(&sid_out, chunk)),
                Box::new(move |code| exit_cb(&sid_exit, code)),
            )?;
            handles.push(handle);
        }
        Ok(handles)
    }

    pub fn active_runs(&self, thread_id: &str) -> Vec<ScriptRunHandle> {
        let guard = self.runs.lock().expect("script runner lock poisoned");
        guard
            .get(thread_id)
            .map(|list| list.iter().filter(|h| h.is_running()).cloned().collect())
            .unwrap_or_default()
    }

    pub fn stop_all_for_thread(&self, thread_id: &str) {
        let mut guard = self.runs.lock().expect("script runner lock poisoned");
        if let Some(list) = guard.remove(thread_id) {
            for handle in list {
                handle.stop();
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::projects::types::ProjectScriptIcon;
    use tempfile::TempDir;

    #[test]
    fn runs_script_streams_output_and_captures_exit_code() {
        let dir = TempDir::new().unwrap();
        let script = ProjectScript {
            id: "hello".into(),
            name: "Hello".into(),
            command: "echo r4code_script_ok".into(),
            icon: ProjectScriptIcon::Play,
            run_on_worktree_create: true,
            run_on_settle: false,
            stop_on_settle: false,
            r#async: false,
            preview_url: None,
            auto_open_preview: false,
        };

        let captured = Arc::new(Mutex::new(String::new()));
        let exited = Arc::new(Mutex::new(None));
        let cap_clone = Arc::clone(&captured);
        let exit_clone = Arc::clone(&exited);

        let handle = run_project_script(
            &script,
            dir.path(),
            &[],
            Box::new(move |chunk| {
                cap_clone.lock().unwrap().push_str(chunk);
            }),
            Box::new(move |code| {
                *exit_clone.lock().unwrap() = Some(code);
            }),
        )
        .unwrap();

        let status = handle.wait();
        assert_eq!(status, ScriptStatus::Exited { code: Some(0) });
        assert!(captured.lock().unwrap().contains("r4code_script_ok"));
    }

    #[test]
    fn lifecycle_hooks_run_sync_worktree_create_and_settle() {
        let dir = TempDir::new().unwrap();
        let runner = ScriptRunner::new();
        let scripts = vec![
            ProjectScript {
                id: "setup".into(),
                name: "Setup".into(),
                command: "echo setup_done".into(),
                icon: ProjectScriptIcon::Configure,
                run_on_worktree_create: true,
                run_on_settle: false,
                stop_on_settle: false,
                r#async: false,
                preview_url: None,
                auto_open_preview: false,
            },
            ProjectScript {
                id: "cleanup".into(),
                name: "Cleanup".into(),
                command: "echo settle_done".into(),
                icon: ProjectScriptIcon::Build,
                run_on_worktree_create: false,
                run_on_settle: true,
                stop_on_settle: false,
                r#async: true,
                preview_url: None,
                auto_open_preview: false,
            },
        ];

        let log = Arc::new(Mutex::new(Vec::<String>::new()));
        let log_a = Arc::clone(&log);
        let handles = runner
            .run_on_worktree_create(
                "t1",
                &scripts,
                dir.path(),
                &[],
                Arc::new(move |id, out| log_a.lock().unwrap().push(format!("{id}:{out}"))),
                Arc::new(|_, _| {}),
            )
            .unwrap();
        assert_eq!(handles.len(), 1);
        assert_eq!(handles[0].status(), ScriptStatus::Exited { code: Some(0) });

        // Non-worktree thread skips run_on_settle
        let skipped = runner
            .run_on_settle(
                "t1",
                &scripts,
                dir.path(),
                false,
                &[],
                Arc::new(|_, _| {}),
                Arc::new(|_, _| {}),
            )
            .unwrap();
        assert!(skipped.is_empty());

        // Worktree thread executes run_on_settle
        let log_b = Arc::clone(&log);
        let settle_handles = runner
            .run_on_settle(
                "t1",
                &scripts,
                dir.path(),
                true,
                &[],
                Arc::new(move |id, out| log_b.lock().unwrap().push(format!("{id}:{out}"))),
                Arc::new(|_, _| {}),
            )
            .unwrap();
        assert_eq!(settle_handles.len(), 1);
        assert_eq!(
            settle_handles[0].wait(),
            ScriptStatus::Exited { code: Some(0) }
        );

        let entries = log.lock().unwrap().join("\n");
        assert!(entries.contains("setup:setup_done"));
        assert!(entries.contains("cleanup:settle_done"));
    }
}
