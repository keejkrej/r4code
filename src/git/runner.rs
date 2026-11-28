use std::ffi::OsStr;
use std::io::Read;
use std::path::Path;
use std::process::{Command, Stdio};
use std::thread;
use std::time::{Duration, Instant};

use crate::git::types::GitError;

pub const DEFAULT_MAX_STDOUT_BYTES: usize = 8 * 1024 * 1024;
pub const DEFAULT_MAX_STDERR_BYTES: usize = 1024 * 1024;
pub const DEFAULT_TIMEOUT: Duration = Duration::from_secs(60);

#[cfg(windows)]
const CREATE_NO_WINDOW: u32 = 0x0800_0000;

#[derive(Debug, Clone)]
pub(crate) struct CommandOutput {
    pub status_code: Option<i32>,
    pub success: bool,
    pub stdout: Vec<u8>,
    pub stderr: String,
    pub stdout_truncated: bool,
}

impl CommandOutput {
    pub fn stdout_string(&self) -> String {
        String::from_utf8_lossy(&self.stdout).into_owned()
    }
}

pub(crate) fn configure_no_window(cmd: &mut Command) {
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        cmd.creation_flags(CREATE_NO_WINDOW);
    }
    #[cfg(not(windows))]
    {
        let _ = cmd;
    }
}

pub(crate) fn run_command_bounded<I, S>(
    program: &str,
    cwd: &Path,
    args: I,
    envs: &[(&str, &str)],
    max_stdout: usize,
    max_stderr: usize,
    timeout: Duration,
) -> Result<CommandOutput, GitError>
where
    I: IntoIterator<Item = S>,
    S: AsRef<OsStr>,
{
    let arg_list: Vec<String> = args
        .into_iter()
        .map(|s| s.as_ref().to_string_lossy().into_owned())
        .collect();

    let mut cmd = Command::new(program);
    configure_no_window(&mut cmd);
    cmd.current_dir(cwd)
        .args(&arg_list)
        .env("GIT_TERMINAL_PROMPT", "0")
        .env("GCM_INTERACTIVE", "never")
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());

    for &(k, v) in envs {
        cmd.env(k, v);
    }

    let mut child = cmd.spawn().map_err(|err| {
        if err.kind() == std::io::ErrorKind::NotFound {
            GitError::Unavailable(format!("'{program}' executable not found in PATH"))
        } else {
            GitError::Io(err)
        }
    })?;

    let stdout_pipe = child.stdout.take();
    let stderr_pipe = child.stderr.take();

    let stdout_handle = thread::spawn(move || read_capped(stdout_pipe, max_stdout));
    let stderr_handle = thread::spawn(move || read_capped(stderr_pipe, max_stderr));

    let start = Instant::now();
    let status = loop {
        match child.try_wait()? {
            Some(status) => break status,
            None => {
                if start.elapsed() >= timeout {
                    let _ = child.kill();
                    let _ = child.wait();
                    let _ = stdout_handle.join();
                    let _ = stderr_handle.join();
                    return Err(GitError::Timeout(format!(
                        "{program} {} timed out after {}s",
                        arg_list.join(" "),
                        timeout.as_secs()
                    )));
                }
                thread::sleep(Duration::from_millis(5));
            }
        }
    };

    let (stdout, stdout_truncated) = stdout_handle.join().unwrap_or_else(|_| (Vec::new(), false));
    let (stderr_bytes, _) = stderr_handle.join().unwrap_or_else(|_| (Vec::new(), false));
    let stderr = String::from_utf8_lossy(&stderr_bytes).into_owned();

    Ok(CommandOutput {
        status_code: status.code(),
        success: status.success(),
        stdout,
        stderr,
        stdout_truncated,
    })
}

fn read_capped<R: Read>(pipe: Option<R>, max_bytes: usize) -> (Vec<u8>, bool) {
    let Some(mut reader) = pipe else {
        return (Vec::new(), false);
    };

    let mut out = Vec::new();
    let mut truncated = false;
    let mut chunk = [0u8; 8192];

    loop {
        match reader.read(&mut chunk) {
            Ok(0) => break,
            Ok(n) => {
                if out.len() < max_bytes {
                    let remain = max_bytes - out.len();
                    let take = remain.min(n);
                    out.extend_from_slice(&chunk[..take]);
                    if take < n {
                        truncated = true;
                    }
                } else {
                    truncated = true;
                }
            }
            Err(_) => break,
        }
    }

    (out, truncated)
}

pub(crate) fn run_git<I, S>(cwd: &Path, args: I) -> Result<CommandOutput, GitError>
where
    I: IntoIterator<Item = S>,
    S: AsRef<OsStr>,
{
    run_git_with_env(cwd, args, &[])
}

pub(crate) fn run_git_with_env<I, S>(
    cwd: &Path,
    args: I,
    envs: &[(&str, &str)],
) -> Result<CommandOutput, GitError>
where
    I: IntoIterator<Item = S>,
    S: AsRef<OsStr>,
{
    let arg_vec: Vec<String> = args
        .into_iter()
        .map(|s| s.as_ref().to_string_lossy().into_owned())
        .collect();
    let out = run_command_bounded(
        "git",
        cwd,
        &arg_vec,
        envs,
        DEFAULT_MAX_STDOUT_BYTES,
        DEFAULT_MAX_STDERR_BYTES,
        DEFAULT_TIMEOUT,
    )?;
    if !out.success {
        return Err(GitError::CommandFailed {
            command: format!("git {}", arg_vec.join(" ")),
            code: out.status_code,
            stderr: out.stderr,
        });
    }
    Ok(out)
}

pub(crate) fn run_git_allow_failure<I, S>(
    cwd: &Path,
    args: I,
    envs: &[(&str, &str)],
    max_stdout: usize,
) -> Result<CommandOutput, GitError>
where
    I: IntoIterator<Item = S>,
    S: AsRef<OsStr>,
{
    run_command_bounded(
        "git",
        cwd,
        args,
        envs,
        max_stdout,
        DEFAULT_MAX_STDERR_BYTES,
        DEFAULT_TIMEOUT,
    )
}

pub(crate) fn run_gh<I, S>(cwd: &Path, args: I) -> Result<CommandOutput, GitError>
where
    I: IntoIterator<Item = S>,
    S: AsRef<OsStr>,
{
    let arg_vec: Vec<String> = args
        .into_iter()
        .map(|s| s.as_ref().to_string_lossy().into_owned())
        .collect();
    let out = run_command_bounded(
        "gh",
        cwd,
        &arg_vec,
        &[],
        DEFAULT_MAX_STDOUT_BYTES,
        DEFAULT_MAX_STDERR_BYTES,
        DEFAULT_TIMEOUT,
    )?;
    if !out.success {
        return Err(GitError::CommandFailed {
            command: format!("gh {}", arg_vec.join(" ")),
            code: out.status_code,
            stderr: out.stderr,
        });
    }
    Ok(out)
}
