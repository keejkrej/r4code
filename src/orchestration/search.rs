use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};

use crate::orchestration::errors::Error;
use crate::orchestration::ids::{MessageID, ProjectID, ThreadID};
use crate::orchestration::store::{MemoryStore, Store};

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ThreadSearchHit {
    pub thread_id: ThreadID,
    pub project_id: ProjectID,
    pub title: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub message_id: Option<MessageID>,
    pub snippet: String,
    pub rank: i64,
    pub updated_at: DateTime<Utc>,
}

#[derive(Debug, Clone, Default)]
pub struct ThreadSearchQuery {
    pub query: String,
    pub project_id: Option<ProjectID>,
    pub include_archived: bool,
    pub limit: usize,
}

pub trait SearchStore: Send + Sync {
    fn search_threads(&self, query: &ThreadSearchQuery) -> Result<Vec<ThreadSearchHit>, Error>;
    fn search_in_thread(&self, thread_id: &str, query: &str) -> Result<Vec<ThreadSearchHit>, Error>;
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct SearchTerm {
    pub text: String,
    pub exact_phrase: bool,
}

/// Parses a user query into terms, preserving `"double-quoted phrases"` together.
pub(crate) fn parse_search_terms(input: &str) -> Vec<SearchTerm> {
    let mut terms = Vec::new();
    let mut chars = input.chars().peekable();
    while let Some(&ch) = chars.peek() {
        if ch.is_whitespace() {
            chars.next();
            continue;
        }
        if ch == '"' {
            chars.next();
            let mut phrase = String::new();
            while let Some(c) = chars.next() {
                if c == '"' {
                    break;
                }
                phrase.push(c);
            }
            let trimmed = phrase.trim();
            if !trimmed.is_empty() {
                terms.push(SearchTerm {
                    text: trimmed.to_string(),
                    exact_phrase: true,
                });
            }
        } else {
            let mut token = String::new();
            while let Some(&c) = chars.peek() {
                if c.is_whitespace() || c == '"' {
                    break;
                }
                token.push(c);
                chars.next();
            }
            let trimmed = token.trim();
            if !trimmed.is_empty() {
                terms.push(SearchTerm {
                    text: trimmed.to_string(),
                    exact_phrase: false,
                });
            }
        }
    }
    terms
}

/// Converts parsed search terms into a safe SQLite FTS5 `MATCH` expression.
pub(crate) fn build_fts5_query(input: &str) -> Option<String> {
    let terms = parse_search_terms(input);
    if terms.is_empty() {
        return None;
    }
    let parts: Vec<String> = terms
        .into_iter()
        .map(|term| {
            let escaped = term.text.replace('"', "\"\"");
            if term.exact_phrase {
                format!("\"{escaped}\"")
            } else if escaped.chars().all(|c| c.is_alphanumeric() || c == '_') {
                format!("\"{escaped}\"*")
            } else {
                format!("\"{escaped}\"")
            }
        })
        .collect();
    Some(parts.join(" AND "))
}

pub(crate) fn matches_all_terms(haystack: &str, terms: &[SearchTerm]) -> bool {
    if terms.is_empty() {
        return false;
    }
    let lower = haystack.to_lowercase();
    terms.iter().all(|term| lower.contains(&term.text.to_lowercase()))
}

pub(crate) fn make_snippet(text: &str, first_term: &str, max_chars: usize) -> String {
    let chars: Vec<char> = text.chars().collect();
    if chars.is_empty() {
        return String::new();
    }

    let match_char_idx = if first_term.is_empty() {
        0
    } else {
        let needle: Vec<char> = first_term.to_lowercase().chars().collect();
        let mut lower_mapped: Vec<(usize, char)> = Vec::with_capacity(chars.len());
        for (idx, ch) in chars.iter().enumerate() {
            for lc in ch.to_lowercase() {
                lower_mapped.push((idx, lc));
            }
        }
        if needle.is_empty() || needle.len() > lower_mapped.len() {
            0
        } else {
            lower_mapped
                .windows(needle.len())
                .find(|w| w.iter().zip(&needle).all(|((_, a), b)| a == b))
                .map(|w| w[0].0)
                .unwrap_or(0)
        }
    };

    let start = match_char_idx.saturating_sub(40);
    let end = (start.saturating_add(max_chars)).min(chars.len());
    let slice: String = chars[start..end].iter().collect();
    let mut snippet = slice.trim().to_string();
    if start > 0 {
        snippet = format!("…{snippet}");
    }
    if end < chars.len() {
        snippet.push('…');
    }
    snippet
}

impl SearchStore for MemoryStore {
    fn search_threads(&self, query: &ThreadSearchQuery) -> Result<Vec<ThreadSearchHit>, Error> {
        let terms = parse_search_terms(&query.query);
        if terms.is_empty() {
            return Ok(Vec::new());
        }
        let limit = if query.limit == 0 { 50 } else { query.limit };
        let snapshots = self.list()?;
        let mut hits = Vec::new();
        for snap in snapshots {
            let thread = &snap.projection.thread;
            if thread.deleted_at.is_some() {
                continue;
            }
            if !query.include_archived && thread.archived_at.is_some() {
                continue;
            }
            if let Some(ref pid) = query.project_id {
                if &thread.project_id != pid {
                    continue;
                }
            }

            if matches_all_terms(&thread.title, &terms) {
                hits.push(ThreadSearchHit {
                    thread_id: thread.id.clone(),
                    project_id: thread.project_id.clone(),
                    title: thread.title.clone(),
                    message_id: None,
                    snippet: make_snippet(&thread.title, &terms[0].text, 140),
                    rank: 100,
                    updated_at: snap.projection.updated_at,
                });
                continue;
            }

            for msg in &snap.projection.messages {
                if matches_all_terms(&msg.text, &terms) {
                    hits.push(ThreadSearchHit {
                        thread_id: thread.id.clone(),
                        project_id: thread.project_id.clone(),
                        title: thread.title.clone(),
                        message_id: Some(msg.id.clone()),
                        snippet: make_snippet(&msg.text, &terms[0].text, 140),
                        rank: 50,
                        updated_at: snap.projection.updated_at,
                    });
                    break;
                }
            }
        }
        hits.sort_by(|a, b| {
            b.rank
                .cmp(&a.rank)
                .then_with(|| b.updated_at.cmp(&a.updated_at))
        });
        hits.truncate(limit);
        Ok(hits)
    }

    fn search_in_thread(&self, thread_id: &str, query: &str) -> Result<Vec<ThreadSearchHit>, Error> {
        let terms = parse_search_terms(query);
        if terms.is_empty() {
            return Ok(Vec::new());
        }
        let snap = self.snapshot(thread_id)?;
        let thread = &snap.projection.thread;
        let mut hits = Vec::new();
        for (idx, msg) in snap.projection.messages.iter().enumerate() {
            if matches_all_terms(&msg.text, &terms) {
                hits.push(ThreadSearchHit {
                    thread_id: thread.id.clone(),
                    project_id: thread.project_id.clone(),
                    title: thread.title.clone(),
                    message_id: Some(msg.id.clone()),
                    snippet: make_snippet(&msg.text, &terms[0].text, 160),
                    rank: idx as i64,
                    updated_at: msg.updated_at,
                });
            }
        }
        Ok(hits)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn make_snippet_handles_unicode_case_folding_expansion_without_panic() {
        // Capital dotted I (`İ`, U+0130, 2 bytes) expands to `i\u{307}` (3 bytes, 2 chars)
        // under `.to_lowercase()`, which must not panic when slicing the original string.
        let prefix = "İ".repeat(80);
        let text = format!("{prefix} target_phrase trailing text");
        let snippet = make_snippet(&text, "target_phrase", 60);
        assert!(snippet.contains("target_phrase"));
        assert!(snippet.starts_with('…'));

        let istanbul = make_snippet("İstanbul city guide", "istanbul", 40);
        assert!(istanbul.contains("İstanbul"));
    }
}
