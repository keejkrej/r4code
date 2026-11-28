use std::env;
use std::io::Read;
use std::path::PathBuf;
use std::process::Stdio;
use std::thread;
use std::time::{Duration, Instant};

use chrono::{DateTime, Utc};
use serde::Deserialize;

use crate::orchestration::cli::{
    build_cli_command_str, probe_acp_live, probe_codex_live, probe_pi_live,
    resolve_provider_binary, Model, ModelOption,
};
use crate::providers::types::{
    ProviderAuthInfo, ProviderAuthStatus, ProviderInstanceConfig, ProviderKind,
    ProviderRegistryError, UsageLimitWindow,
};

/// Raised from 3s to 10s so Node/TypeScript CLIs (`pi.cmd`, `opencode`, `cursor-agent.cmd`)
/// resolve reliably on cold start.
pub const VERSION_PROBE_TIMEOUT: Duration = Duration::from_secs(10);
const AUTH_SUBCOMMAND_TIMEOUT: Duration = Duration::from_secs(10);
const LIVE_MODEL_PROBE_TIMEOUT: Duration = Duration::from_secs(12);
const LOGIN_GRACE_WINDOW: Duration = Duration::from_millis(1200);

#[derive(Debug, Clone)]
pub struct BinaryProbeResult {
    pub installed: bool,
    pub binary_path: Option<String>,
    pub version: Option<String>,
    pub error: Option<String>,
}

#[derive(Debug, Clone, Default)]
pub struct LiveProviderProbeResult {
    pub models: Vec<Model>,
    pub auth_override: Option<ProviderAuthInfo>,
    pub version_override: Option<String>,
    pub usage_limits: Vec<UsageLimitWindow>,
    pub error: Option<String>,
}

pub fn probe_binary(config: &ProviderInstanceConfig) -> BinaryProbeResult {
    let binary_name = match (&config.binary_override, config.kind.default_binary()) {
        (Some(custom), _) if !custom.trim().is_empty() => custom.as_str(),
        (_, Some(default_bin)) => default_bin,
        _ => {
            return BinaryProbeResult {
                installed: false,
                binary_path: None,
                version: None,
                error: Some("no binary configured".to_string()),
            };
        }
    };

    let Ok(resolved) = resolve_provider_binary(binary_name) else {
        return BinaryProbeResult {
            installed: false,
            binary_path: None,
            version: None,
            error: Some(format!("{binary_name} not found in PATH")),
        };
    };

    let version = read_version_line(&resolved);
    BinaryProbeResult {
        installed: true,
        binary_path: Some(resolved),
        version,
        error: None,
    }
}

fn read_bounded_pipe<R: Read>(pipe: Option<R>, max_bytes: usize) -> Vec<u8> {
    let Some(mut reader) = pipe else {
        return Vec::new();
    };
    let mut out = Vec::new();
    let mut buf = [0u8; 4096];
    loop {
        match reader.read(&mut buf) {
            Ok(0) | Err(_) => break,
            Ok(n) => {
                let remain = max_bytes.saturating_sub(out.len());
                if remain > 0 {
                    out.extend_from_slice(&buf[..n.min(remain)]);
                }
            }
        }
    }
    out
}

fn run_with_timeout(
    binary: &str,
    args: &[&str],
    timeout: Duration,
    kill_on_timeout: bool,
    max_output_bytes: usize,
) -> Result<(Option<bool>, String, String), ProviderRegistryError> {
    let mut cmd = build_cli_command_str(binary, args);
    cmd.stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());

    let mut child = cmd
        .spawn()
        .map_err(|e| ProviderRegistryError::AuthFailed(format!("spawn {binary}: {e}")))?;

    let stdout_pipe = child.stdout.take();
    let stderr_pipe = child.stderr.take();
    let out_handle = thread::spawn(move || read_bounded_pipe(stdout_pipe, max_output_bytes));
    let err_handle = thread::spawn(move || read_bounded_pipe(stderr_pipe, 64 * 1024));

    let start = Instant::now();
    let exited_ok = loop {
        match child.try_wait() {
            Ok(Some(status)) => break Some(status.success()),
            Ok(None) => {
                if start.elapsed() >= timeout {
                    if kill_on_timeout {
                        let _ = child.kill();
                        let _ = child.wait();
                    }
                    break None;
                }
                thread::sleep(Duration::from_millis(15));
            }
            Err(_) => {
                if kill_on_timeout {
                    let _ = child.kill();
                }
                break None;
            }
        }
    };

    if exited_ok.is_none() && !kill_on_timeout {
        // Process is intentionally left running (e.g., interactive browser OAuth flow).
        return Ok((None, String::new(), String::new()));
    }

    let stdout = String::from_utf8_lossy(&out_handle.join().unwrap_or_default())
        .trim()
        .to_string();
    let stderr = String::from_utf8_lossy(&err_handle.join().unwrap_or_default())
        .trim()
        .to_string();
    Ok((exited_ok, stdout, stderr))
}

/// Extracts a clean version string from CLI `--version` output (e.g. `codex-cli 0.172.0` -> `0.172.0`,
/// `2.1.332 (Claude Code)` -> `2.1.332`, `agy_acp_server_1.5.19` -> `1.5.19`, `1.6.0` -> `1.6.0`).
pub fn normalize_version_string(raw: &str) -> Option<String> {
    let first_line = raw.lines().find(|l| !l.trim().is_empty())?.trim();
    if first_line.is_empty() {
        return None;
    }
    // Look for date-version (Cursor: `2026.05.09-abc1234`) or semver (`X.Y.Z[-pre]`).
    for token in first_line.split_whitespace() {
        let cleaned = token
            .trim_start_matches("agy_acp_server_")
            .trim_start_matches('v')
            .trim_matches(|c: char| !c.is_ascii_alphanumeric() && c != '.' && c != '-');
        if cleaned.split('.').count() >= 3
            && cleaned
                .chars()
                .next()
                .is_some_and(|c| c.is_ascii_digit())
        {
            return Some(cleaned.to_string());
        }
    }
    Some(first_line.chars().take(80).collect())
}

fn read_version_line(binary: &str) -> Option<String> {
    let (exited, stdout, stderr) =
        run_with_timeout(binary, &["--version"], VERSION_PROBE_TIMEOUT, true, 64 * 1024).ok()?;
    let _ = exited?;
    let combined = if !stdout.is_empty() { stdout } else { stderr };
    normalize_version_string(&combined)
}

fn home_dir() -> Option<PathBuf> {
    #[cfg(windows)]
    {
        env::var_os("USERPROFILE")
            .or_else(|| env::var_os("HOME"))
            .map(PathBuf::from)
    }
    #[cfg(not(windows))]
    {
        env::var_os("HOME")
            .or_else(|| env::var_os("USERPROFILE"))
            .map(PathBuf::from)
    }
}

/// Probes real provider auth status (never reads or exposes secrets, tokens, or emails).
pub fn probe_auth(kind: ProviderKind, config: &ProviderInstanceConfig) -> ProviderAuthInfo {
    probe_auth_with_binary(kind, config, None)
}

pub fn probe_auth_with_binary(
    kind: ProviderKind,
    config: &ProviderInstanceConfig,
    resolved_binary: Option<&str>,
) -> ProviderAuthInfo {
    let has_env = |key: &str| {
        config.env.get(key).is_some_and(|v| !v.is_empty())
            || env::var(key).is_ok_and(|v| !v.is_empty())
    };
    let home = home_dir();

    match kind {
        ProviderKind::Codex => {
            if has_env("OPENAI_API_KEY") {
                return ProviderAuthInfo {
                    status: ProviderAuthStatus::Authenticated,
                    method: Some("api-key".to_string()),
                    label: Some("OpenAI API Key".to_string()),
                    can_logout: false,
                    ..Default::default()
                };
            }
            let auth_file = home.as_ref().map(|h| h.join(".codex").join("auth.json"));
            if auth_file.as_ref().is_some_and(|p| p.is_file()) {
                return ProviderAuthInfo {
                    status: ProviderAuthStatus::Authenticated,
                    method: Some("oauth".to_string()),
                    label: Some("Codex CLI session".to_string()),
                    can_logout: true,
                    ..Default::default()
                };
            }
            ProviderAuthInfo {
                status: ProviderAuthStatus::Unauthenticated,
                ..Default::default()
            }
        }
        ProviderKind::Claude => {
            if has_env("ANTHROPIC_API_KEY") {
                return ProviderAuthInfo {
                    status: ProviderAuthStatus::Authenticated,
                    method: Some("api-key".to_string()),
                    label: Some("ANTHROPIC_API_KEY".to_string()),
                    can_logout: false,
                    ..Default::default()
                };
            }
            // Real check via `claude auth status` (NEVER rely on `~/.claude.json` existence!).
            let bin_owned;
            let bin = match resolved_binary {
                Some(b) => Some(b),
                None => {
                    let name = config
                        .binary_override
                        .as_deref()
                        .filter(|s| !s.trim().is_empty())
                        .unwrap_or("claude");
                    bin_owned = resolve_provider_binary(name).ok();
                    bin_owned.as_deref()
                }
            };
            if let Some(claude_bin) = bin {
                if let Some(auth) = probe_claude_auth_status(claude_bin) {
                    return auth;
                }
            }
            ProviderAuthInfo {
                status: ProviderAuthStatus::Unauthenticated,
                label: Some("Not signed in".to_string()),
                ..Default::default()
            }
        }
        ProviderKind::Cursor => {
            if has_env("CURSOR_API_KEY") {
                return ProviderAuthInfo {
                    status: ProviderAuthStatus::Authenticated,
                    method: Some("api-key".to_string()),
                    label: Some("Cursor API Key".to_string()),
                    can_logout: false,
                    ..Default::default()
                };
            }
            if let Some(bin) = resolved_binary {
                if let Ok((_, stdout, stderr)) =
                    run_with_timeout(bin, &["status"], Duration::from_secs(8), true, 16 * 1024)
                {
                    let combined = format!("{stdout}\n{stderr}");
                    let lower = combined.to_ascii_lowercase();
                    if lower.contains("logged in") || lower.contains("login successful") {
                        return ProviderAuthInfo {
                            status: ProviderAuthStatus::Authenticated,
                            method: Some("oauth".to_string()),
                            label: Some("Cursor account".to_string()),
                            can_logout: true,
                            ..Default::default()
                        };
                    }
                    if lower.contains("not logged in") || lower.contains("unauthenticated") {
                        return ProviderAuthInfo {
                            status: ProviderAuthStatus::Unauthenticated,
                            label: Some("Not signed in".to_string()),
                            ..Default::default()
                        };
                    }
                }
            }
            ProviderAuthInfo {
                status: ProviderAuthStatus::Unknown,
                ..Default::default()
            }
        }
        ProviderKind::Grok => {
            if has_env("XAI_API_KEY") {
                ProviderAuthInfo {
                    status: ProviderAuthStatus::Authenticated,
                    method: Some("api-key".to_string()),
                    label: Some("XAI_API_KEY".to_string()),
                    can_logout: false,
                    ..Default::default()
                }
            } else {
                ProviderAuthInfo {
                    status: ProviderAuthStatus::Unauthenticated,
                    ..Default::default()
                }
            }
        }
        ProviderKind::Antigravity => {
            if has_env("GEMINI_API_KEY") {
                return ProviderAuthInfo {
                    status: ProviderAuthStatus::Authenticated,
                    method: Some("api-key".to_string()),
                    label: Some("Gemini API Key".to_string()),
                    can_logout: false,
                    ..Default::default()
                };
            }
            let agy_dir = home.as_ref().map(|h| h.join(".gemini").join("antigravity"));
            if agy_dir.as_ref().is_some_and(|p| p.is_dir()) {
                ProviderAuthInfo {
                    status: ProviderAuthStatus::Authenticated,
                    method: Some("oauth".to_string()),
                    label: Some("Google account".to_string()),
                    can_logout: true,
                    ..Default::default()
                }
            } else {
                ProviderAuthInfo {
                    status: ProviderAuthStatus::Unknown,
                    ..Default::default()
                }
            }
        }
        ProviderKind::Pi | ProviderKind::OpenCode => ProviderAuthInfo {
            status: ProviderAuthStatus::Unknown,
            ..Default::default()
        },
        _ => ProviderAuthInfo {
            status: ProviderAuthStatus::Unknown,
            ..Default::default()
        },
    }
}

#[derive(Deserialize, Default)]
#[serde(rename_all = "camelCase")]
struct ClaudeAuthStatusJson {
    #[serde(default)]
    logged_in: bool,
    #[serde(default)]
    auth_method: Option<String>,
    #[serde(default)]
    api_provider: Option<String>,
}

fn probe_claude_auth_status(claude_bin: &str) -> Option<ProviderAuthInfo> {
    let (exited, stdout, stderr) = run_with_timeout(
        claude_bin,
        &["auth", "status"],
        Duration::from_secs(8),
        true,
        32 * 1024,
    )
    .ok()?;
    let _ = exited?;
    let payload = if !stdout.is_empty() { &stdout } else { &stderr };
    if let Ok(parsed) = serde_json::from_str::<ClaudeAuthStatusJson>(payload) {
        if parsed.logged_in {
            let method = parsed
                .auth_method
                .filter(|m| !m.is_empty() && m != "none")
                .unwrap_or_else(|| "oauth".to_string());
            let label = match method.as_str() {
                "api_key" | "api-key" => "Anthropic API Key".to_string(),
                _ => match parsed.api_provider.as_deref() {
                    Some("bedrock") => "Amazon Bedrock".to_string(),
                    Some("vertex") => "Google Vertex AI".to_string(),
                    _ => "Claude account".to_string(),
                },
            };
            return Some(ProviderAuthInfo {
                status: ProviderAuthStatus::Authenticated,
                method: Some(method),
                label: Some(label),
                can_logout: true,
                ..Default::default()
            });
        }
        return Some(ProviderAuthInfo {
            status: ProviderAuthStatus::Unauthenticated,
            method: parsed.auth_method,
            label: Some("Not signed in".to_string()),
            can_logout: false,
            ..Default::default()
        });
    }
    let lower = payload.to_ascii_lowercase();
    if lower.contains("not logged in") || lower.contains("\"loggedin\": false") {
        return Some(ProviderAuthInfo {
            status: ProviderAuthStatus::Unauthenticated,
            label: Some("Not signed in".to_string()),
            ..Default::default()
        });
    }
    None
}

/// Executes the real live model/auth/rate-limit probe for an installed & enabled provider.
pub fn probe_provider_live(
    cfg: &ProviderInstanceConfig,
    resolved_binary: &str,
    cwd: &str,
) -> LiveProviderProbeResult {
    match cfg.kind {
        ProviderKind::Codex => {
            match probe_codex_live(resolved_binary, &cfg.extra_args, cwd, LIVE_MODEL_PROBE_TIMEOUT)
            {
                Ok(live) => {
                    let auth_override = live.authenticated.map(|authed| ProviderAuthInfo {
                        status: if authed {
                            ProviderAuthStatus::Authenticated
                        } else {
                            ProviderAuthStatus::Unauthenticated
                        },
                        method: live.auth_method.clone(),
                        label: live.auth_label.clone(),
                        can_logout: live.auth_method.as_deref() == Some("oauth"),
                        ..Default::default()
                    });
                    let usage_limits = live
                        .rate_limits
                        .into_iter()
                        .map(|w| UsageLimitWindow {
                            label: w.label,
                            used_percent: w.used_percent,
                            resets_at: w
                                .resets_at_epoch_secs
                                .and_then(|ts| DateTime::<Utc>::from_timestamp(ts, 0)),
                        })
                        .collect();
                    LiveProviderProbeResult {
                        models: live.models,
                        auth_override,
                        version_override: None,
                        usage_limits,
                        error: None,
                    }
                }
                Err(err) => LiveProviderProbeResult {
                    error: Some(err.to_string()),
                    ..Default::default()
                },
            }
        }
        ProviderKind::Antigravity => {
            let mut args = vec!["acp".to_string(), "--disable-telemetry".to_string()];
            args.extend(cfg.extra_args.iter().cloned());
            match probe_acp_live(resolved_binary, &args, cwd, LIVE_MODEL_PROBE_TIMEOUT) {
                Ok(live) => {
                    let auth_override = if !live.models.is_empty() {
                        Some(ProviderAuthInfo {
                            status: ProviderAuthStatus::Authenticated,
                            method: Some("oauth".to_string()),
                            label: Some("Google account".to_string()),
                            can_logout: true,
                            ..Default::default()
                        })
                    } else {
                        None
                    };
                    LiveProviderProbeResult {
                        models: live.models,
                        auth_override,
                        version_override: live
                            .server_version
                            .as_deref()
                            .and_then(normalize_version_string),
                        usage_limits: Vec::new(),
                        error: None,
                    }
                }
                Err(err) => {
                    let msg = err.to_string();
                    let lower = msg.to_ascii_lowercase();
                    let auth_override = if lower.contains("sign in")
                        || lower.contains("unauthenticated")
                        || lower.contains("auth")
                    {
                        Some(ProviderAuthInfo {
                            status: ProviderAuthStatus::Unauthenticated,
                            label: Some("Sign in with Google".to_string()),
                            ..Default::default()
                        })
                    } else {
                        None
                    };
                    LiveProviderProbeResult {
                        auth_override,
                        error: Some(msg),
                        ..Default::default()
                    }
                }
            }
        }
        ProviderKind::Pi => {
            match probe_pi_live(resolved_binary, &cfg.extra_args, cwd, LIVE_MODEL_PROBE_TIMEOUT) {
                Ok(models) => {
                    let auth_override = if !models.is_empty() {
                        Some(ProviderAuthInfo {
                            status: ProviderAuthStatus::Authenticated,
                            method: Some("pi-rpc".to_string()),
                            label: Some(format!("{} models configured", models.len())),
                            can_logout: false,
                            ..Default::default()
                        })
                    } else {
                        Some(ProviderAuthInfo {
                            status: ProviderAuthStatus::Unauthenticated,
                            label: Some("No Pi models configured".to_string()),
                            ..Default::default()
                        })
                    };
                    LiveProviderProbeResult {
                        models,
                        auth_override,
                        ..Default::default()
                    }
                }
                Err(err) => LiveProviderProbeResult {
                    error: Some(err.to_string()),
                    ..Default::default()
                },
            }
        }
        ProviderKind::OpenCode => probe_opencode_models(resolved_binary),
        ProviderKind::Cursor => probe_cursor_models(resolved_binary),
        ProviderKind::Fx | ProviderKind::AcpRegistry => {
            let args = if cfg.extra_args.is_empty() {
                vec!["acp".to_string()]
            } else {
                cfg.extra_args.clone()
            };
            match probe_acp_live(resolved_binary, &args, cwd, LIVE_MODEL_PROBE_TIMEOUT) {
                Ok(live) => LiveProviderProbeResult {
                    models: live.models,
                    version_override: live
                        .server_version
                        .as_deref()
                        .and_then(normalize_version_string),
                    ..Default::default()
                },
                Err(err) => LiveProviderProbeResult {
                    error: Some(err.to_string()),
                    ..Default::default()
                },
            }
        }
        ProviderKind::Claude => {
            // Claude Code uses the curated manifest (merged in catalog.rs).
            LiveProviderProbeResult::default()
        }
        ProviderKind::Grok | ProviderKind::Kiro | ProviderKind::Muse => {
            LiveProviderProbeResult::default()
        }
    }
}

fn format_model_display_name(raw_id: &str) -> String {
    let bare = raw_id.rsplit('/').next().unwrap_or(raw_id);
    bare.split(['-', '_'])
        .filter(|s| !s.is_empty())
        .map(|part| match part.to_ascii_lowercase().as_str() {
            "gpt" => "GPT".to_string(),
            "ai" => "AI".to_string(),
            "oss" => "OSS".to_string(),
            "pro" => "Pro".to_string(),
            "mini" => "Mini".to_string(),
            "nano" => "Nano".to_string(),
            "flash" => "Flash".to_string(),
            "claude" => "Claude".to_string(),
            "gemini" => "Gemini".to_string(),
            "grok" => "Grok".to_string(),
            "opus" => "Opus".to_string(),
            "sonnet" => "Sonnet".to_string(),
            "haiku" => "Haiku".to_string(),
            "fable" => "Fable".to_string(),
            _ => {
                let mut chars = part.chars();
                match chars.next() {
                    Some(first) => {
                        let mut s = first.to_uppercase().to_string();
                        s.push_str(chars.as_str());
                        s
                    }
                    None => String::new(),
                }
            }
        })
        .collect::<Vec<_>>()
        .join(" ")
}

/// Probes `opencode models` (supports both plain `<provider>/<model>` lines and verbose JSON blocks).
fn probe_opencode_models(opencode_bin: &str) -> LiveProviderProbeResult {
    let res = run_with_timeout(
        opencode_bin,
        &["models"],
        LIVE_MODEL_PROBE_TIMEOUT,
        true,
        4 * 1024 * 1024,
    );
    let Ok((Some(true), stdout, _)) = res else {
        return LiveProviderProbeResult {
            error: Some("Failed to list OpenCode models".to_string()),
            ..Default::default()
        };
    };

    let mut models = Vec::new();
    for line in stdout.lines() {
        let trimmed = line.trim();
        if trimmed.is_empty()
            || trimmed.starts_with("DESCRIPTION")
            || trimmed.starts_with("USAGE")
            || trimmed.starts_with("GLOBAL")
            || trimmed.contains(' ')
        {
            continue;
        }
        let (sub_provider, bare) = match trimmed.split_once('/') {
            Some((prov, rest)) if !prov.is_empty() && !rest.is_empty() => {
                (Some(prov.to_string()), rest)
            }
            _ => (None, trimmed),
        };
        let label = format_model_display_name(bare);
        models.push(Model {
            id: trimmed.to_string(),
            label,
            sub_provider,
            ..Default::default()
        });
    }

    let auth_override = if !models.is_empty() {
        Some(ProviderAuthInfo {
            status: ProviderAuthStatus::Authenticated,
            method: Some("cli".to_string()),
            label: Some(format!("{} models", models.len())),
            can_logout: false,
            ..Default::default()
        })
    } else {
        None
    };

    LiveProviderProbeResult {
        models,
        auth_override,
        ..Default::default()
    }
}

/// Probes `cursor-agent --list-models` when available. Gracefully returns empty models when the
/// CLI prints a diagnostic like `"No models available for this account."` so cached SDK models
/// are preserved.
fn probe_cursor_models(cursor_bin: &str) -> LiveProviderProbeResult {
    let Ok((Some(true), stdout, _)) = run_with_timeout(
        cursor_bin,
        &["--list-models"],
        Duration::from_secs(10),
        true,
        512 * 1024,
    ) else {
        return LiveProviderProbeResult::default();
    };

    let mut models = Vec::new();
    for line in stdout.lines() {
        let trimmed = line.trim();
        if trimmed.is_empty() {
            continue;
        }
        let lower = trimmed.to_ascii_lowercase();
        if lower.starts_with("no models")
            || lower.starts_with("available models")
            || lower.starts_with("tip:")
            || lower.starts_with("loading")
            || lower.starts_with("error")
        {
            continue;
        }
        // Formats observed: `slug - Display Name (default)` or `slug`
        let (slug_part, name_part) = if let Some((left, right)) = trimmed.split_once(" - ") {
            (left.trim(), right.trim())
        } else {
            let first = trimmed.split_whitespace().next().unwrap_or("");
            (first, "")
        };
        if slug_part.is_empty()
            || slug_part.contains(' ')
            || !slug_part
                .chars()
                .all(|c| c.is_ascii_alphanumeric() || matches!(c, '-' | '_' | '.' | '/'))
        {
            continue;
        }
        let is_default = lower.contains("(default)") || slug_part == "default" || slug_part == "auto";
        let clean_name = name_part
            .replace("(default)", "")
            .replace("(current)", "")
            .trim()
            .to_string();
        let label = if clean_name.is_empty() {
            format_model_display_name(slug_part)
        } else {
            clean_name
        };
        models.push(Model {
            id: slug_part.to_string(),
            label,
            is_default,
            options: Vec::<ModelOption>::new(),
            ..Default::default()
        });
    }

    LiveProviderProbeResult {
        models,
        ..Default::default()
    }
}

pub fn login_command_for(kind: ProviderKind) -> Option<&'static [&'static str]> {
    match kind {
        ProviderKind::Codex => Some(&["login"]),
        ProviderKind::Claude => Some(&["auth", "login"]),
        ProviderKind::Antigravity => Some(&["auth", "login"]),
        ProviderKind::Cursor => Some(&["login"]),
        ProviderKind::Kiro => Some(&["login"]),
        _ => None,
    }
}

pub fn logout_command_for(kind: ProviderKind) -> Option<&'static [&'static str]> {
    match kind {
        ProviderKind::Codex => Some(&["logout"]),
        ProviderKind::Claude => Some(&["auth", "logout"]),
        ProviderKind::Antigravity => Some(&["auth", "logout"]),
        ProviderKind::Cursor => Some(&["logout"]),
        ProviderKind::Kiro => Some(&["logout"]),
        _ => None,
    }
}

/// Launches an interactive login subcommand without blocking indefinitely when the CLI
/// stays open awaiting a browser OAuth callback.
pub fn spawn_login_subcommand(
    binary: &str,
    args: &[&str],
) -> Result<String, ProviderRegistryError> {
    let (exited, stdout, stderr) =
        run_with_timeout(binary, args, LOGIN_GRACE_WINDOW, false, 64 * 1024)?;
    match exited {
        Some(true) => Ok(if !stdout.is_empty() {
            stdout
        } else if !stderr.is_empty() {
            stderr
        } else {
            format!("Login completed for {binary}")
        }),
        Some(false) => {
            let msg = if !stderr.is_empty() { stderr } else { stdout };
            Err(ProviderRegistryError::AuthFailed(msg))
        }
        None => Ok(format!(
            "Launched interactive login ({binary} {})",
            args.join(" ")
        )),
    }
}

pub fn run_auth_subcommand(
    binary: &str,
    args: &[&str],
) -> Result<String, ProviderRegistryError> {
    let (exited, stdout, stderr) =
        run_with_timeout(binary, args, AUTH_SUBCOMMAND_TIMEOUT, true, 64 * 1024)?;
    match exited {
        Some(true) => Ok(if !stdout.is_empty() { stdout } else { stderr }),
        Some(false) => {
            let msg = if !stderr.is_empty() { stderr } else { stdout };
            Err(ProviderRegistryError::AuthFailed(msg))
        }
        None => Err(ProviderRegistryError::AuthFailed(format!(
            "{binary} {} timed out after {}s",
            args.join(" "),
            AUTH_SUBCOMMAND_TIMEOUT.as_secs()
        ))),
    }
}
