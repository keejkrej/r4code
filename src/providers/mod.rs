//! Provider registry, health/auth discovery, model catalog, status cache, and local usage scanner.

pub mod cache;
pub mod catalog;
pub mod probe;
pub mod registry;
pub mod types;
pub mod usage;

pub use cache::*;
pub use catalog::*;
pub use probe::*;
pub use registry::*;
pub use types::*;
pub use usage::*;

#[cfg(test)]
mod tests {
    use std::fs;
    use std::sync::Arc;

    use tempfile::TempDir;

    use crate::orchestration::cli::Executor;
    use crate::orchestration::command::{
        Command, CommandPayload, CreateThread, DispatchMessage, DispatchMode,
        COMMAND_MESSAGE_DISPATCH, COMMAND_THREAD_CREATE, DISPATCH_START_IMMEDIATELY,
    };
    use crate::orchestration::orchestrator::Orchestrator;
    use crate::orchestration::provider::{
        IngestInput, ProviderEvent, PROVIDER_EVENT_TURN_UPDATED,
    };
    use crate::orchestration::types::{
        ModelSelection, ProviderTurn, TokenUsage, PROVIDER_TURN_COMPLETED,
    };

    use super::*;

    #[test]
    fn isolated_registry_never_injects_hardcoded_models_for_unprobed_or_disabled_providers() {
        let orch = Arc::new(Orchestrator::new_in_memory());
        let exec = Arc::new(Executor::new(Arc::clone(&orch)));
        exec.register_defaults();
        let reg = ProviderRegistry::new_isolated(exec);

        let all = reg.list();
        assert_eq!(all.len(), 11);
        for kind in ProviderKind::ALL {
            let snap = reg
                .get(kind.as_instance_id())
                .expect("snapshot for every built-in kind");
            assert_eq!(snap.kind, *kind);
            assert!(
                snap.models.is_empty(),
                "uninstalled/unprobed provider {:?} must not inject hardcoded models",
                kind
            );
            assert!(!snap.slash_commands.is_empty());
            assert!(!snap.supported_runtime_modes.is_empty());
        }
    }

    #[test]
    fn claude_manifest_contains_current_t3code_models_and_legacy_flags() {
        let models = claude_manifest_models();
        assert!(models.len() >= 14);
        let opus55 = models
            .iter()
            .find(|m| m.slug == "claude-opus-5-5")
            .expect("claude-opus-5-5 in manifest");
        assert!(opus55.is_default);
        assert!(!opus55.is_legacy);
        assert!(opus55.capabilities.supports_fast);
        assert!(opus55.capabilities.supports_fast_mode);
        assert_eq!(opus55.capabilities.context_window, Some(1_000_000));
        assert!(opus55
            .capabilities
            .reasoning_efforts
            .iter()
            .any(|e| e == "ultrathink"));

        let sonnet46 = models
            .iter()
            .find(|m| m.slug == "claude-sonnet-4-6")
            .expect("claude-sonnet-4-6 in manifest");
        assert!(sonnet46.is_legacy);
    }

    #[test]
    fn registry_enable_disable_clears_models_and_notifies_pubsub() {
        let orch = Arc::new(Orchestrator::new_in_memory());
        let exec = Arc::new(Executor::new(Arc::clone(&orch)));
        let reg = ProviderRegistry::new_isolated(exec);
        let sub = reg.subscribe();

        reg.set_enabled("codex", false);
        let snap = reg.get("codex").unwrap();
        assert_eq!(snap.state, ProviderHealthState::Disabled);
        assert!(!snap.enabled);
        assert!(snap.models.is_empty());

        let updates = sub.drain();
        assert_eq!(updates.len(), 1);
        assert!(updates[0]
            .iter()
            .any(|p| p.instance_id == "codex" && p.state == ProviderHealthState::Disabled));

        reg.set_enabled("codex", true);
        let snap = reg.get("codex").unwrap();
        assert!(snap.enabled);
        assert_ne!(snap.state, ProviderHealthState::Disabled);
    }

    #[test]
    fn registry_custom_instance_upsert_and_remove() {
        let orch = Arc::new(Orchestrator::new_in_memory());
        let exec = Arc::new(Executor::new(Arc::clone(&orch)));
        let reg = ProviderRegistry::new_isolated(exec);

        let mut cfg = ProviderInstanceConfig::default_for(ProviderKind::AcpRegistry);
        cfg.instance_id = "custom-acp".to_string();
        cfg.display_name = Some("Custom ACP".to_string());
        cfg.enabled = true;
        cfg.binary_override = Some("nonexistent-acp-bin-xyz".to_string());
        reg.upsert_instance(cfg);

        let snap = reg.refresh_one("custom-acp", ".").unwrap();
        assert_eq!(snap.display_name, "Custom ACP");
        assert!(!snap.installed);
        assert!(snap.models.is_empty());
        assert_eq!(snap.state, ProviderHealthState::Warning);

        assert!(reg.remove_instance("custom-acp"));
        assert!(reg.get("custom-acp").is_none());
    }

    #[test]
    fn cache_roundtrip_and_t3code_bootstrap_strip_email_and_preserve_capabilities() {
        let tmp = TempDir::new().unwrap();
        let t3_dir = tmp.path().join("t3");
        let r4_dir = tmp.path().join("r4");
        fs::create_dir_all(t3_dir.join("caches")).unwrap();
        fs::create_dir_all(t3_dir.join("userdata")).unwrap();

        fs::write(
            t3_dir.join("userdata").join("settings.json"),
            r#"{"providers":{"codex":{"enabled":true},"grok":{"enabled":false}}}"#,
        )
        .unwrap();
        fs::write(
            t3_dir.join("caches").join("codex.json"),
            r#"{
                "instanceId":"codex",
                "displayName":"Codex",
                "enabled":true,
                "installed":true,
                "version":"0.172.0",
                "status":"ready",
                "auth":{"status":"authenticated","type":"chatgpt","label":"ChatGPT Pro 200 Subscription","email":"secret@example.com"},
                "models":[{
                    "slug":"gpt-6-astra",
                    "name":"GPT-6 Astra",
                    "shortName":"6 Astra",
                    "isDefault":true,
                    "isLegacy":false,
                    "capabilities":{
                        "optionDescriptors":[
                            {"id":"reasoningEffort","label":"Reasoning","type":"select","options":[
                                {"value":"low"},{"value":"medium"},{"value":"high","isDefault":true},{"value":"ultra"}
                            ]},
                            {"id":"serviceTier","label":"Speed","type":"select","options":[
                                {"value":"default","isDefault":true},{"value":"priority"}
                            ]}
                        ]
                    }
                }]
            }"#,
        )
        .unwrap();

        let orch = Arc::new(Orchestrator::new_in_memory());
        let exec = Arc::new(Executor::new(Arc::clone(&orch)));
        let reg = ProviderRegistry::with_directories(exec, Some(r4_dir.clone()), Some(t3_dir), false);

        let grok = reg.get("grok").unwrap();
        assert!(!grok.enabled);
        assert_eq!(grok.state, ProviderHealthState::Disabled);
        assert!(grok.models.is_empty());

        let codex = reg.get("codex").unwrap();
        assert!(codex.enabled);
        assert!(codex.installed);
        assert_eq!(codex.version.as_deref(), Some("0.172.0"));
        assert_eq!(codex.auth.email, None, "must never carry email from cache");
        assert_eq!(
            codex.auth.label.as_deref(),
            Some("ChatGPT Pro 200 Subscription")
        );
        assert_eq!(codex.models.len(), 1);
        assert_eq!(codex.models[0].slug, "gpt-6-astra");
        assert_eq!(
            codex.models[0].capabilities.reasoning_efforts,
            vec!["low", "medium", "high", "ultra"]
        );
        assert_eq!(
            codex.models[0].capabilities.default_effort.as_deref(),
            Some("high")
        );
        assert!(codex.models[0].capabilities.supports_fast);

        // Atomic write & read back from r4code cache.
        write_provider_cache(&r4_dir, &codex).unwrap();
        let reloaded = read_r4code_provider_cache(&r4_dir, "codex").unwrap();
        assert_eq!(reloaded.models[0].slug, "gpt-6-astra");
        assert_eq!(reloaded.auth.email, None);
    }

    #[test]
    fn usage_summary_aggregates_provider_turn_tokens_and_cost() {
        let orch = Arc::new(Orchestrator::new_in_memory());
        let exec = Arc::new(Executor::new(Arc::clone(&orch)));
        let reg = ProviderRegistry::new_isolated(exec);

        orch.dispatch(Command {
            command_type: COMMAND_THREAD_CREATE.to_string(),
            command_id: "cmd-create".to_string(),
            thread_id: "thread-usage-1".to_string(),
            payload: CommandPayload::CreateThread(CreateThread {
                project_id: "proj-1".to_string(),
                title: "Usage test".to_string(),
                model_selection: ModelSelection {
                    instance_id: "claude".to_string(),
                    model: "claude-sonnet-5-5".to_string(),
                    ..Default::default()
                },
                ..Default::default()
            }),
        })
        .unwrap();

        orch.dispatch(Command {
            command_type: COMMAND_MESSAGE_DISPATCH.to_string(),
            command_id: "cmd-msg".to_string(),
            thread_id: "thread-usage-1".to_string(),
            payload: CommandPayload::DispatchMessage(DispatchMessage {
                message_id: "msg-1".to_string(),
                text: "hello".to_string(),
                dispatch_mode: DispatchMode {
                    mode_type: DISPATCH_START_IMMEDIATELY.to_string(),
                    ..Default::default()
                },
                ..Default::default()
            }),
        })
        .unwrap();

        let snap = orch.snapshot("thread-usage-1").unwrap();
        let run = snap.projection.runs[0].clone();
        let pt_id = run.provider_thread_id.clone().unwrap();
        let root_id = run.root_node_id.clone().unwrap();

        orch.ingest(IngestInput {
            provider_session_id: "sess-1".to_string(),
            provider_instance_id: "claude".to_string(),
            thread_id: "thread-usage-1".to_string(),
            run_id: Some(run.id.clone()),
            node_id: Some(root_id.clone()),
            event: ProviderEvent {
                event_type: PROVIDER_EVENT_TURN_UPDATED.to_string(),
                driver: "claude".to_string(),
                provider_turn: Some(ProviderTurn {
                    id: "pturn-1".to_string(),
                    provider_thread_id: pt_id,
                    node_id: root_id,
                    run_attempt_id: run.active_attempt_id.clone(),
                    ordinal: 1,
                    status: PROVIDER_TURN_COMPLETED.to_string(),
                    token_usage: Some(TokenUsage {
                        input_tokens: 100_000,
                        output_tokens: 10_000,
                        ..Default::default()
                    }),
                    ..Default::default()
                }),
                ..Default::default()
            },
            ..Default::default()
        })
        .unwrap();

        let summary = reg.usage_summary(&orch);
        assert_eq!(summary.len(), 1);
        assert_eq!(summary[0].instance_id, "claude");
        assert_eq!(summary[0].total_input_tokens, 100_000);
        assert_eq!(summary[0].total_output_tokens, 10_000);
        assert!(summary[0].estimated_cost_usd > 0.4);
        assert_eq!(summary[0].models.len(), 1);
        assert_eq!(summary[0].daily.len(), 1);
    }

    #[test]
    fn local_transcript_scanners_dedupe_claude_codex_and_pi() {
        let tmp = TempDir::new().unwrap();
        let claude_dir = tmp.path().join(".claude").join("projects").join("demo");
        let codex_dir = tmp.path().join(".codex").join("sessions").join("2026");
        let pi_dir = tmp.path().join(".pi").join("agent").join("sessions").join("demo");
        fs::create_dir_all(&claude_dir).unwrap();
        fs::create_dir_all(&codex_dir).unwrap();
        fs::create_dir_all(&pi_dir).unwrap();

        // Two progressive blocks with same message.id + requestId -> dedupe keeping max!
        fs::write(
            claude_dir.join("s1.jsonl"),
            concat!(
                r#"{"type":"assistant","timestamp":"2026-11-27T10:00:00Z","sessionId":"cs1","requestId":"req1","message":{"id":"msg1","model":"claude-opus-5-5","usage":{"input_tokens":1000,"cache_read_input_tokens":500,"output_tokens":50}}}"#,
                "\n",
                r#"{"type":"assistant","timestamp":"2026-11-27T10:00:01Z","sessionId":"cs1","requestId":"req1","message":{"id":"msg1","model":"claude-opus-5-5","usage":{"input_tokens":1000,"cache_read_input_tokens":500,"output_tokens":200}}}"#,
                "\n"
            ),
        )
        .unwrap();

        // Codex session with turn_context + token_usage_record (deduped by response_id).
        fs::write(
            codex_dir.join("c1.jsonl"),
            concat!(
                r#"{"type":"session_meta","timestamp":"2026-11-27T11:00:00Z","payload":{"id":"codex-s1"}}"#,
                "\n",
                r#"{"type":"turn_context","timestamp":"2026-11-27T11:00:01Z","payload":{"model":"gpt-6-astra","turn_id":"t1"}}"#,
                "\n",
                r#"{"type":"token_usage_record","timestamp":"2026-11-27T11:00:05Z","payload":{"response_id":"resp1","usage":{"input_tokens":5000,"cached_input_tokens":2000,"output_tokens":400,"reasoning_output_tokens":100}}}"#,
                "\n",
                r#"{"type":"token_usage_record","timestamp":"2026-11-27T11:00:05Z","payload":{"response_id":"resp1","usage":{"input_tokens":5000,"cached_input_tokens":2000,"output_tokens":400,"reasoning_output_tokens":100}}}"#,
                "\n"
            ),
        )
        .unwrap();

        // Pi session with assistant usage.
        fs::write(
            pi_dir.join("p1.jsonl"),
            concat!(
                r#"{"type":"session","id":"pi-s1"}"#,
                "\n",
                r#"{"type":"message","id":"m1","timestamp":"2026-11-27T12:00:00Z","message":{"role":"assistant","provider":"openai","model":"gpt-6-astra","usage":{"input":3000,"cacheRead":1000,"output":300,"cost":{"total":0.05}}}}"#,
                "\n"
            ),
        )
        .unwrap();

        let records = scan_local_usage_records(None, Some(tmp.path()));
        assert_eq!(records.len(), 3);

        let claude = records.iter().find(|r| r.provider_id == "claude").unwrap();
        assert_eq!(claude.output_tokens, 200);
        assert_eq!(claude.cached_input_tokens, 500);

        let codex = records.iter().find(|r| r.provider_id == "codex").unwrap();
        assert_eq!(codex.uncached_input_tokens, 3000);
        assert_eq!(codex.cached_input_tokens, 2000);
        assert_eq!(codex.output_tokens, 400);

        let pi = records.iter().find(|r| r.provider_id == "pi").unwrap();
        assert_eq!(pi.model, "openai/gpt-6-astra");
        assert_eq!(pi.reported_cost_usd, Some(0.05));
    }

    #[test]
    fn refresh_all_runs_bounded_in_parallel_without_hanging() {
        let orch = Arc::new(Orchestrator::new_in_memory());
        let exec = Arc::new(Executor::new(Arc::clone(&orch)));
        exec.register_defaults();
        let reg = ProviderRegistry::new(exec);
        let start = std::time::Instant::now();
        let list = reg.refresh_all(".");
        let elapsed = start.elapsed();
        assert_eq!(list.len(), 11);
        assert!(
            elapsed < std::time::Duration::from_secs(20),
            "parallel live refresh_all took too long: {:?}",
            elapsed
        );

        eprintln!("=== LIVE PROVIDER PROBE ({:?}) ===", elapsed);
        for snap in &list {
            let sample: Vec<&str> = snap
                .models
                .iter()
                .take(4)
                .map(|m| m.slug.as_str())
                .collect();
            let def = snap
                .models
                .iter()
                .find(|m| m.is_default)
                .map(|m| m.slug.as_str())
                .unwrap_or("-");
            eprintln!(
                "  {:12} enabled={:<5} installed={:<5} state={:?} version={:?} auth={:?}({:?}) models={} default={} limits={} sample={:?}",
                snap.instance_id,
                snap.enabled,
                snap.installed,
                snap.state,
                snap.version,
                snap.auth.status,
                snap.auth.label,
                snap.models.len(),
                def,
                snap.usage_limits.len(),
                sample,
            );
            // Disabled or uninstalled providers must NEVER have models!
            if !snap.enabled || !snap.installed {
                assert!(
                    snap.models.is_empty(),
                    "disabled/uninstalled provider {} leaked {} models",
                    snap.instance_id,
                    snap.models.len()
                );
            }
            // Verify Codex never falls back to stale GPT-5.3 Codex when installed & ready.
            if snap.kind == ProviderKind::Codex
                && snap.enabled
                && snap.installed
                && snap.state == ProviderHealthState::Ready
            {
                assert!(
                    !snap.models.is_empty(),
                    "Codex ready but returned 0 live models"
                );
                assert!(
                    !snap.models.iter().any(|m| m.slug == "gpt-5.3-codex"),
                    "Codex must return live models, not stale hardcoded gpt-5.3-codex"
                );
            }
            // Verify Pi on Windows resolves `pi.cmd` version (never unknown version) when installed.
            if snap.kind == ProviderKind::Pi && snap.enabled && snap.installed {
                assert!(
                    snap.version.is_some(),
                    "Pi is installed ({:?}) but version was None!",
                    snap.binary_path
                );
            }
        }

        let usage = reg.usage_summary(&orch);
        eprintln!("=== LIVE LOCAL USAGE SCAN ({} providers) ===", usage.len());
        for u in &usage {
            eprintln!(
                "  {:12} sessions={} in={} cached={} out={} cost=${:.2} models={} days={} limits={}",
                u.instance_id,
                u.session_count,
                u.total_input_tokens,
                u.cached_input_tokens,
                u.total_output_tokens,
                u.estimated_cost_usd,
                u.models.len(),
                u.daily.len(),
                u.windows.len(),
            );
        }
    }
}
