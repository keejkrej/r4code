use std::collections::HashSet;

use crate::orchestration::cli::{Model, ModelOption};
use crate::orchestration::types::{
    RUNTIME_APPROVAL_REQUIRED, RUNTIME_AUTO, RUNTIME_AUTO_ACCEPT_EDITS, RUNTIME_FULL_ACCESS,
};
use crate::providers::types::{
    ModelCapabilitiesInfo, ProviderKind, ProviderModelInfo, ProviderSlashCommand,
};

fn effort_option(id: &str, values: &[&str], default: &str) -> ModelOption {
    ModelOption {
        id: id.to_string(),
        label: "Reasoning".to_string(),
        option_type: "select".to_string(),
        values: values.iter().map(|s| s.to_string()).collect(),
        default: Some(serde_json::Value::String(default.to_string())),
    }
}

fn fast_mode_option() -> ModelOption {
    ModelOption {
        id: "fastMode".to_string(),
        label: "Fast Mode".to_string(),
        option_type: "boolean".to_string(),
        values: Vec::new(),
        default: Some(serde_json::Value::Bool(false)),
    }
}

#[allow(clippy::too_many_arguments)]
fn manifest_model(
    slug: &str,
    name: &str,
    short_name: Option<&str>,
    is_default: bool,
    is_legacy: bool,
    aliases: &[&str],
    efforts: &[&str],
    default_effort: Option<&str>,
    supports_fast: bool,
    supports_thinking: bool,
    context_window: Option<u64>,
    max_output_tokens: Option<u64>,
) -> ProviderModelInfo {
    let mut options = Vec::new();
    if !efforts.is_empty() {
        options.push(effort_option(
            "effort",
            efforts,
            default_effort.unwrap_or(efforts[0]),
        ));
    }
    if supports_fast {
        options.push(fast_mode_option());
    }
    ProviderModelInfo {
        slug: slug.to_string(),
        name: name.to_string(),
        short_name: short_name.map(str::to_string),
        sub_provider: None,
        is_default,
        is_custom: false,
        is_legacy,
        badge: None,
        aliases: aliases.iter().map(|s| s.to_string()).collect(),
        capabilities: ModelCapabilitiesInfo {
            reasoning_efforts: efforts.iter().map(|s| s.to_string()).collect(),
            default_effort: default_effort.map(str::to_string),
            supports_fast_mode: supports_fast,
            supports_fast,
            supports_thinking,
            supports_images: true,
            context_window,
            max_output_tokens,
        },
        options,
    }
}

/// Exact Claude Code model manifest matching `t3code/apps/server/src/provider/model-manifest.json`.
pub fn claude_manifest_models() -> Vec<ProviderModelInfo> {
    const EFFORTS_FULL: &[&str] = &[
        "low",
        "medium",
        "high",
        "xhigh",
        "max",
        "ultracode",
        "ultrathink",
    ];
    const EFFORTS_4_7: &[&str] = &["low", "medium", "high", "xhigh", "max", "ultrathink"];
    const EFFORTS_4_6: &[&str] = &["low", "medium", "high", "max", "ultrathink"];
    const EFFORTS_4_5: &[&str] = &["low", "medium", "high", "max"];

    vec![
        // Current Claude models
        manifest_model(
            "claude-opus-5-5",
            "Claude Opus 5.5",
            Some("Opus 5.5"),
            true,
            false,
            &["opus", "opus-5.5", "claude-opus-5.5"],
            EFFORTS_FULL,
            Some("medium"),
            true,
            true,
            Some(1_000_000),
            Some(64_000),
        ),
        manifest_model(
            "claude-sonnet-5-5",
            "Claude Sonnet 5.5",
            Some("Sonnet 5.5"),
            false,
            false,
            &["sonnet", "sonnet-5.5", "claude-sonnet-5.5"],
            EFFORTS_FULL,
            Some("high"),
            false,
            true,
            Some(1_000_000),
            Some(64_000),
        ),
        manifest_model(
            "claude-fable-5-2",
            "Claude Fable 5.2",
            Some("Fable 5.2"),
            false,
            false,
            &["fable", "fable-5.2", "claude-fable-5.2"],
            EFFORTS_FULL,
            Some("medium"),
            true,
            true,
            Some(1_000_000),
            Some(64_000),
        ),
        manifest_model(
            "claude-haiku-5-5",
            "Claude Haiku 5.5",
            Some("Haiku 5.5"),
            false,
            false,
            &["haiku", "haiku-5.5", "claude-haiku-5.5"],
            EFFORTS_FULL,
            Some("medium"),
            false,
            true,
            Some(1_000_000),
            Some(32_000),
        ),
        // Legacy Claude models
        manifest_model(
            "claude-fable-5-1",
            "Claude Fable 5.1",
            Some("Fable 5.1"),
            false,
            true,
            &["fable-5.1", "claude-fable-5.1"],
            EFFORTS_FULL,
            Some("medium"),
            false,
            true,
            Some(1_000_000),
            Some(64_000),
        ),
        manifest_model(
            "claude-fable-5",
            "Claude Fable 5",
            Some("Fable 5"),
            false,
            true,
            &[],
            EFFORTS_FULL,
            Some("medium"),
            false,
            true,
            Some(1_000_000),
            Some(64_000),
        ),
        manifest_model(
            "claude-opus-5",
            "Claude Opus 5",
            Some("Opus 5"),
            false,
            true,
            &["opus-5", "claude-opus-5.0", "claude-opus-5-0"],
            EFFORTS_FULL,
            Some("high"),
            true,
            true,
            Some(1_000_000),
            Some(64_000),
        ),
        manifest_model(
            "claude-opus-4-8",
            "Claude Opus 4.8",
            Some("Opus 4.8"),
            false,
            true,
            &["opus-4.8", "claude-opus-4.8"],
            EFFORTS_FULL,
            Some("high"),
            true,
            true,
            Some(1_000_000),
            Some(64_000),
        ),
        manifest_model(
            "claude-opus-4-7",
            "Claude Opus 4.7",
            Some("Opus 4.7"),
            false,
            true,
            &["opus-4.7", "claude-opus-4.7"],
            EFFORTS_4_7,
            Some("xhigh"),
            true,
            true,
            Some(1_000_000),
            Some(64_000),
        ),
        manifest_model(
            "claude-opus-4-6",
            "Claude Opus 4.6",
            Some("Opus 4.6"),
            false,
            true,
            &["opus-4.6", "claude-opus-4.6", "claude-opus-4-6-20251117"],
            EFFORTS_4_6,
            Some("high"),
            true,
            true,
            Some(1_000_000),
            Some(64_000),
        ),
        manifest_model(
            "claude-opus-4-5",
            "Claude Opus 4.5",
            Some("Opus 4.5"),
            false,
            true,
            &[],
            EFFORTS_4_5,
            Some("high"),
            true,
            true,
            Some(200_000),
            Some(32_000),
        ),
        manifest_model(
            "claude-sonnet-5",
            "Claude Sonnet 5",
            Some("Sonnet 5"),
            false,
            true,
            &["sonnet-5", "claude-sonnet-5.0", "claude-sonnet-5-0"],
            EFFORTS_4_7,
            Some("high"),
            false,
            true,
            Some(1_000_000),
            Some(64_000),
        ),
        manifest_model(
            "claude-sonnet-4-6",
            "Claude Sonnet 4.6",
            Some("Sonnet 4.6"),
            false,
            true,
            &["sonnet-4.6", "claude-sonnet-4.6", "claude-sonnet-4-6-20251117"],
            EFFORTS_4_6,
            Some("high"),
            false,
            true,
            Some(200_000),
            Some(64_000),
        ),
        manifest_model(
            "claude-haiku-4-5",
            "Claude Haiku 4.5",
            Some("Haiku 4.5"),
            false,
            true,
            &["haiku-4.5", "claude-haiku-4.5", "claude-haiku-4-5-20251001"],
            &[],
            None,
            false,
            true,
            Some(200_000),
            Some(16_000),
        ),
    ]
}

/// Static manifest models used ONLY when a provider is installed & enabled AND its CLI relies on a
/// curated manifest (Claude Code). Never returns stale/hardcoded fake models for dynamic providers
/// (Codex, Antigravity, Pi, OpenCode, Cursor, Grok, Fx, Kiro, Muse, ACP).
pub fn default_models_for(kind: ProviderKind) -> Vec<ProviderModelInfo> {
    match kind {
        ProviderKind::Claude => claude_manifest_models(),
        _ => Vec::new(),
    }
}

pub fn default_slash_commands_for(kind: ProviderKind) -> Vec<ProviderSlashCommand> {
    let mut cmds = vec![
        ProviderSlashCommand {
            name: "clear".to_string(),
            description: Some("Start a fresh provider session in this thread".to_string()),
            input_hint: None,
        },
        ProviderSlashCommand {
            name: "model".to_string(),
            description: Some("Switch model or provider".to_string()),
            input_hint: Some("[model]".to_string()),
        },
        ProviderSlashCommand {
            name: "plan".to_string(),
            description: Some("Switch to plan interaction mode".to_string()),
            input_hint: None,
        },
        ProviderSlashCommand {
            name: "side".to_string(),
            description: Some("Fork a side chat from the latest turn".to_string()),
            input_hint: Some("[question]".to_string()),
        },
    ];
    match kind {
        ProviderKind::Claude => {
            cmds.push(ProviderSlashCommand {
                name: "compact".to_string(),
                description: Some("Compact conversation context".to_string()),
                input_hint: Some("[instructions]".to_string()),
            });
            cmds.push(ProviderSlashCommand {
                name: "review".to_string(),
                description: Some("Review current branch changes".to_string()),
                input_hint: None,
            });
        }
        ProviderKind::Codex => {
            cmds.push(ProviderSlashCommand {
                name: "review".to_string(),
                description: Some("Run Codex code review".to_string()),
                input_hint: None,
            });
        }
        _ => {}
    }
    cmds
}

pub fn supported_runtime_modes_for(kind: ProviderKind) -> Vec<String> {
    match kind {
        ProviderKind::Codex | ProviderKind::Claude | ProviderKind::Antigravity => vec![
            RUNTIME_APPROVAL_REQUIRED.to_string(),
            RUNTIME_AUTO_ACCEPT_EDITS.to_string(),
            RUNTIME_AUTO.to_string(),
            RUNTIME_FULL_ACCESS.to_string(),
        ],
        ProviderKind::Pi | ProviderKind::Fx | ProviderKind::OpenCode | ProviderKind::Cursor => {
            vec![
                RUNTIME_APPROVAL_REQUIRED.to_string(),
                RUNTIME_AUTO_ACCEPT_EDITS.to_string(),
                RUNTIME_FULL_ACCESS.to_string(),
            ]
        }
        _ => vec![
            RUNTIME_APPROVAL_REQUIRED.to_string(),
            RUNTIME_FULL_ACCESS.to_string(),
        ],
    }
}

fn derive_short_name(slug: &str, name: &str) -> String {
    let trimmed = name.trim();
    let candidate = if let Some(rest) = trimmed.strip_prefix("Claude ") {
        rest
    } else if let Some(rest) = trimmed.strip_prefix("Gemini ") {
        rest
    } else if !trimmed.is_empty() {
        trimmed
    } else {
        slug.rsplit('/').next().unwrap_or(slug)
    };
    candidate.to_string()
}

fn is_codex_legacy_slug(slug: &str) -> bool {
    let lower = slug.to_ascii_lowercase();
    lower.starts_with("gpt-5.")
        || lower.starts_with("gpt-4")
        || lower == "gpt-6-sol"
        || lower.starts_with("o1")
        || lower.starts_with("o3")
        || lower.starts_with("o4")
}

/// Converts live `cli::Model` items from an adapter/probe into rich `ProviderModelInfo` entries,
/// preserving dynamic capabilities, sub-providers, defaults, and manifest hints where applicable.
pub fn merge_live_models(kind: ProviderKind, live: Vec<Model>) -> Vec<ProviderModelInfo> {
    let manifest = default_models_for(kind);
    if live.is_empty() {
        return manifest;
    }

    let mut out = Vec::with_capacity(live.len());
    let mut seen = HashSet::new();

    for model in live {
        if model.id.trim().is_empty() || !seen.insert(model.id.clone()) {
            continue;
        }
        let matched = manifest
            .iter()
            .find(|f| f.slug == model.id || f.aliases.iter().any(|a| a == &model.id));

        let mut efforts = Vec::new();
        let mut default_effort = None;
        let mut supports_fast = false;
        let mut supports_thinking = false;

        for opt in &model.options {
            let id_lower = opt.id.to_ascii_lowercase();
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
                if !opt.values.is_empty() {
                    efforts = opt.values.clone();
                    default_effort = opt
                        .default
                        .as_ref()
                        .and_then(|v| v.as_str())
                        .map(str::to_string);
                    supports_thinking = true;
                } else if opt.option_type == "boolean" {
                    supports_thinking = true;
                }
            }
            if matches!(id_lower.as_str(), "fastmode" | "fast_mode" | "fast") {
                supports_fast = true;
            }
            if id_lower == "servicetier" || id_lower == "service_tier" {
                if opt.values.iter().any(|v| {
                    let vl = v.to_ascii_lowercase();
                    vl == "priority" || vl == "fast" || vl == "ultrafast"
                }) {
                    supports_fast = true;
                }
            }
        }

        let is_legacy = if model.is_legacy {
            true
        } else if let Some(m) = matched {
            m.is_legacy
        } else if kind == ProviderKind::Codex {
            is_codex_legacy_slug(&model.id)
        } else {
            false
        };

        let capabilities = if let Some(m) = matched {
            let fast = supports_fast || m.capabilities.supports_fast || m.capabilities.supports_fast_mode;
            ModelCapabilitiesInfo {
                reasoning_efforts: if efforts.is_empty() {
                    m.capabilities.reasoning_efforts.clone()
                } else {
                    efforts
                },
                default_effort: default_effort.or_else(|| m.capabilities.default_effort.clone()),
                supports_fast_mode: fast,
                supports_fast: fast,
                supports_thinking: supports_thinking || m.capabilities.supports_thinking,
                supports_images: model.supports_images.unwrap_or(m.capabilities.supports_images),
                context_window: model.context_window.or(m.capabilities.context_window),
                max_output_tokens: model.max_output_tokens.or(m.capabilities.max_output_tokens),
            }
        } else {
            ModelCapabilitiesInfo {
                reasoning_efforts: efforts,
                default_effort,
                supports_fast_mode: supports_fast,
                supports_fast,
                supports_thinking,
                supports_images: model.supports_images.unwrap_or(true),
                context_window: model.context_window,
                max_output_tokens: model.max_output_tokens,
            }
        };

        let short_name = model
            .short_name
            .or_else(|| matched.and_then(|m| m.short_name.clone()))
            .or_else(|| Some(derive_short_name(&model.id, &model.label)));

        out.push(ProviderModelInfo {
            slug: model.id,
            name: model.label,
            short_name,
            sub_provider: model.sub_provider,
            is_default: model.is_default || matched.is_some_and(|m| m.is_default),
            is_custom: false,
            is_legacy,
            badge: matched.and_then(|m| m.badge.clone()),
            aliases: matched.map(|m| m.aliases.clone()).unwrap_or_default(),
            capabilities,
            options: model.options,
        });
    }

    // For Claude, append any manifest models not returned by live query so the full catalog stays intact.
    if kind == ProviderKind::Claude {
        for m in manifest {
            if seen.insert(m.slug.clone()) {
                out.push(m);
            }
        }
    }

    // Guarantee at most one primary default; if none flagged, pick preferred or first non-legacy.
    if !out.iter().any(|m| m.is_default) && !out.is_empty() {
        let preferred: &[&str] = match kind {
            ProviderKind::Codex => &["gpt-6-astra", "gpt-6.2-sol", "gpt-6.1-sol"],
            ProviderKind::Claude => &["claude-opus-5-5", "claude-sonnet-5-5"],
            ProviderKind::Antigravity => &["gemini-4-neon", "gemini-4-carbon", "gemini-3.8-flash"],
            ProviderKind::Cursor => &["default", "auto"],
            _ => &[],
        };
        let picked_idx = preferred
            .iter()
            .find_map(|slug| out.iter().position(|m| m.slug == *slug))
            .or_else(|| out.iter().position(|m| !m.is_legacy))
            .unwrap_or(0);
        out[picked_idx].is_default = true;
    }

    out
}
