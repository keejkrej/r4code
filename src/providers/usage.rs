//! Real local provider usage & cost scanner + orchestration turn usage aggregator.
//!
//! Safely scans local read-only transcripts for:
//! - Claude Code (`~/.claude/projects/**/*.jsonl`)
//! - Codex (`~/.codex/sessions/**/*.jsonl`)
//! - Pi (`~/.pi/agent/sessions/**/*.jsonl`)
//! - OpenCode (`~/.local/share/opencode/opencode*.db` via read-only SQLite)
//!
//! Merges deduplicated local usage records with `r4code` orchestration turns and live provider
//! rate limit windows.

use std::collections::{BTreeMap, HashMap, HashSet};
use std::env;
use std::fs::{self, File};
use std::io::{BufRead, BufReader};
use std::path::{Path, PathBuf};

use chrono::{DateTime, Utc};
use rusqlite::{Connection, OpenFlags};
use serde_json::Value;

use crate::orchestration::orchestrator::Orchestrator;
use crate::providers::types::{
    DailyUsageBreakdown, ModelUsageBreakdown, ProviderKind, ProviderUsageSnapshot,
    UsageLimitWindow,
};

const MAX_SCAN_FILES_PER_PROVIDER: usize = 400;
const MAX_SCAN_FILE_BYTES: u64 = 64 * 1024 * 1024;
const MAX_SCAN_DEPTH: usize = 6;
const FORK_COPY_MAX_GAP_MS: i64 = 1_000;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum UsageSpeed {
    #[default]
    Standard,
    Fast,
    Ultrafast,
}

impl UsageSpeed {
    fn multiplier(self) -> f64 {
        match self {
            Self::Standard => 1.0,
            Self::Fast => 2.0,
            Self::Ultrafast => 4.0,
        }
    }
}

#[derive(Debug, Clone)]
pub struct UsageEventRecord {
    pub provider_id: String,
    pub timestamp: DateTime<Utc>,
    pub model: String,
    pub session_id: String,
    pub uncached_input_tokens: u64,
    pub cached_input_tokens: u64,
    pub cache_creation_tokens: u64,
    pub output_tokens: u64,
    pub reasoning_tokens: u64,
    pub reported_cost_usd: Option<f64>,
    pub speed: UsageSpeed,
    pub dedupe_key: Option<String>,
}

pub struct UsageAggregationOptions<'a> {
    pub since: Option<DateTime<Utc>>,
    pub provider_filter: Option<String>,
    pub local_records: &'a [UsageEventRecord],
    pub rate_limits: &'a BTreeMap<String, Vec<UsageLimitWindow>>,
}

/// Approximate per-1M-token USD rates: `(input, output, cache_read, cache_write)`.
fn model_pricing_per_million(model: &str) -> (f64, f64, f64, f64) {
    let lower = model.to_ascii_lowercase();
    if lower.contains("opus") || lower.contains("fable") {
        (15.0, 75.0, 1.50, 18.75)
    } else if lower.contains("sonnet") {
        (3.0, 15.0, 0.30, 3.75)
    } else if lower.contains("haiku") {
        (0.80, 4.0, 0.08, 1.0)
    } else if lower.contains("mini") || lower.contains("nano") || lower.contains("flash") {
        (0.30, 1.20, 0.03, 0.30)
    } else if lower.contains("gpt-6")
        || lower.contains("gpt-5")
        || lower.contains("codex")
        || lower.contains("astra")
        || lower.contains("sol")
    {
        (2.50, 10.0, 0.25, 2.50)
    } else if lower.contains("gemini") {
        (1.25, 10.0, 0.125, 1.25)
    } else if lower.contains("grok") {
        (2.0, 8.0, 0.20, 2.0)
    } else {
        (2.0, 8.0, 0.20, 2.0)
    }
}

fn estimate_record_cost_usd(rec: &UsageEventRecord) -> f64 {
    if let Some(cost) = rec.reported_cost_usd {
        if cost.is_finite() && cost > 0.0 {
            return cost;
        }
    }
    let (in_rate, out_rate, cache_read_rate, cache_write_rate) =
        model_pricing_per_million(&rec.model);
    let base = (rec.uncached_input_tokens as f64 / 1_000_000.0) * in_rate
        + (rec.cached_input_tokens as f64 / 1_000_000.0) * cache_read_rate
        + (rec.cache_creation_tokens as f64 / 1_000_000.0) * cache_write_rate
        + (rec.output_tokens as f64 / 1_000_000.0) * out_rate;
    base * rec.speed.multiplier()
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

fn parse_rfc3339_or_millis(val: &Value) -> Option<DateTime<Utc>> {
    match val {
        Value::String(s) => DateTime::parse_from_rfc3339(s)
            .ok()
            .map(|dt| dt.with_timezone(&Utc)),
        Value::Number(n) => {
            let ms = n.as_i64()?;
            if ms > 10_000_000_000 {
                DateTime::<Utc>::from_timestamp_millis(ms)
            } else {
                DateTime::<Utc>::from_timestamp(ms, 0)
            }
        }
        _ => None,
    }
}

fn json_u64(val: Option<&Value>) -> u64 {
    val.and_then(|v| {
        v.as_u64()
            .or_else(|| v.as_i64().filter(|&n| n > 0).map(|n| n as u64))
            .or_else(|| {
                v.as_f64()
                    .filter(|f| f.is_finite() && *f > 0.0)
                    .map(|f| f.trunc() as u64)
            })
    })
    .unwrap_or(0)
}

fn collect_jsonl_files(root: &Path, since: Option<DateTime<Utc>>) -> Vec<PathBuf> {
    if !root.is_dir() {
        return Vec::new();
    }
    let mut found: Vec<(std::time::SystemTime, PathBuf)> = Vec::new();
    let mut stack: Vec<(PathBuf, usize)> = vec![(root.to_path_buf(), 0)];
    let since_sys = since.map(|dt| {
        // 36h slack handles files modified slightly across local midnight.
        let slack = dt - chrono::Duration::hours(36);
        std::time::UNIX_EPOCH + std::time::Duration::from_secs(slack.timestamp().max(0) as u64)
    });

    while let Some((dir, depth)) = stack.pop() {
        if depth > MAX_SCAN_DEPTH {
            continue;
        }
        let Ok(entries) = fs::read_dir(&dir) else {
            continue;
        };
        for entry in entries.flatten() {
            let path = entry.path();
            let Ok(ft) = entry.file_type() else {
                continue;
            };
            if ft.is_symlink() {
                continue;
            }
            if ft.is_dir() {
                stack.push((path, depth + 1));
            } else if ft.is_file()
                && path
                    .extension()
                    .and_then(|e| e.to_str())
                    .is_some_and(|ext| ext.eq_ignore_ascii_case("jsonl"))
            {
                let Ok(meta) = entry.metadata() else {
                    continue;
                };
                if meta.len() == 0 || meta.len() > MAX_SCAN_FILE_BYTES {
                    continue;
                }
                let mtime = meta.modified().unwrap_or(std::time::UNIX_EPOCH);
                if let Some(cutoff) = since_sys {
                    if mtime < cutoff {
                        continue;
                    }
                }
                found.push((mtime, path));
            }
        }
    }

    // Prioritize most recently modified transcripts when bounded.
    found.sort_by(|a, b| b.0.cmp(&a.0));
    found.truncate(MAX_SCAN_FILES_PER_PROVIDER);
    found.into_iter().map(|(_, p)| p).collect()
}

/// Scans Claude Code transcripts (`<home>/.claude/projects/**/*.jsonl`), deduplicating
/// repeated content-block entries by `message.id:requestId` taking channel maxima.
pub fn scan_claude_transcripts(root: &Path, since: Option<DateTime<Utc>>) -> Vec<UsageEventRecord> {
    let files = collect_jsonl_files(root, since);
    let mut deduped: HashMap<String, UsageEventRecord> = HashMap::new();
    let mut unkeyed: Vec<UsageEventRecord> = Vec::new();

    for path in files {
        let Ok(file) = File::open(&path) else {
            continue;
        };
        let reader = BufReader::new(file);
        for line in reader.lines().map_while(Result::ok) {
            if !line.contains("\"usage\"") || !line.contains("\"assistant\"") {
                continue;
            }
            let Ok(val) = serde_json::from_str::<Value>(&line) else {
                continue;
            };
            if val.get("type").and_then(Value::as_str) != Some("assistant") {
                continue;
            }
            let Some(msg) = val.get("message").and_then(Value::as_object) else {
                continue;
            };
            let Some(usage) = msg.get("usage").and_then(Value::as_object) else {
                continue;
            };
            let Some(ts) = val.get("timestamp").and_then(parse_rfc3339_or_millis) else {
                continue;
            };
            if let Some(cutoff) = since {
                if ts < cutoff {
                    continue;
                }
            }
            let model = msg
                .get("model")
                .and_then(Value::as_str)
                .unwrap_or_default();
            if model.is_empty() || model == "<synthetic>" {
                continue;
            }
            let msg_id = msg.get("id").and_then(Value::as_str);
            let req_id = val.get("requestId").and_then(Value::as_str);
            let dedupe_key = if msg_id.is_some() || req_id.is_some() {
                Some(format!(
                    "claude:{}:{}",
                    msg_id.unwrap_or(""),
                    req_id.unwrap_or("")
                ))
            } else {
                None
            };
            let session_id = val
                .get("sessionId")
                .and_then(Value::as_str)
                .unwrap_or_default()
                .to_string();
            let reported_cost = val
                .get("costUSD")
                .and_then(Value::as_f64)
                .filter(|c| c.is_finite() && *c > 0.0);
            let speed = if usage.get("speed").and_then(Value::as_str) == Some("fast") {
                UsageSpeed::Fast
            } else {
                UsageSpeed::Standard
            };

            let rec = UsageEventRecord {
                provider_id: "claude".to_string(),
                timestamp: ts,
                model: model.to_string(),
                session_id: session_id.clone(),
                uncached_input_tokens: json_u64(usage.get("input_tokens")),
                cached_input_tokens: json_u64(usage.get("cache_read_input_tokens")),
                cache_creation_tokens: json_u64(usage.get("cache_creation_input_tokens")),
                output_tokens: json_u64(usage.get("output_tokens")),
                reasoning_tokens: 0,
                reported_cost_usd: reported_cost,
                speed,
                dedupe_key: dedupe_key.clone(),
            };
            insert_max_deduped(&mut deduped, &mut unkeyed, rec);

            // Advisor iterations inside usage.iterations[]
            if let Some(iters) = usage.get("iterations").and_then(Value::as_array) {
                for (idx, iter_val) in iters.iter().enumerate() {
                    let Some(adv) = iter_val.as_object() else {
                        continue;
                    };
                    if adv.get("type").and_then(Value::as_str) != Some("advisor_message") {
                        continue;
                    }
                    let adv_model = adv
                        .get("model")
                        .and_then(Value::as_str)
                        .unwrap_or_default();
                    if adv_model.is_empty() || adv_model == "<synthetic>" {
                        continue;
                    }
                    let adv_rec = UsageEventRecord {
                        provider_id: "claude".to_string(),
                        timestamp: ts,
                        model: adv_model.to_string(),
                        session_id: session_id.clone(),
                        uncached_input_tokens: json_u64(adv.get("input_tokens")),
                        cached_input_tokens: json_u64(adv.get("cache_read_input_tokens")),
                        cache_creation_tokens: json_u64(adv.get("cache_creation_input_tokens")),
                        output_tokens: json_u64(adv.get("output_tokens")),
                        reasoning_tokens: 0,
                        reported_cost_usd: None,
                        speed,
                        dedupe_key: dedupe_key
                            .as_ref()
                            .map(|k| format!("{k}:advisor:{idx}")),
                    };
                    insert_max_deduped(&mut deduped, &mut unkeyed, adv_rec);
                }
            }
        }
    }

    let mut out: Vec<UsageEventRecord> = deduped.into_values().collect();
    out.extend(unkeyed);
    out
}

fn insert_max_deduped(
    map: &mut HashMap<String, UsageEventRecord>,
    unkeyed: &mut Vec<UsageEventRecord>,
    rec: UsageEventRecord,
) {
    let total = rec.uncached_input_tokens
        + rec.cached_input_tokens
        + rec.cache_creation_tokens
        + rec.output_tokens;
    if total == 0 && rec.reported_cost_usd.is_none() {
        return;
    }
    if let Some(ref key) = rec.dedupe_key {
        map.entry(key.clone())
            .and_modify(|existing| {
                existing.uncached_input_tokens =
                    existing.uncached_input_tokens.max(rec.uncached_input_tokens);
                existing.cached_input_tokens =
                    existing.cached_input_tokens.max(rec.cached_input_tokens);
                existing.cache_creation_tokens =
                    existing.cache_creation_tokens.max(rec.cache_creation_tokens);
                existing.output_tokens = existing.output_tokens.max(rec.output_tokens);
                existing.reasoning_tokens = existing.reasoning_tokens.max(rec.reasoning_tokens);
                if let Some(c) = rec.reported_cost_usd {
                    existing.reported_cost_usd =
                        Some(existing.reported_cost_usd.unwrap_or(0.0).max(c));
                }
            })
            .or_insert(rec);
    } else {
        unkeyed.push(rec);
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
struct CodexUsageTuple {
    input: u64,
    cached: u64,
    cache_write: u64,
    output: u64,
    reasoning: u64,
}

impl CodexUsageTuple {
    fn from_value(v: &Value) -> Option<Self> {
        let obj = v.as_object()?;
        let input = obj.get("input_tokens")?.as_u64()?;
        let output = obj.get("output_tokens")?.as_u64()?;
        let cached = json_u64(obj.get("cached_input_tokens"));
        let cache_write = json_u64(obj.get("cache_write_input_tokens"));
        let reasoning = json_u64(obj.get("reasoning_output_tokens"));
        if cached.saturating_add(cache_write) > input || reasoning > output {
            return None;
        }
        Some(Self {
            input,
            cached,
            cache_write,
            output,
            reasoning,
        })
    }
}

/// Scans Codex transcripts (`<home>/.codex/sessions/**/*.jsonl`).
pub fn scan_codex_transcripts(root: &Path, since: Option<DateTime<Utc>>) -> Vec<UsageEventRecord> {
    let files = collect_jsonl_files(root, since);
    let mut records = Vec::new();
    let mut seen_keys = HashSet::new();

    for path in files {
        let Ok(file) = File::open(&path) else {
            continue;
        };
        let reader = BufReader::new(file);
        let mut session_id = String::new();
        let mut model = String::new();
        let mut speed = UsageSpeed::Standard;
        let mut saw_meta = false;
        let mut request_ledger_active = false;
        let mut suppressing_fork_copies = false;
        let mut fork_anchor_ms = 0i64;
        let mut last_cumulative: Option<CodexUsageTuple> = None;
        let mut last_sig: Option<CodexUsageTuple> = None;

        for line in reader.lines().map_while(Result::ok) {
            if !line.contains("token_count")
                && !line.contains("token_usage_record")
                && !line.contains("turn_context")
                && !line.contains("session_meta")
                && !line.contains("thread_settings_applied")
            {
                continue;
            }
            let Ok(val) = serde_json::from_str::<Value>(&line) else {
                continue;
            };
            let rec_type = val.get("type").and_then(Value::as_str).unwrap_or_default();
            let Some(payload) = val.get("payload").and_then(Value::as_object) else {
                continue;
            };
            let payload_type = payload
                .get("type")
                .and_then(Value::as_str)
                .unwrap_or_default();

            if rec_type == "session_meta" {
                if saw_meta {
                    continue;
                }
                saw_meta = true;
                if let Some(id) = payload
                    .get("id")
                    .or_else(|| payload.get("session_id"))
                    .and_then(Value::as_str)
                {
                    session_id = id.to_string();
                }
                let is_forked = payload.get("forked_from_id").and_then(Value::as_str).is_some()
                    || payload
                        .get("source")
                        .and_then(|s| s.pointer("/subagent/thread_spawn/parent_thread_id"))
                        .and_then(Value::as_str)
                        .is_some();
                if is_forked {
                    if let Some(ts) = val.get("timestamp").and_then(parse_rfc3339_or_millis) {
                        suppressing_fork_copies = true;
                        fork_anchor_ms = ts.timestamp_millis();
                    }
                }
                continue;
            }

            if rec_type == "turn_context" {
                request_ledger_active = false;
                if let Some(m) = payload.get("model").and_then(Value::as_str) {
                    if !m.is_empty() {
                        model = m.to_string();
                    }
                }
                continue;
            }

            if payload_type == "thread_settings_applied" {
                if let Some(tier) = payload
                    .get("thread_settings")
                    .and_then(|s| s.get("service_tier"))
                    .and_then(Value::as_str)
                {
                    speed = match tier {
                        "fast" | "priority" => UsageSpeed::Fast,
                        "ultrafast" => UsageSpeed::Ultrafast,
                        _ => UsageSpeed::Standard,
                    };
                }
                continue;
            }

            if rec_type == "token_usage_record" {
                let Some(ts) = val.get("timestamp").and_then(parse_rfc3339_or_millis) else {
                    continue;
                };
                let Some(usage) = payload.get("usage").and_then(CodexUsageTuple::from_value) else {
                    continue;
                };
                if model.is_empty() || (usage.input == 0 && usage.output == 0) {
                    continue;
                }
                let ts_ms = ts.timestamp_millis();
                if suppressing_fork_copies {
                    if ts_ms - fork_anchor_ms < FORK_COPY_MAX_GAP_MS {
                        fork_anchor_ms = ts_ms;
                        continue;
                    }
                    suppressing_fork_copies = false;
                    last_sig = None;
                }
                if let Some(resp_id) = payload
                    .get("response_id")
                    .and_then(Value::as_str)
                    .filter(|s| !s.is_empty())
                {
                    request_ledger_active = true;
                    let key = format!("codex:{session_id}:{resp_id}");
                    if !seen_keys.insert(key.clone()) {
                        continue;
                    }
                    if since.is_none_or(|cutoff| ts >= cutoff) {
                        records.push(UsageEventRecord {
                            provider_id: "codex".to_string(),
                            timestamp: ts,
                            model: model.clone(),
                            session_id: session_id.clone(),
                            uncached_input_tokens: usage
                                .input
                                .saturating_sub(usage.cached.saturating_add(usage.cache_write)),
                            cached_input_tokens: usage.cached,
                            cache_creation_tokens: usage.cache_write,
                            output_tokens: usage.output,
                            reasoning_tokens: usage.reasoning,
                            reported_cost_usd: None,
                            speed,
                            dedupe_key: Some(key),
                        });
                    }
                }
                continue;
            }

            if payload_type == "token_count" {
                let Some(info) = payload.get("info").and_then(Value::as_object) else {
                    continue;
                };
                let Some(ts) = val.get("timestamp").and_then(parse_rfc3339_or_millis) else {
                    continue;
                };
                if model.is_empty() {
                    continue;
                }
                let last = info
                    .get("last_token_usage")
                    .and_then(CodexUsageTuple::from_value);
                let cumulative = info
                    .get("total_token_usage")
                    .and_then(CodexUsageTuple::from_value);

                let ts_ms = ts.timestamp_millis();
                if suppressing_fork_copies {
                    if ts_ms - fork_anchor_ms < FORK_COPY_MAX_GAP_MS {
                        fork_anchor_ms = ts_ms;
                        if cumulative.is_some() {
                            last_cumulative = cumulative;
                        }
                        last_sig = last;
                        continue;
                    }
                    suppressing_fork_copies = false;
                    last_sig = None;
                }
                if request_ledger_active {
                    if cumulative.is_some() {
                        last_cumulative = cumulative;
                    }
                    continue;
                }
                let Some(usage) = last else {
                    continue;
                };
                if usage.input == 0 && usage.output == 0 {
                    last_sig = None;
                    continue;
                }
                if let (Some(cum), Some(prev)) = (cumulative, last_cumulative) {
                    if cum == prev {
                        continue;
                    }
                } else if cumulative.is_none() && last_sig == Some(usage) {
                    continue;
                }
                if cumulative.is_some() {
                    last_cumulative = cumulative;
                }
                last_sig = Some(usage);

                if since.is_none_or(|cutoff| ts >= cutoff) {
                    records.push(UsageEventRecord {
                        provider_id: "codex".to_string(),
                        timestamp: ts,
                        model: model.clone(),
                        session_id: session_id.clone(),
                        uncached_input_tokens: usage
                            .input
                            .saturating_sub(usage.cached.saturating_add(usage.cache_write)),
                        cached_input_tokens: usage.cached,
                        cache_creation_tokens: usage.cache_write,
                        output_tokens: usage.output,
                        reasoning_tokens: usage.reasoning,
                        reported_cost_usd: None,
                        speed,
                        dedupe_key: None,
                    });
                }
            }
        }
    }

    records
}

/// Scans Pi transcripts (`<home>/.pi/agent/sessions/**/*.jsonl`).
pub fn scan_pi_transcripts(root: &Path, since: Option<DateTime<Utc>>) -> Vec<UsageEventRecord> {
    let files = collect_jsonl_files(root, since);
    let mut records = Vec::new();
    let mut seen_keys = HashSet::new();

    for path in files {
        let Ok(file) = File::open(&path) else {
            continue;
        };
        let reader = BufReader::new(file);
        let mut session_id = String::new();

        for line in reader.lines().map_while(Result::ok) {
            if !line.contains("\"usage\"") && !line.contains("\"session\"") {
                continue;
            }
            let Ok(val) = serde_json::from_str::<Value>(&line) else {
                continue;
            };
            let entry_type = val.get("type").and_then(Value::as_str).unwrap_or_default();
            if entry_type == "session" {
                if let Some(id) = val.get("id").and_then(Value::as_str) {
                    session_id = id.to_string();
                }
                continue;
            }
            if !matches!(
                entry_type,
                "message" | "usage" | "compaction" | "branch_summary"
            ) {
                continue;
            }
            let Some(ts) = val.get("timestamp").and_then(parse_rfc3339_or_millis) else {
                continue;
            };
            if let Some(cutoff) = since {
                if ts < cutoff {
                    continue;
                }
            }
            let entry_id = val.get("id").and_then(Value::as_str).unwrap_or_default();
            let source = if entry_type == "message" {
                let Some(m) = val.get("message") else {
                    continue;
                };
                let role = m.get("role").and_then(Value::as_str).unwrap_or_default();
                if role != "assistant" && role != "toolResult" {
                    continue;
                }
                m
            } else {
                &val
            };
            let Some(usage) = source.get("usage").and_then(Value::as_object) else {
                continue;
            };

            let provider_name = source
                .get("provider")
                .and_then(Value::as_str)
                .unwrap_or_default();
            let raw_model = source
                .get("responseModel")
                .or_else(|| source.get("model"))
                .and_then(Value::as_str)
                .unwrap_or_default();
            let model = if !provider_name.is_empty() && !raw_model.is_empty() {
                format!("{provider_name}/{raw_model}")
            } else if !raw_model.is_empty() {
                raw_model.to_string()
            } else {
                "Tools/summaries".to_string()
            };

            let uncached_input = json_u64(usage.get("input"));
            let cached_input = json_u64(usage.get("cacheRead"));
            let cache_write = json_u64(usage.get("cacheWrite"));
            let output = json_u64(usage.get("output"));
            let reasoning = json_u64(usage.get("reasoning")).min(output);
            let cost = usage
                .get("cost")
                .and_then(|c| c.get("total"))
                .and_then(Value::as_f64)
                .filter(|c| c.is_finite() && *c > 0.0);

            if uncached_input + cached_input + cache_write + output == 0 && cost.is_none() {
                continue;
            }
            let dedupe_key = format!("pi:{entry_id}:{}:{model}", ts.timestamp_millis());
            if !seen_keys.insert(dedupe_key.clone()) {
                continue;
            }
            records.push(UsageEventRecord {
                provider_id: "pi".to_string(),
                timestamp: ts,
                model,
                session_id: session_id.clone(),
                uncached_input_tokens: uncached_input,
                cached_input_tokens: cached_input,
                cache_creation_tokens: cache_write,
                output_tokens: output,
                reasoning_tokens: reasoning,
                reported_cost_usd: cost,
                speed: UsageSpeed::Standard,
                dedupe_key: Some(dedupe_key),
            });
        }
    }

    records
}

/// Scans OpenCode SQLite database(s) (`<home>/.local/share/opencode/opencode*.db`) read-only
/// with a short `busy_timeout = 100` so a live OpenCode session is never blocked.
pub fn scan_opencode_databases(root: &Path, since: Option<DateTime<Utc>>) -> Vec<UsageEventRecord> {
    if !root.is_dir() {
        return Vec::new();
    }
    let Ok(entries) = fs::read_dir(root) else {
        return Vec::new();
    };
    let mut dbs: Vec<PathBuf> = entries
        .flatten()
        .map(|e| e.path())
        .filter(|p| {
            p.is_file()
                && p.file_name()
                    .and_then(|n| n.to_str())
                    .is_some_and(|n| n.starts_with("opencode") && n.ends_with(".db"))
        })
        .collect();
    dbs.sort();

    let mut records = Vec::new();
    let mut seen_keys = HashSet::new();
    let since_ms = since.map(|dt| dt.timestamp_millis());

    for db_path in dbs {
        let Ok(conn) = Connection::open_with_flags(
            &db_path,
            OpenFlags::SQLITE_OPEN_READ_ONLY | OpenFlags::SQLITE_OPEN_NO_MUTEX,
        ) else {
            continue;
        };
        let _ = conn.execute_batch("PRAGMA busy_timeout = 100;");

        for table in ["session_message", "message"] {
            let exists: bool = conn
                .query_row(
                    "SELECT 1 FROM sqlite_master WHERE type = 'table' AND name = ?1",
                    [table],
                    |_| Ok(true),
                )
                .unwrap_or(false);
            if !exists {
                continue;
            }
            let query = if let Some(cutoff) = since_ms {
                format!(
                    "SELECT id, session_id, time_created, data FROM {table} WHERE time_created >= {cutoff} LIMIT 50000"
                )
            } else {
                format!("SELECT id, session_id, time_created, data FROM {table} LIMIT 50000")
            };
            let Ok(mut stmt) = conn.prepare(&query) else {
                continue;
            };
            let Ok(rows) = stmt.query_map([], |row| {
                Ok((
                    row.get::<_, Option<String>>(0)?,
                    row.get::<_, Option<String>>(1)?,
                    row.get::<_, Option<i64>>(2)?,
                    row.get::<_, Option<String>>(3)?,
                ))
            }) else {
                continue;
            };
            for row in rows.flatten() {
                let (row_id, row_sess, row_created, Some(data_str)) = row else {
                    continue;
                };
                if !data_str.contains("\"tokens\"") {
                    continue;
                }
                let Ok(val) = serde_json::from_str::<Value>(&data_str) else {
                    continue;
                };
                if let Some(role) = val.get("role").and_then(Value::as_str) {
                    if role != "assistant" {
                        continue;
                    }
                }
                let Some(tokens) = val.get("tokens").and_then(Value::as_object) else {
                    continue;
                };
                let model = val
                    .pointer("/model/id")
                    .or_else(|| val.pointer("/model/modelID"))
                    .or_else(|| val.get("modelID"))
                    .and_then(Value::as_str)
                    .unwrap_or_default();
                if model.is_empty() {
                    continue;
                }
                let ts = val
                    .pointer("/time/created")
                    .and_then(parse_rfc3339_or_millis)
                    .or_else(|| {
                        row_created.and_then(|ms| {
                            if ms > 10_000_000_000 {
                                DateTime::<Utc>::from_timestamp_millis(ms)
                            } else {
                                DateTime::<Utc>::from_timestamp(ms, 0)
                            }
                        })
                    });
                let Some(ts) = ts else {
                    continue;
                };
                if let Some(cutoff) = since {
                    if ts < cutoff {
                        continue;
                    }
                }
                let cache = tokens.get("cache").and_then(Value::as_object);
                let uncached_input = json_u64(tokens.get("input"));
                let cached_input = cache.map(|c| json_u64(c.get("read"))).unwrap_or(0);
                let cache_write = cache.map(|c| json_u64(c.get("write"))).unwrap_or(0);
                let reasoning = json_u64(tokens.get("reasoning"));
                let output = json_u64(tokens.get("output")).saturating_add(reasoning);
                if uncached_input + cached_input + cache_write + output == 0 {
                    continue;
                }
                let id = row_id
                    .or_else(|| val.get("id").and_then(Value::as_str).map(str::to_string))
                    .unwrap_or_default();
                let dedupe_key = if id.is_empty() {
                    None
                } else {
                    let k = format!("opencode:{id}");
                    if !seen_keys.insert(k.clone()) {
                        continue;
                    }
                    Some(k)
                };
                let session_id = row_sess
                    .or_else(|| {
                        val.get("sessionID")
                            .and_then(Value::as_str)
                            .map(str::to_string)
                    })
                    .unwrap_or_default();
                let reported_cost = val
                    .get("cost")
                    .and_then(Value::as_f64)
                    .filter(|c| c.is_finite() && *c > 0.0);

                records.push(UsageEventRecord {
                    provider_id: "opencode".to_string(),
                    timestamp: ts,
                    model: model.to_string(),
                    session_id,
                    uncached_input_tokens: uncached_input,
                    cached_input_tokens: cached_input,
                    cache_creation_tokens: cache_write,
                    output_tokens: output,
                    reasoning_tokens: reasoning,
                    reported_cost_usd: reported_cost,
                    speed: UsageSpeed::Standard,
                    dedupe_key,
                });
            }
        }
    }

    records
}

/// Scans all supported local provider session directories under `home_override` (or the current
/// user's home directory) safely in read-only mode.
pub fn scan_local_usage_records(
    since: Option<DateTime<Utc>>,
    home_override: Option<&Path>,
) -> Vec<UsageEventRecord> {
    let home_owned;
    let home = match home_override {
        Some(p) => p,
        None => {
            home_owned = home_dir();
            let Some(ref h) = home_owned else {
                return Vec::new();
            };
            h.as_path()
        }
    };

    let claude_root = env::var_os("CLAUDE_CONFIG_DIR")
        .filter(|_| home_override.is_none())
        .map(PathBuf::from)
        .unwrap_or_else(|| home.join(".claude"))
        .join("projects");
    let codex_root = env::var_os("CODEX_HOME")
        .filter(|_| home_override.is_none())
        .map(PathBuf::from)
        .unwrap_or_else(|| home.join(".codex"))
        .join("sessions");
    let pi_root = env::var_os("PI_CODING_AGENT_SESSION_DIR")
        .filter(|_| home_override.is_none())
        .map(PathBuf::from)
        .unwrap_or_else(|| home.join(".pi").join("agent").join("sessions"));
    let opencode_root = home.join(".local").join("share").join("opencode");

    let mut all = Vec::new();
    std::thread::scope(|s| {
        let h_claude = s.spawn(|| scan_claude_transcripts(&claude_root, since));
        let h_codex = s.spawn(|| scan_codex_transcripts(&codex_root, since));
        let h_pi = s.spawn(|| scan_pi_transcripts(&pi_root, since));
        let h_opencode = s.spawn(|| scan_opencode_databases(&opencode_root, since));

        if let Ok(r) = h_claude.join() {
            all.extend(r);
        }
        if let Ok(r) = h_codex.join() {
            all.extend(r);
        }
        if let Ok(r) = h_pi.join() {
            all.extend(r);
        }
        if let Ok(r) = h_opencode.join() {
            all.extend(r);
        }
    });
    all
}

fn collect_orchestrator_usage_records(
    orchestrator: &Orchestrator,
    since: Option<DateTime<Utc>>,
) -> Vec<UsageEventRecord> {
    let Ok(snapshots) = orchestrator.list() else {
        return Vec::new();
    };
    let mut records = Vec::new();
    for snap in snapshots {
        let proj = &snap.projection;
        let run_by_attempt: BTreeMap<&str, (&str, &str)> = proj
            .runs
            .iter()
            .filter_map(|r| {
                r.active_attempt_id.as_deref().map(|aid| {
                    (
                        aid,
                        (
                            r.provider_instance_id.as_str(),
                            r.model_selection.model.as_str(),
                        ),
                    )
                })
            })
            .collect();

        for turn in &proj.provider_turns {
            let Some(ref usage) = turn.token_usage else {
                continue;
            };
            let ts = turn
                .completed_at
                .or(turn.started_at)
                .unwrap_or(proj.updated_at);
            if let Some(cutoff) = since {
                if ts < cutoff {
                    continue;
                }
            }
            let (instance_id, model) = turn
                .run_attempt_id
                .as_deref()
                .and_then(|aid| run_by_attempt.get(aid).copied())
                .unwrap_or((
                    proj.thread.provider_instance_id.as_str(),
                    proj.thread.model_selection.model.as_str(),
                ));
            let canonical_provider = ProviderKind::from_instance_id(instance_id)
                .map(|k| k.as_instance_id().to_string())
                .unwrap_or_else(|| {
                    if instance_id.is_empty() {
                        "unknown".to_string()
                    } else {
                        instance_id.to_string()
                    }
                });
            let total_in = usage.input_tokens.max(0) as u64;
            let cached = (usage.cached_input_tokens.max(0) as u64).min(total_in);
            let uncached = total_in.saturating_sub(cached);
            let output = usage.output_tokens.max(0) as u64;
            let reasoning = (usage.reasoning_output_tokens.max(0) as u64).min(output);
            if uncached + cached + output == 0 {
                continue;
            }
            records.push(UsageEventRecord {
                provider_id: canonical_provider,
                timestamp: ts,
                model: if model.is_empty() {
                    "unknown".to_string()
                } else {
                    model.to_string()
                },
                session_id: proj.thread.id.clone(),
                uncached_input_tokens: uncached,
                cached_input_tokens: cached,
                cache_creation_tokens: 0,
                output_tokens: output,
                reasoning_tokens: reasoning,
                reported_cost_usd: None,
                speed: UsageSpeed::Standard,
                dedupe_key: Some(format!("orch:{}", turn.id)),
            });
        }
    }
    records
}

/// Aggregates usage from orchestration turns only (without scanning host directories).
pub fn aggregate_orchestrator_usage_only(orchestrator: &Orchestrator) -> Vec<ProviderUsageSnapshot> {
    let empty_limits = BTreeMap::new();
    aggregate_usage_with_options(
        orchestrator,
        &UsageAggregationOptions {
            since: None,
            provider_filter: None,
            local_records: &[],
            rate_limits: &empty_limits,
        },
    )
}

/// Aggregates usage across orchestration turns AND local provider session transcripts.
pub fn aggregate_usage(orchestrator: &Orchestrator) -> Vec<ProviderUsageSnapshot> {
    let local = scan_local_usage_records(None, None);
    let empty_limits = BTreeMap::new();
    aggregate_usage_with_options(
        orchestrator,
        &UsageAggregationOptions {
            since: None,
            provider_filter: None,
            local_records: &local,
            rate_limits: &empty_limits,
        },
    )
}

/// Aggregates `orchestrator` turns + `opts.local_records` + `opts.rate_limits`, honoring optional
/// time window (`since`) and provider filter.
pub fn aggregate_usage_with_options(
    orchestrator: &Orchestrator,
    opts: &UsageAggregationOptions<'_>,
) -> Vec<ProviderUsageSnapshot> {
    #[derive(Default)]
    struct ModelAcc {
        input: u64,
        cached: u64,
        cache_write: u64,
        output: u64,
        reasoning: u64,
        cost: f64,
        sessions: HashSet<String>,
    }

    #[derive(Default)]
    struct DayAcc {
        input: u64,
        cached: u64,
        cache_write: u64,
        output: u64,
        cost: f64,
        sessions: HashSet<String>,
    }

    #[derive(Default)]
    struct ProviderAcc {
        input: u64,
        cached: u64,
        cache_write: u64,
        output: u64,
        reasoning: u64,
        cost: f64,
        sessions: HashSet<String>,
        models: BTreeMap<String, ModelAcc>,
        daily: BTreeMap<String, DayAcc>,
    }

    let filter_canon = opts.provider_filter.as_deref().map(|f| {
        ProviderKind::from_instance_id(f)
            .map(|k| k.as_instance_id().to_string())
            .unwrap_or_else(|| f.to_string())
    });

    let orch_records = collect_orchestrator_usage_records(orchestrator, opts.since);
    let mut by_provider: BTreeMap<String, ProviderAcc> = BTreeMap::new();

    for rec in orch_records.iter().chain(opts.local_records.iter()) {
        if let Some(cutoff) = opts.since {
            if rec.timestamp < cutoff {
                continue;
            }
        }
        let prov_id = ProviderKind::from_instance_id(&rec.provider_id)
            .map(|k| k.as_instance_id().to_string())
            .unwrap_or_else(|| rec.provider_id.clone());
        if let Some(ref wanted) = filter_canon {
            if &prov_id != wanted {
                continue;
            }
        }

        let total_input = rec
            .uncached_input_tokens
            .saturating_add(rec.cached_input_tokens)
            .saturating_add(rec.cache_creation_tokens);
        let cost = estimate_record_cost_usd(rec);

        let p_acc = by_provider.entry(prov_id).or_default();
        p_acc.input = p_acc.input.saturating_add(total_input);
        p_acc.cached = p_acc.cached.saturating_add(rec.cached_input_tokens);
        p_acc.cache_write = p_acc.cache_write.saturating_add(rec.cache_creation_tokens);
        p_acc.output = p_acc.output.saturating_add(rec.output_tokens);
        p_acc.reasoning = p_acc.reasoning.saturating_add(rec.reasoning_tokens);
        p_acc.cost += cost;
        if !rec.session_id.is_empty() {
            p_acc.sessions.insert(rec.session_id.clone());
        }

        let m_acc = p_acc.models.entry(rec.model.clone()).or_default();
        m_acc.input = m_acc.input.saturating_add(total_input);
        m_acc.cached = m_acc.cached.saturating_add(rec.cached_input_tokens);
        m_acc.cache_write = m_acc.cache_write.saturating_add(rec.cache_creation_tokens);
        m_acc.output = m_acc.output.saturating_add(rec.output_tokens);
        m_acc.reasoning = m_acc.reasoning.saturating_add(rec.reasoning_tokens);
        m_acc.cost += cost;
        if !rec.session_id.is_empty() {
            m_acc.sessions.insert(rec.session_id.clone());
        }

        let day_key = rec.timestamp.format("%Y-%m-%d").to_string();
        let d_acc = p_acc.daily.entry(day_key).or_default();
        d_acc.input = d_acc.input.saturating_add(total_input);
        d_acc.cached = d_acc.cached.saturating_add(rec.cached_input_tokens);
        d_acc.cache_write = d_acc.cache_write.saturating_add(rec.cache_creation_tokens);
        d_acc.output = d_acc.output.saturating_add(rec.output_tokens);
        d_acc.cost += cost;
        if !rec.session_id.is_empty() {
            d_acc.sessions.insert(rec.session_id.clone());
        }
    }

    // Ensure providers with live rate limits appear even if no token rows matched the filter.
    for (prov_id, windows) in opts.rate_limits {
        if windows.is_empty() {
            continue;
        }
        let canon = ProviderKind::from_instance_id(prov_id)
            .map(|k| k.as_instance_id().to_string())
            .unwrap_or_else(|| prov_id.clone());
        if let Some(ref wanted) = filter_canon {
            if &canon != wanted {
                continue;
            }
        }
        by_provider.entry(canon).or_default();
    }

    let now = Utc::now();
    by_provider
        .into_iter()
        .map(|(instance_id, acc)| {
            let kind = ProviderKind::from_instance_id(&instance_id)
                .unwrap_or(ProviderKind::AcpRegistry);
            let windows = opts
                .rate_limits
                .get(&instance_id)
                .cloned()
                .unwrap_or_default();
            let mut models: Vec<ModelUsageBreakdown> = acc
                .models
                .into_iter()
                .map(|(model, m)| ModelUsageBreakdown {
                    model,
                    input_tokens: m.input,
                    cached_input_tokens: m.cached,
                    cache_creation_tokens: m.cache_write,
                    output_tokens: m.output,
                    reasoning_tokens: m.reasoning,
                    estimated_cost_usd: m.cost,
                    session_count: m.sessions.len() as u32,
                })
                .collect();
            models.sort_by(|a, b| {
                b.estimated_cost_usd
                    .partial_cmp(&a.estimated_cost_usd)
                    .unwrap_or(std::cmp::Ordering::Equal)
            });
            let daily: Vec<DailyUsageBreakdown> = acc
                .daily
                .into_iter()
                .map(|(date, d)| DailyUsageBreakdown {
                    date,
                    input_tokens: d.input,
                    cached_input_tokens: d.cached,
                    cache_creation_tokens: d.cache_write,
                    output_tokens: d.output,
                    estimated_cost_usd: d.cost,
                    sessions: d.sessions.len() as u32,
                })
                .collect();

            ProviderUsageSnapshot {
                instance_id,
                kind,
                windows,
                total_input_tokens: acc.input,
                total_output_tokens: acc.output,
                estimated_cost_usd: acc.cost,
                cached_input_tokens: acc.cached,
                cache_creation_tokens: acc.cache_write,
                reasoning_tokens: acc.reasoning,
                session_count: acc.sessions.len() as u32,
                models,
                daily,
                updated_at: now,
            }
        })
        .collect()
}
