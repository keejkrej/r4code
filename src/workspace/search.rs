use std::fs::File;
use std::io::{BufRead, BufReader, Read};
use std::path::Path;

use ignore::WalkBuilder;
use ignore::overrides::OverrideBuilder;
use regex::RegexBuilder;

use crate::workspace::files::detect_mime;
use crate::workspace::tree::{resolve_safe_path, to_rel_slash};
use crate::workspace::types::{
    ContentMatch, ContentSearchResult, EntryKind, FilePreviewKind, SearchContentsInput,
    SearchEntriesInput, WorkspaceEntry, WorkspaceError,
};

const MAX_GREP_FILE_BYTES: u64 = 4 * 1024 * 1024;
const BINARY_SNIFF_BYTES: usize = 8192;

/// Ranked fuzzy matching score for workspace paths and filenames.
/// Higher score means better match; returns `None` when `query` is not a subsequence of `path`.
pub fn fuzzy_score(query: &str, rel_path: &str, name: &str) -> Option<i32> {
    let q = query.trim();
    if q.is_empty() {
        return Some(0);
    }

    let q_lower = q.to_lowercase();
    let name_lower = name.to_lowercase();
    let path_lower = rel_path.to_lowercase();

    // Fast high-priority bonuses for exact/prefix/substring matches on filename or path.
    let mut bonus = 0i32;
    if name_lower == q_lower {
        bonus += 10_000;
    } else if name_lower.starts_with(&q_lower) {
        bonus += 6_000;
    } else if let Some(idx) = name_lower.find(&q_lower) {
        bonus += 4_000 - (idx as i32 * 5);
    } else if path_lower == q_lower {
        bonus += 5_000;
    } else if path_lower.ends_with(&q_lower) {
        bonus += 3_500;
    } else if let Some(idx) = path_lower.find(&q_lower) {
        bonus += 2_000 - (idx as i32 * 2);
    }

    // Subsequence match on filename first (preferred), else on full relative path.
    let sub_score = subsequence_score(&q_lower, name, &name_lower)
        .map(|s| s + 500)
        .or_else(|| subsequence_score(&q_lower, rel_path, &path_lower))?;

    // Slightly favor shorter paths on ties.
    let length_penalty = (rel_path.len().min(500) as i32) / 2;
    Some(bonus + sub_score - length_penalty)
}

fn subsequence_score(q_lower: &str, original: &str, _lower: &str) -> Option<i32> {
    let q_chars: Vec<char> = q_lower.chars().collect();
    if q_chars.is_empty() {
        return Some(0);
    }
    let orig_chars: Vec<char> = original.chars().collect();
    // Map each lowercased char back to its original character index so multi-char
    // Unicode case-folding expansions (e.g. `İ` -> `i\u{307}`) never index out of bounds.
    let mut lower_mapped: Vec<(usize, char)> = Vec::with_capacity(orig_chars.len());
    for (orig_idx, ch) in orig_chars.iter().enumerate() {
        for lc in ch.to_lowercase() {
            lower_mapped.push((orig_idx, lc));
        }
    }

    let mut qi = 0usize;
    let mut score = 0i32;
    let mut prev_match_idx: Option<usize> = None;

    for (ti, &(orig_idx, tc)) in lower_mapped.iter().enumerate() {
        if tc == q_chars[qi] {
            score += 10;

            // Consecutive match bonus.
            if let Some(prev) = prev_match_idx {
                if ti == prev + 1 {
                    score += 25;
                } else {
                    score -= ((ti - prev - 1).min(20) as i32) * 2;
                }
            } else if orig_idx == 0 {
                // Start of string bonus.
                score += 40;
            }

            // Boundary bonus (after /, -, _, ., space, or camelCase transition).
            if orig_idx > 0
                && let (Some(&prev_orig), Some(&cur_orig)) =
                    (orig_chars.get(orig_idx - 1), orig_chars.get(orig_idx))
            {
                if matches!(prev_orig, '/' | '\\' | '-' | '_' | '.' | ' ') {
                    score += 30;
                } else if prev_orig.is_lowercase() && cur_orig.is_uppercase() {
                    score += 25;
                }
            }

            prev_match_idx = Some(ti);
            qi += 1;
            if qi == q_chars.len() {
                return Some(score);
            }
        }
    }

    None
}

fn is_image_path(path: &Path) -> bool {
    let (_, kind) = detect_mime(path, &[]);
    kind == FilePreviewKind::Image
}

pub(crate) fn search_entries(
    input: &SearchEntriesInput,
) -> Result<(Vec<WorkspaceEntry>, bool), WorkspaceError> {
    let (root, _, _) = resolve_safe_path(&input.cwd, "", true)?;
    let limit = if input.limit == 0 {
        100
    } else {
        input.limit.min(200)
    };
    let query = input.query.trim();

    let walker = WalkBuilder::new(&root)
        .git_ignore(true)
        .git_global(true)
        .git_exclude(true)
        .ignore(true)
        .hidden(false)
        .filter_entry(|entry| entry.file_name() != ".git")
        .build();

    let mut scored: Vec<(i32, WorkspaceEntry)> = Vec::new();

    for dent in walker.flatten() {
        let path = dent.path();
        if path == root {
            continue;
        }
        let meta = match dent.metadata() {
            Ok(m) => m,
            Err(_) => continue,
        };
        let is_dir = meta.is_dir();
        let kind = if is_dir {
            EntryKind::Directory
        } else {
            EntryKind::File
        };

        if let Some(expected_kind) = input.kind
            && kind != expected_kind
        {
            continue;
        }

        if input.image_only && (is_dir || !is_image_path(path)) {
            continue;
        }

        let Some(rel) = to_rel_slash(&root, path) else {
            continue;
        };
        let name = path
            .file_name()
            .map(|n| n.to_string_lossy().into_owned())
            .unwrap_or_else(|| rel.clone());

        let score = if query.is_empty() {
            0
        } else {
            match fuzzy_score(query, &rel, &name) {
                Some(s) => s,
                None => continue,
            }
        };

        scored.push((
            score,
            WorkspaceEntry {
                path: rel,
                name,
                kind,
                ignored: false,
                size_bytes: if is_dir { None } else { Some(meta.len()) },
            },
        ));
    }

    if query.is_empty() {
        scored.sort_by(|a, b| a.1.path.cmp(&b.1.path));
    } else {
        scored.sort_by(|a, b| b.0.cmp(&a.0).then_with(|| a.1.path.cmp(&b.1.path)));
    }

    let truncated = scored.len() > limit;
    let entries = scored.into_iter().take(limit).map(|(_, e)| e).collect();
    Ok((entries, truncated))
}

pub(crate) fn search_contents(
    input: &SearchContentsInput,
    include_globs: &[String],
    exclude_globs: &[String],
) -> Result<ContentSearchResult, WorkspaceError> {
    let (root, _, _) = resolve_safe_path(&input.cwd, "", true)?;
    if input.query.is_empty() {
        return Ok(ContentSearchResult::default());
    }

    let limit = if input.limit == 0 {
        200
    } else {
        input.limit.min(500)
    };

    let (regex, regex_fallback_error) = compile_search_regex(input)?;

    let mut walk_builder = WalkBuilder::new(&root);
    walk_builder
        .git_ignore(true)
        .git_global(true)
        .git_exclude(true)
        .ignore(true)
        .hidden(false)
        .filter_entry(|entry| entry.file_name() != ".git");

    // Compile optional include/exclude globs separately so positive globs filter ON TOP of
    // `.gitignore` rather than overriding gitignore exclusions.
    let glob_filter = if !include_globs.is_empty() || !exclude_globs.is_empty() {
        let mut overrides = OverrideBuilder::new(&root);
        for glob in include_globs {
            let trimmed = glob.trim();
            if !trimmed.is_empty() {
                overrides.add(trimmed).map_err(|e| {
                    WorkspaceError::InvalidInput(format!("invalid include glob '{trimmed}': {e}"))
                })?;
            }
        }
        for glob in exclude_globs {
            let trimmed = glob.trim();
            if !trimmed.is_empty() {
                let negated = if trimmed.starts_with('!') {
                    trimmed.to_string()
                } else {
                    format!("!{trimmed}")
                };
                overrides.add(&negated).map_err(|e| {
                    WorkspaceError::InvalidInput(format!("invalid exclude glob '{trimmed}': {e}"))
                })?;
            }
        }
        let built = overrides.build().map_err(|e| {
            WorkspaceError::InvalidInput(format!("failed to compile glob overrides: {e}"))
        })?;
        Some(built)
    } else {
        None
    };

    let has_include_globs = include_globs.iter().any(|g| !g.trim().is_empty());

    let mut files_to_scan = Vec::new();
    for dent in walk_builder.build().flatten() {
        let path = dent.path();
        if path == root {
            continue;
        }
        let meta = match dent.metadata() {
            Ok(m) => m,
            Err(_) => continue,
        };
        if !meta.is_file() || meta.len() > MAX_GREP_FILE_BYTES {
            continue;
        }
        if let Some(ref ov) = glob_filter {
            let matched = ov.matched(path, false);
            if matched.is_ignore() || (has_include_globs && !matched.is_whitelist()) {
                continue;
            }
        }
        if let Some(rel) = to_rel_slash(&root, path) {
            files_to_scan.push((rel, path.to_path_buf()));
        }
    }
    files_to_scan.sort_by(|a, b| a.0.cmp(&b.0));

    let mut matches = Vec::new();
    let mut truncated = false;

    'files: for (rel_path, full_path) in files_to_scan {
        let Ok(mut file) = File::open(&full_path) else {
            continue;
        };

        // Sniff header for binary NUL bytes before scanning lines.
        let mut sniff = [0u8; BINARY_SNIFF_BYTES];
        let Ok(n) = file.read(&mut sniff) else {
            continue;
        };
        if sniff[..n].contains(&0) {
            continue;
        }

        // Re-open or rewind for line-by-line buffered reading.
        let Ok(file) = File::open(&full_path) else {
            continue;
        };
        let mut reader = BufReader::new(file);
        let mut buf = Vec::new();
        let mut line_number = 0usize;

        loop {
            buf.clear();
            let Ok(read_bytes) = reader.read_until(b'\n', &mut buf) else {
                break;
            };
            if read_bytes == 0 {
                break;
            }
            line_number += 1;

            // Strip trailing CR/LF.
            while matches!(buf.last(), Some(b'\n' | b'\r')) {
                buf.pop();
            }

            let line_str = String::from_utf8_lossy(&buf);
            let ranges: Vec<(usize, usize)> = regex
                .find_iter(&line_str)
                .map(|m| (m.start(), m.end()))
                .collect();

            if !ranges.is_empty() {
                if matches.len() >= limit {
                    truncated = true;
                    break 'files;
                }
                matches.push(ContentMatch {
                    path: rel_path.clone(),
                    line_number,
                    line_content: line_str.into_owned(),
                    match_ranges: ranges,
                });
            }
        }
    }

    Ok(ContentSearchResult {
        matches,
        truncated,
        regex_fallback_error,
    })
}

fn compile_search_regex(
    input: &SearchContentsInput,
) -> Result<(regex::Regex, Option<String>), WorkspaceError> {
    let wrap_word = |pat: String| {
        if input.whole_word {
            format!(r"\b(?:{pat})\b")
        } else {
            pat
        }
    };

    if input.use_regex {
        let pattern = wrap_word(input.query.clone());
        match RegexBuilder::new(&pattern)
            .case_insensitive(!input.case_sensitive)
            .build()
        {
            Ok(re) => Ok((re, None)),
            Err(err) => {
                // Graceful fallback to literal search while reporting the regex error.
                let fallback_pat = wrap_word(regex::escape(&input.query));
                let fallback_re = RegexBuilder::new(&fallback_pat)
                    .case_insensitive(!input.case_sensitive)
                    .build()
                    .map_err(|e| WorkspaceError::InvalidInput(e.to_string()))?;
                Ok((fallback_re, Some(err.to_string())))
            }
        }
    } else {
        let pattern = wrap_word(regex::escape(&input.query));
        let re = RegexBuilder::new(&pattern)
            .case_insensitive(!input.case_sensitive)
            .build()
            .map_err(|e| WorkspaceError::InvalidInput(e.to_string()))?;
        Ok((re, None))
    }
}
