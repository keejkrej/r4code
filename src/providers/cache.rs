//! Persisted provider status cache (`~/.r4code/caches/<instanceId>.json`) and cold-start
//! bootstrap hydration from `~/.t3/caches/<id>.json` & `~/.t3/userdata/settings.json`.
//!
//! Security: never reads, caches, or exposes API keys, OAuth tokens, cookies, or emails from
//! external caches.

use std::collections::BTreeMap;
use std::env;
use std::fs;
use std::path::{Path, PathBuf};

use chrono::{DateTime, Utc};
use serde::Deserialize;
use serde_json::Value;

use crate::orchestration::cli::ModelOption;
use crate::providers::types::{
    ModelCapabilitiesInfo, ProviderAuthInfo, ProviderAuthStatus, ProviderHealthState,
    ProviderKind, ProviderModelInfo, ProviderSlashCommand, ProviderSnapshot,
};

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

pub fn default_r4code_state_dir() -> Option<PathBuf> {
    if let Ok(override_dir) = env::var("R4CODE_STATE_DIR") {
        let trimmed = override_dir.trim();
        if !trimmed.is_empty() {
            return Some(PathBuf::from(trimmed));
        }
    }
    home_dir().map(|h| h.join(".r4code"))
}

pub fn default_t3code_dir() -> Option<PathBuf> {
    home_dir().map(|h| h.join(".t3"))
}

pub fn cache_path_for(state_dir: &Path, instance_id: &str) -> PathBuf {
    let safe_id: String = instance_id
        .chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() || c == '-' || c == '_' {
                c
            } else {
                '_'
            }
        })
        .collect();
    state_dir.join("caches").join(format!("{safe_id}.json"))
}

/// Atomically writes a [`ProviderSnapshot`] to `<state_dir>/caches/<instanceId>.json`.
/// Strips any sensitive email field before persisting.
pub fn write_provider_cache(state_dir: &Path, snapshot: &ProviderSnapshot) -> std::io::Result<()> {
    let path = cache_path_for(state_dir, &snapshot.instance_id);
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent)?;
    }
    let mut sanitized = snapshot.clone();
    sanitized.auth.email = None;
    let payload = serde_json::to_vec_pretty(&sanitized)
        .map_err(|e| std::io::Error::new(std::io::ErrorKind::InvalidData, e))?;
    let tmp = path.with_extension(format!("json.tmp.{}", std::process::id()));
    fs::write(&tmp, payload)?;
    if let Err(err) = fs::rename(&tmp, &path) {
        // On Windows rename over existing file can fail in some environments; fall back cleanly.
        let _ = fs::remove_file(&path);
        fs::rename(&tmp, &path).or_else(|_| {
            let _ = fs::remove_file(&tmp);
            Err(err)
        })?;
    }
    Ok(())
}

/// Reads a cached [`ProviderSnapshot`] from `<state_dir>/caches/<instanceId>.json`.
pub fn read_r4code_provider_cache(state_dir: &Path, instance_id: &str) -> Option<ProviderSnapshot> {
    let path = cache_path_for(state_dir, instance_id);
    let raw = fs::read_to_string(path).ok()?;
    let mut snap: ProviderSnapshot = serde_json::from_str(&raw).ok()?;
    if snap.instance_id != instance_id {
        return None;
    }
    snap.auth.email = None;
    Some(snap)
}

/// Cold-start read-only bootstrap from `~/.t3/caches/<t3_id>.json` when `r4code` has no local
/// cache yet. Only parses non-secret display metadata, capabilities, and model catalogs.
pub fn read_t3code_provider_cache(
    t3_dir: &Path,
    instance_id: &str,
    kind: ProviderKind,
) -> Option<ProviderSnapshot> {
    let caches_dir = t3_dir.join("caches");
    let candidates = [
        caches_dir.join(format!("{instance_id}.json")),
        caches_dir.join(format!("{}.json", kind.t3code_id())),
    ];
    let raw = candidates
        .iter()
        .find_map(|p| fs::read_to_string(p).ok())?;
    parse_t3code_cache_json(&raw, instance_id, kind)
}

#[derive(Deserialize, Default)]
#[serde(rename_all = "camelCase")]
struct T3CachedProvider {
    #[serde(default)]
    instance_id: String,
    #[serde(default)]
    display_name: Option<String>,
    #[serde(default)]
    enabled: Option<bool>,
    #[serde(default)]
    installed: bool,
    #[serde(default)]
    version: Option<String>,
    #[serde(default)]
    status: String,
    #[serde(default)]
    message: Option<String>,
    #[serde(default)]
    auth: Option<T3CachedAuth>,
    #[serde(default)]
    models: Vec<T3CachedModel>,
    #[serde(default)]
    slash_commands: Vec<T3CachedSlashCommand>,
    #[serde(default)]
    supported_runtime_modes: Vec<String>,
    #[serde(default)]
    checked_at: Option<String>,
}

#[derive(Deserialize, Default)]
#[serde(rename_all = "camelCase")]
struct T3CachedAuth {
    #[serde(default)]
    status: String,
    #[serde(rename = "type", default)]
    auth_type: Option<String>,
    #[serde(default)]
    label: Option<String>,
}

#[derive(Deserialize, Default)]
#[serde(rename_all = "camelCase")]
struct T3CachedModel {
    #[serde(default)]
    slug: String,
    #[serde(default)]
    name: String,
    #[serde(default)]
    short_name: Option<String>,
    #[serde(default)]
    sub_provider: Option<String>,
    #[serde(default)]
    is_default: bool,
    #[serde(default)]
    is_custom: bool,
    #[serde(default)]
    is_legacy: bool,
    #[serde(default)]
    aliases: Vec<String>,
    #[serde(default)]
    capabilities: Option<T3CachedCapabilities>,
}

#[derive(Deserialize, Default)]
#[serde(rename_all = "camelCase")]
struct T3CachedCapabilities {
    #[serde(default)]
    option_descriptors: Vec<T3OptionDescriptor>,
    #[serde(default)]
    context_window: Option<u64>,
    #[serde(default)]
    max_output_tokens: Option<u64>,
    #[serde(default)]
    supports_images: Option<bool>,
}

#[derive(Deserialize, Default)]
#[serde(rename_all = "camelCase")]
struct T3OptionDescriptor {
    #[serde(default)]
    id: String,
    #[serde(default)]
    label: String,
    #[serde(rename = "type", default)]
    option_type: String,
    #[serde(default)]
    options: Vec<T3OptionChoice>,
    #[serde(default)]
    current_value: Option<Value>,
}

#[derive(Deserialize, Default)]
#[serde(rename_all = "camelCase")]
struct T3OptionChoice {
    #[serde(default)]
    id: String,
    #[serde(default)]
    value: String,
    #[serde(default)]
    is_default: bool,
}

#[derive(Deserialize, Default)]
#[serde(rename_all = "camelCase")]
struct T3CachedSlashCommand {
    #[serde(default)]
    name: String,
    #[serde(default)]
    description: Option<String>,
    #[serde(default)]
    input: Option<T3SlashInput>,
}

#[derive(Deserialize, Default)]
#[serde(rename_all = "camelCase")]
struct T3SlashInput {
    #[serde(default)]
    hint: Option<String>,
}

pub fn parse_t3code_cache_json(
    raw: &str,
    instance_id: &str,
    kind: ProviderKind,
) -> Option<ProviderSnapshot> {
    let parsed: T3CachedProvider = serde_json::from_str(raw).ok()?;
    if parsed.instance_id.is_empty() {
        return None;
    }
    let enabled = parsed.enabled.unwrap_or(true);
    let state = if !enabled {
        ProviderHealthState::Disabled
    } else {
        match parsed.status.to_ascii_lowercase().as_str() {
            "ready" => ProviderHealthState::Ready,
            "error" => ProviderHealthState::Error,
            "disabled" => ProviderHealthState::Disabled,
            _ => ProviderHealthState::Warning,
        }
    };
    let auth = match parsed.auth {
        Some(a) => ProviderAuthInfo {
            status: match a.status.to_ascii_lowercase().as_str() {
                "authenticated" => ProviderAuthStatus::Authenticated,
                "unauthenticated" => ProviderAuthStatus::Unauthenticated,
                _ => ProviderAuthStatus::Unknown,
            },
            method: a.auth_type,
            label: a.label,
            email: None, // Never carry PII/email from external cache
            endpoint: None,
            can_logout: true,
        },
        None => ProviderAuthInfo::default(),
    };

    let models: Vec<ProviderModelInfo> = if !enabled || !parsed.installed {
        Vec::new()
    } else {
        parsed
            .models
            .into_iter()
            .filter(|m| !m.slug.trim().is_empty() && !m.is_custom)
            .map(|m| {
                let mut efforts = Vec::new();
                let mut default_effort = None;
                let mut supports_fast = false;
                let mut supports_thinking = false;
                let mut options = Vec::new();

                if let Some(ref caps) = m.capabilities {
                    for desc in &caps.option_descriptors {
                        let id_lower = desc.id.to_ascii_lowercase();
                        let values: Vec<String> = desc
                            .options
                            .iter()
                            .filter_map(|c| {
                                let v = if !c.value.is_empty() {
                                    &c.value
                                } else {
                                    &c.id
                                };
                                if v.is_empty() {
                                    None
                                } else {
                                    Some(v.clone())
                                }
                            })
                            .collect();
                        let default_val = desc
                            .options
                            .iter()
                            .find(|c| c.is_default)
                            .map(|c| {
                                if !c.value.is_empty() {
                                    c.value.clone()
                                } else {
                                    c.id.clone()
                                }
                            })
                            .or_else(|| {
                                desc.current_value
                                    .as_ref()
                                    .and_then(|v| v.as_str())
                                    .map(str::to_string)
                            });

                        if matches!(
                            id_lower.as_str(),
                            "reasoningeffort"
                                | "reasoning_effort"
                                | "effort"
                                | "thinking"
                                | "thinkinglevel"
                                | "thinking_level"
                                | "thought_level"
                                | "thoughtlevel"
                                | "variant"
                        ) {
                            if !values.is_empty() {
                                efforts = values.clone();
                                default_effort = default_val.clone();
                                supports_thinking = true;
                            } else if desc.option_type == "boolean" {
                                supports_thinking = true;
                            }
                        }
                        if matches!(id_lower.as_str(), "fastmode" | "fast_mode" | "fast") {
                            supports_fast = true;
                        }
                        if id_lower == "servicetier" || id_lower == "service_tier" {
                            if values.iter().any(|v| {
                                let vl = v.to_ascii_lowercase();
                                vl == "priority" || vl == "fast" || vl == "ultrafast"
                            }) {
                                supports_fast = true;
                            }
                        }

                        options.push(ModelOption {
                            id: desc.id.clone(),
                            label: if desc.label.is_empty() {
                                desc.id.clone()
                            } else {
                                desc.label.clone()
                            },
                            option_type: if desc.option_type.is_empty() {
                                "select".to_string()
                            } else {
                                desc.option_type.clone()
                            },
                            values,
                            default: default_val
                                .map(Value::String)
                                .or_else(|| desc.current_value.clone()),
                        });
                    }
                }

                let context_window = m.capabilities.as_ref().and_then(|c| c.context_window);
                let max_output_tokens = m.capabilities.as_ref().and_then(|c| c.max_output_tokens);
                let supports_images = m
                    .capabilities
                    .as_ref()
                    .and_then(|c| c.supports_images)
                    .unwrap_or(true);

                ProviderModelInfo {
                    slug: m.slug,
                    name: m.name,
                    short_name: m.short_name,
                    sub_provider: m.sub_provider,
                    is_default: m.is_default,
                    is_custom: false,
                    is_legacy: m.is_legacy,
                    badge: None,
                    aliases: m.aliases,
                    capabilities: ModelCapabilitiesInfo {
                        reasoning_efforts: efforts,
                        default_effort,
                        supports_fast_mode: supports_fast,
                        supports_fast,
                        supports_thinking,
                        supports_images,
                        context_window,
                        max_output_tokens,
                    },
                    options,
                }
            })
            .collect()
    };

    let slash_commands: Vec<ProviderSlashCommand> = parsed
        .slash_commands
        .into_iter()
        .filter(|c| !c.name.is_empty())
        .map(|c| ProviderSlashCommand {
            name: c.name,
            description: c.description,
            input_hint: c.input.and_then(|i| i.hint),
        })
        .collect();

    let checked_at = parsed
        .checked_at
        .as_deref()
        .and_then(|s| DateTime::parse_from_rfc3339(s).ok())
        .map(|dt| dt.with_timezone(&Utc))
        .unwrap_or_else(Utc::now);

    Some(ProviderSnapshot {
        instance_id: instance_id.to_string(),
        kind,
        display_name: parsed
            .display_name
            .unwrap_or_else(|| kind.display_name().to_string()),
        enabled,
        state,
        installed: parsed.installed,
        binary_path: None,
        version: parsed.version,
        status_message: parsed.message,
        auth,
        models,
        slash_commands,
        supported_runtime_modes: parsed.supported_runtime_modes,
        usage_limits: Vec::new(),
        checked_at,
    })
}

/// Reads enabled/disabled provider overrides from `~/.r4code/settings.json` first, falling back on
/// cold start to `~/.t3/userdata/settings.json` enabled flags when `r4code` hasn't configured
/// provider enablement yet. Never fails if neither file exists.
pub fn load_provider_enabled_overrides(
    r4code_state_dir: Option<&Path>,
    t3code_dir: Option<&Path>,
) -> BTreeMap<ProviderKind, bool> {
    let mut map = BTreeMap::new();

    // 1. Cold-start fallback from `~/.t3/userdata/settings.json` (read-only, enabled flags only).
    if let Some(t3) = t3code_dir {
        let t3_settings = t3.join("userdata").join("settings.json");
        if let Ok(raw) = fs::read_to_string(&t3_settings) {
            if let Ok(val) = serde_json::from_str::<Value>(&raw) {
                for field in ["providers", "providerInstances"] {
                    if let Some(providers) = val.get(field).and_then(|v| v.as_object()) {
                        for (key, entry) in providers {
                            let driver_or_key = entry
                                .get("driver")
                                .and_then(|v| v.as_str())
                                .unwrap_or(key.as_str());
                            if let Some(kind) = ProviderKind::from_instance_id(driver_or_key)
                                .or_else(|| ProviderKind::from_instance_id(key))
                            {
                                if let Some(enabled) =
                                    entry.get("enabled").and_then(|v| v.as_bool())
                                {
                                    map.insert(kind, enabled);
                                }
                            }
                        }
                    }
                }
            }
        }
    }

    // 2. Authoritative overrides from `~/.r4code/settings.json` (takes precedence over t3code).
    if let Some(r4) = r4code_state_dir {
        let r4_settings = r4.join("settings.json");
        if let Ok(raw) = fs::read_to_string(&r4_settings) {
            if let Ok(val) = serde_json::from_str::<Value>(&raw) {
                if let Some(disabled) = val.get("disabledProviders").and_then(|v| v.as_array()) {
                    for item in disabled {
                        if let Some(id) = item.as_str() {
                            if let Some(kind) = ProviderKind::from_instance_id(id) {
                                map.insert(kind, false);
                            }
                        }
                    }
                }
                for field in ["providers", "providerConfigs"] {
                    if let Some(providers) = val.get(field).and_then(|v| v.as_object()) {
                        for (key, entry) in providers {
                            if let Some(kind) = ProviderKind::from_instance_id(key) {
                                if let Some(enabled) =
                                    entry.get("enabled").and_then(|v| v.as_bool())
                                {
                                    map.insert(kind, enabled);
                                }
                            }
                        }
                    }
                }
            }
        }
    }

    map
}
