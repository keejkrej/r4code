use std::env;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

#[cfg(windows)]
use std::os::windows::process::CommandExt;

use crate::orchestration::errors::Error;

#[cfg(windows)]
pub const CREATE_NO_WINDOW: u32 = 0x0800_0000;

/// Builds a `std::process::Command` for a resolved provider binary that executes cleanly on
/// Windows (wrapping `.cmd`/`.bat` batch shims via `cmd.exe /D /S /C` and applying
/// `CREATE_NO_WINDOW`) as well as Unix platforms.
pub fn build_cli_command(resolved_binary: &str, args: &[String]) -> Command {
    let refs: Vec<&str> = args.iter().map(String::as_str).collect();
    build_cli_command_str(resolved_binary, &refs)
}

/// String-slice variant of [`build_cli_command`].
pub fn build_cli_command_str(resolved_binary: &str, args: &[&str]) -> Command {
    #[cfg(windows)]
    {
        if is_windows_batch_script(resolved_binary) {
            let mut cmd = Command::new("cmd.exe");
            cmd.arg("/D").arg("/S").arg("/C");
            cmd.raw_arg(format_windows_cmd_line(resolved_binary, args));
            cmd.creation_flags(CREATE_NO_WINDOW);
            return cmd;
        }
        let mut cmd = Command::new(resolved_binary);
        cmd.args(args);
        cmd.creation_flags(CREATE_NO_WINDOW);
        cmd
    }
    #[cfg(not(windows))]
    {
        let mut cmd = Command::new(resolved_binary);
        cmd.args(args);
        cmd
    }
}

#[cfg(windows)]
pub fn is_windows_batch_script(path: &str) -> bool {
    let lower = path.to_ascii_lowercase();
    lower.ends_with(".cmd") || lower.ends_with(".bat")
}

#[cfg(windows)]
fn quote_cmd_arg(arg: &str) -> String {
    if arg.is_empty() {
        return "\"\"".to_string();
    }
    let needs_quotes = arg.bytes().any(|b| {
        matches!(
            b,
            b' ' | b'\t' | b'"' | b'&' | b'|' | b'<' | b'>' | b'^' | b'(' | b')' | b'%' | b'!'
        )
    });
    if !needs_quotes {
        return arg.to_string();
    }
    let mut out = String::with_capacity(arg.len() + 2);
    out.push('"');
    let mut backslashes = 0usize;
    for ch in arg.chars() {
        if ch == '\\' {
            backslashes += 1;
        } else if ch == '"' {
            for _ in 0..backslashes * 2 + 1 {
                out.push('\\');
            }
            out.push('"');
            backslashes = 0;
        } else {
            for _ in 0..backslashes {
                out.push('\\');
            }
            backslashes = 0;
            out.push(ch);
        }
    }
    for _ in 0..backslashes * 2 {
        out.push('\\');
    }
    out.push('"');
    out
}

#[cfg(windows)]
fn format_windows_cmd_line(binary: &str, args: &[&str]) -> String {
    // With `cmd.exe /S /C "..."`, cmd strips the outermost pair of quotes and executes the
    // interior command line verbatim, preserving spaces in both the batch path and arguments.
    let mut inner = quote_cmd_arg(binary);
    for arg in args {
        inner.push(' ');
        inner.push_str(&quote_cmd_arg(arg));
    }
    format!("\"{inner}\"")
}

pub fn resolve_provider_binary(binary: &str) -> Result<String, Error> {
    if binary.is_empty() {
        return Err(Error::provider("provider binary is required"));
    }
    if binary.contains(std::path::MAIN_SEPARATOR) || binary.contains('/') {
        if let Some(found) = resolve_executable_candidate(Path::new(binary)) {
            return Ok(found.to_string_lossy().into_owned());
        }
        return Err(Error::provider(format!(
            "provider binary {:?} was not found",
            binary
        )));
    }
    if let Some(found) = look_path_in_env(binary, &env::var("PATH").unwrap_or_default()) {
        return Ok(found);
    }
    for dir in known_provider_directories() {
        let candidate = Path::new(&dir).join(binary);
        if let Some(found) = resolve_executable_candidate(&candidate) {
            return Ok(found.to_string_lossy().into_owned());
        }
    }
    Err(Error::provider(format!(
        "provider binary {:?} was not found in PATH or common CLI locations",
        binary
    )))
}

fn look_path_in_env(binary: &str, path_var: &str) -> Option<String> {
    for dir in env::split_paths(path_var) {
        if dir.as_os_str().is_empty() {
            continue;
        }
        let candidate = dir.join(binary);
        if let Some(found) = resolve_executable_candidate(&candidate) {
            return Some(found.to_string_lossy().into_owned());
        }
    }
    None
}

fn resolve_executable_candidate(candidate: &Path) -> Option<PathBuf> {
    #[cfg(windows)]
    {
        // On Windows, NEVER pick an extensionless POSIX shell script (e.g. `~/.pi/agent/bin/pi`)
        // ahead of a runnable `.exe`/`.cmd`/`.bat`/`.com` binary!
        if has_windows_executable_extension(candidate) && is_executable_file(candidate) {
            return Some(candidate.to_path_buf());
        }
        for ext in windows_pathext() {
            let mut with_ext = candidate.as_os_str().to_os_string();
            with_ext.push(&ext);
            let path = PathBuf::from(with_ext);
            if is_executable_file(&path) {
                return Some(path);
            }
        }
        None
    }
    #[cfg(not(windows))]
    {
        if is_executable_file(candidate) {
            return Some(candidate.to_path_buf());
        }
        None
    }
}

#[cfg(windows)]
fn has_windows_executable_extension(path: &Path) -> bool {
    let Some(ext) = path.extension().and_then(|e| e.to_str()) else {
        return false;
    };
    let lower = format!(".{}", ext.to_ascii_lowercase());
    windows_pathext().iter().any(|allowed| allowed == &lower)
}

#[cfg(windows)]
fn windows_pathext() -> Vec<String> {
    // Always prioritize native executables and batch shims in deterministic order before any
    // exotic PATHEXT entries (.vbs, .js, .msc, etc.).
    let mut exts = vec![
        ".exe".to_string(),
        ".cmd".to_string(),
        ".bat".to_string(),
        ".com".to_string(),
    ];
    if let Ok(raw) = env::var("PATHEXT") {
        for entry in raw.split(';') {
            let trimmed = entry.trim();
            if trimmed.is_empty() {
                continue;
            }
            let normalized = if trimmed.starts_with('.') {
                trimmed.to_ascii_lowercase()
            } else {
                format!(".{}", trimmed.to_ascii_lowercase())
            };
            // Only keep runnable command/executable extensions (avoid picking .py/.js/.vbs over shims).
            if matches!(normalized.as_str(), ".exe" | ".cmd" | ".bat" | ".com")
                && !exts.contains(&normalized)
            {
                exts.push(normalized);
            }
        }
    }
    exts
}

pub fn known_provider_directories() -> Vec<String> {
    let mut dirs = Vec::new();
    let home = env::var("HOME").ok().or_else(dirs_home_fallback);
    if let Some(home) = home {
        let home_path = PathBuf::from(&home);
        for parts in [
            &[".local", "bin"][..],
            &[".pi", "agent", "bin"],
            &[".opencode", "bin"],
            &[".antigravity", "bin"],
            &[".bun", "bin"],
            &[".cargo", "bin"],
            &["bin"],
            &[".npm-global", "bin"],
            &[".volta", "bin"],
            &[".asdf", "shims"],
            &[".mise", "shims"],
            &[".local", "share", "mise", "shims"],
        ] {
            let mut p = home_path.clone();
            for part in parts {
                p.push(part);
            }
            dirs.push(p.to_string_lossy().into_owned());
        }
    }
    #[cfg(windows)]
    {
        if let Ok(local_app_data) = env::var("LOCALAPPDATA") {
            let base = PathBuf::from(local_app_data);
            for suffix in ["cursor-agent", "mise\\shims", "Microsoft\\WinGet\\Links"] {
                dirs.push(base.join(suffix).to_string_lossy().into_owned());
            }
        }
        if let Ok(app_data) = env::var("APPDATA") {
            dirs.push(
                PathBuf::from(app_data)
                    .join("npm")
                    .to_string_lossy()
                    .into_owned(),
            );
        }
    }
    for d in ["/opt/homebrew/bin", "/usr/local/bin", "/usr/bin", "/bin"] {
        dirs.push(d.to_string());
    }
    dirs
}

fn dirs_home_fallback() -> Option<String> {
    env::var("USERPROFILE").ok()
}

pub fn native_environment(extra: &[String]) -> Vec<(String, String)> {
    let mut base: Vec<(String, String)> = env::vars().collect();
    for item in extra {
        if let Some((k, v)) = item.split_once('=') {
            if let Some(existing) = base.iter_mut().find(|(ek, _)| ek == k) {
                existing.1 = v.to_string();
            } else {
                base.push((k.to_string(), v.to_string()));
            }
        }
    }
    let current_path = base
        .iter()
        .find(|(k, _)| k.eq_ignore_ascii_case("PATH"))
        .map(|(_, v)| v.clone())
        .unwrap_or_default();
    let mut parts: Vec<String> = Vec::new();
    let mut seen = std::collections::HashSet::new();
    let separator = if cfg!(windows) { ";" } else { ":" };
    for entry in current_path
        .split(separator)
        .map(|s| s.to_string())
        .chain(known_provider_directories())
    {
        if entry.is_empty() || seen.contains(&entry) {
            continue;
        }
        seen.insert(entry.clone());
        parts.push(entry);
    }
    let joined_path = parts.join(separator);
    if let Some(existing) = base
        .iter_mut()
        .find(|(k, _)| k.eq_ignore_ascii_case("PATH"))
    {
        existing.1 = joined_path;
    } else {
        base.push(("PATH".to_string(), joined_path));
    }
    base
}

fn is_executable_file(path: &Path) -> bool {
    let Ok(meta) = fs::metadata(path) else {
        return false;
    };
    if !meta.is_file() {
        return false;
    }
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        meta.permissions().mode() & 0o111 != 0
    }
    #[cfg(not(unix))]
    {
        true
    }
}

#[cfg(all(test, windows))]
mod windows_tests {
    use super::*;
    use tempfile::TempDir;

    #[test]
    fn resolves_windows_pathext_extensions() {
        let dir = TempDir::new().unwrap();
        let cmd_path = dir.path().join("fake-cli.cmd");
        fs::write(&cmd_path, "@echo off\r\n").unwrap();

        let found = look_path_in_env("fake-cli", &dir.path().to_string_lossy());
        assert_eq!(found.as_deref(), Some(cmd_path.to_string_lossy().as_ref()));

        let direct_without_ext = dir.path().join("fake-cli");
        let resolved = resolve_provider_binary(&direct_without_ext.to_string_lossy())
            .expect("resolve explicit path via PATHEXT");
        assert_eq!(resolved, cmd_path.to_string_lossy());
    }

    #[test]
    fn prefers_cmd_over_extensionless_posix_script_on_windows() {
        let dir = TempDir::new().unwrap();
        let posix_path = dir.path().join("pi");
        let cmd_path = dir.path().join("pi.cmd");
        fs::write(&posix_path, "#!/bin/sh\necho posix\n").unwrap();
        fs::write(&cmd_path, "@echo off\r\necho 1.6.0\r\n").unwrap();

        let found = look_path_in_env("pi", &dir.path().to_string_lossy());
        assert_eq!(found.as_deref(), Some(cmd_path.to_string_lossy().as_ref()));

        let direct = resolve_provider_binary(&posix_path.to_string_lossy())
            .expect("should resolve pi.cmd, not extensionless pi");
        assert_eq!(direct, cmd_path.to_string_lossy());

        // Verify spawning via build_cli_command works cleanly on `.cmd`.
        let out = build_cli_command_str(&direct, &["--version"])
            .output()
            .expect("spawn .cmd");
        assert!(out.status.success());
        assert_eq!(String::from_utf8_lossy(&out.stdout).trim(), "1.6.0");
    }

    #[test]
    fn never_returns_extensionless_posix_script_when_no_pathext_exists() {
        let dir = TempDir::new().unwrap();
        let posix_path = dir.path().join("only-posix");
        fs::write(&posix_path, "#!/bin/sh\necho hi\n").unwrap();
        let found = look_path_in_env("only-posix", &dir.path().to_string_lossy());
        assert!(found.is_none());
    }
}
