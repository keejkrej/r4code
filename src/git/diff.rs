use std::fs;
use std::path::Path;

use crate::git::runner::{run_git, run_git_allow_failure};
use crate::git::service::{detect_default_branch, has_head_commit, resolve_repo_root};
use crate::git::types::{
    BranchCommitInfo, DiffChangeType, DiffFile, DiffFileContents, DiffFileSummary, DiffHunk,
    DiffLine, DiffLineKind, DiffPreview, DiffSource, DiffSourceKind, GitError,
    StructuredDiffPreview,
};

const EMPTY_TREE_SHA: &str = "4b825dc642cb6eb9a060e54bf8d69288fbee4904";
const MAX_DIFF_PREVIEW_BYTES: usize = 4 * 1024 * 1024;
const MAX_UNTRACKED_SYNTHETIC_BYTES: usize = 256 * 1024;

/// Parses a standard Git unified diff into structured `DiffFile` -> `DiffHunk` -> `DiffLine` trees.
pub fn parse_unified_diff(unified_diff: &str) -> Vec<DiffFile> {
    let mut files: Vec<DiffFile> = Vec::new();
    let mut current_file: Option<DiffFile> = None;
    let mut current_hunk: Option<DiffHunk> = None;
    let mut old_line_no: u32 = 0;
    let mut new_line_no: u32 = 0;

    let flush_hunk = |file: &mut Option<DiffFile>, hunk: &mut Option<DiffHunk>| {
        if let (Some(f), Some(h)) = (file.as_mut(), hunk.take()) {
            f.hunks.push(h);
        }
    };

    let flush_file = |files: &mut Vec<DiffFile>,
                      file: &mut Option<DiffFile>,
                      hunk: &mut Option<DiffHunk>| {
        flush_hunk(file, hunk);
        if let Some(mut f) = file.take() {
            if f.previous_path.is_some()
                && matches!(f.change_type, DiffChangeType::Change | DiffChangeType::RenamePure)
            {
                f.change_type = if f.additions == 0 && f.deletions == 0 && f.hunks.is_empty() {
                    DiffChangeType::RenamePure
                } else {
                    DiffChangeType::RenameChanged
                };
            }
            files.push(f);
        }
    };

    for raw_line in unified_diff.lines() {
        let line = raw_line.strip_suffix('\r').unwrap_or(raw_line);

        if let Some(rest) = line.strip_prefix("diff --git ") {
            flush_file(&mut files, &mut current_file, &mut current_hunk);
            let (old_p, new_p) = parse_diff_git_header(rest);
            let previous_path = if old_p != new_p { Some(old_p) } else { None };
            current_file = Some(DiffFile {
                path: new_p,
                previous_path,
                change_type: DiffChangeType::Change,
                is_binary: false,
                additions: 0,
                deletions: 0,
                hunks: Vec::new(),
            });
            continue;
        }

        let Some(file) = current_file.as_mut() else {
            continue;
        };

        if current_hunk.is_none() {
            if line.starts_with("new file mode ") {
                file.change_type = DiffChangeType::New;
                file.previous_path = None;
                continue;
            }
            if line.starts_with("deleted file mode ") {
                file.change_type = DiffChangeType::Deleted;
                continue;
            }
            if let Some(from) = line.strip_prefix("rename from ") {
                file.previous_path = Some(unquote_git_path(from));
                file.change_type = DiffChangeType::RenamePure;
                continue;
            }
            if let Some(to) = line.strip_prefix("rename to ") {
                file.path = unquote_git_path(to);
                if file.change_type != DiffChangeType::RenameChanged {
                    file.change_type = DiffChangeType::RenamePure;
                }
                continue;
            }
            if line.starts_with("Binary files ") || line == "GIT binary patch" {
                file.is_binary = true;
                continue;
            }
            if line.starts_with("--- ") || line.starts_with("+++ ") || line.starts_with("index ") {
                if let Some(p) = line.strip_prefix("+++ b/") {
                    file.path = unquote_git_path(p);
                } else if line == "+++ /dev/null" {
                    file.change_type = DiffChangeType::Deleted;
                } else if line == "--- /dev/null" {
                    file.change_type = DiffChangeType::New;
                    file.previous_path = None;
                }
                continue;
            }
        }

        if line.starts_with("@@ ")
            && let Some((old_start, old_count, new_start, new_count)) = parse_hunk_header(line)
        {
            flush_hunk(&mut current_file, &mut current_hunk);
            old_line_no = old_start;
            new_line_no = new_start;
            current_hunk = Some(DiffHunk {
                header: line.to_string(),
                old_start,
                old_count,
                new_start,
                new_count,
                lines: Vec::new(),
            });
            continue;
        }

        if let Some(hunk) = current_hunk.as_mut() {
            if let Some(content) = line.strip_prefix('+') {
                if let Some(f) = current_file.as_mut() {
                    f.additions += 1;
                }
                hunk.lines.push(DiffLine {
                    kind: DiffLineKind::Addition,
                    old_line: None,
                    new_line: Some(new_line_no),
                    content: content.to_string(),
                });
                new_line_no = new_line_no.saturating_add(1);
            } else if let Some(content) = line.strip_prefix('-') {
                if let Some(f) = current_file.as_mut() {
                    f.deletions += 1;
                }
                hunk.lines.push(DiffLine {
                    kind: DiffLineKind::Deletion,
                    old_line: Some(old_line_no),
                    new_line: None,
                    content: content.to_string(),
                });
                old_line_no = old_line_no.saturating_add(1);
            } else if let Some(content) = line.strip_prefix(' ') {
                hunk.lines.push(DiffLine {
                    kind: DiffLineKind::Context,
                    old_line: Some(old_line_no),
                    new_line: Some(new_line_no),
                    content: content.to_string(),
                });
                old_line_no = old_line_no.saturating_add(1);
                new_line_no = new_line_no.saturating_add(1);
            } else if line.starts_with('\\') {
                hunk.lines.push(DiffLine {
                    kind: DiffLineKind::Meta,
                    old_line: None,
                    new_line: None,
                    content: line.to_string(),
                });
            }
        }
    }

    flush_file(&mut files, &mut current_file, &mut current_hunk);
    files
}

fn parse_diff_git_header(rest: &str) -> (String, String) {
    // Handle `a/path b/path` and quoted `"a/path with spaces" "b/path with spaces"`.
    if rest.starts_with('"') {
        let mut parts = Vec::new();
        let mut cur = String::new();
        let mut in_quotes = false;
        let mut escaped = false;
        for ch in rest.chars() {
            if escaped {
                cur.push(ch);
                escaped = false;
                continue;
            }
            match ch {
                '\\' if in_quotes => {
                    cur.push(ch);
                    escaped = true;
                }
                '"' => {
                    in_quotes = !in_quotes;
                    if !in_quotes {
                        parts.push(unquote_git_path(&format!("\"{cur}\"")));
                        cur.clear();
                    }
                }
                ' ' if !in_quotes => {}
                _ => cur.push(ch),
            }
        }
        if parts.len() >= 2 {
            let a = parts[0]
                .strip_prefix("a/")
                .unwrap_or(&parts[0])
                .to_string();
            let b = parts[1]
                .strip_prefix("b/")
                .unwrap_or(&parts[1])
                .to_string();
            return (a, b);
        }
    }

    if let Some((left, right)) = rest.split_once(" b/") {
        let a = left.strip_prefix("a/").unwrap_or(left).to_string();
        let b = right.to_string();
        return (a, b);
    }

    let trimmed = rest.trim();
    (trimmed.to_string(), trimmed.to_string())
}

fn unquote_git_path(s: &str) -> String {
    let trimmed = s.trim();
    if trimmed.starts_with('"') && trimmed.ends_with('"') && trimmed.len() >= 2 {
        let inner = &trimmed[1..trimmed.len() - 1];
        let mut out = String::with_capacity(inner.len());
        let mut chars = inner.chars();
        while let Some(c) = chars.next() {
            if c == '\\' {
                match chars.next() {
                    Some('n') => out.push('\n'),
                    Some('t') => out.push('\t'),
                    Some('r') => out.push('\r'),
                    Some('"') => out.push('"'),
                    Some('\\') => out.push('\\'),
                    Some(other) => {
                        out.push('\\');
                        out.push(other);
                    }
                    None => out.push('\\'),
                }
            } else {
                out.push(c);
            }
        }
        out
    } else {
        trimmed.to_string()
    }
}

fn parse_hunk_header(line: &str) -> Option<(u32, u32, u32, u32)> {
    // Format: @@ -old_start[,old_count] +new_start[,new_count] @@ ...
    let rest = line.strip_prefix("@@ ")?;
    let end_idx = rest.find(" @@")?;
    let range_spec = &rest[..end_idx];
    let mut parts = range_spec.split_whitespace();
    let old_part = parts.next()?.strip_prefix('-')?;
    let new_part = parts.next()?.strip_prefix('+')?;

    let (old_start, old_count) = parse_range_pair(old_part)?;
    let (new_start, new_count) = parse_range_pair(new_part)?;
    Some((old_start, old_count, new_start, new_count))
}

fn parse_range_pair(spec: &str) -> Option<(u32, u32)> {
    if let Some((s, c)) = spec.split_once(',') {
        Some((s.parse().ok()?, c.parse().ok()?))
    } else {
        Some((spec.parse().ok()?, 1))
    }
}

fn summarize_parsed_files(parsed: &[DiffFile]) -> Vec<DiffFileSummary> {
    parsed
        .iter()
        .map(|f| DiffFileSummary {
            path: f.path.clone(),
            previous_path: f.previous_path.clone(),
            change_type: f.change_type,
            additions: f.additions,
            deletions: f.deletions,
        })
        .collect()
}

pub(crate) fn diff_preview(
    cwd: &Path,
    kind: DiffSourceKind,
    base_ref: Option<&str>,
    commit_sha: Option<&str>,
    ignore_ws: bool,
) -> Result<DiffPreview, GitError> {
    let repo_root = resolve_repo_root(cwd)?;

    match kind {
        DiffSourceKind::WorkingTree => diff_working_tree(&repo_root, ignore_ws),
        DiffSourceKind::BranchRange => diff_branch_range(&repo_root, base_ref, ignore_ws),
        DiffSourceKind::Commit => {
            let sha = commit_sha.ok_or_else(|| {
                GitError::InvalidArgument("commit_sha is required for Commit diff".to_string())
            })?;
            diff_commit(&repo_root, sha, ignore_ws)
        }
    }
}

pub(crate) fn get_diff_preview(
    cwd: &Path,
    source: &DiffSource,
    ignore_ws: bool,
) -> Result<StructuredDiffPreview, GitError> {
    let preview = match source {
        DiffSource::WorkingTree => {
            diff_preview(cwd, DiffSourceKind::WorkingTree, None, None, ignore_ws)?
        }
        DiffSource::BranchRange { base_ref } => diff_preview(
            cwd,
            DiffSourceKind::BranchRange,
            base_ref.as_deref(),
            None,
            ignore_ws,
        )?,
        DiffSource::Commit { sha } => {
            diff_preview(cwd, DiffSourceKind::Commit, None, Some(sha.as_str()), ignore_ws)?
        }
    };
    let parsed_files = preview.parse_files();
    Ok(StructuredDiffPreview {
        preview,
        parsed_files,
    })
}

fn diff_working_tree(repo_root: &Path, ignore_ws: bool) -> Result<DiffPreview, GitError> {
    let has_head = has_head_commit(repo_root);
    let base = if has_head { "HEAD" } else { EMPTY_TREE_SHA };

    let mut args = vec!["diff", "--find-renames", "--no-color"];
    if ignore_ws {
        args.push("-w");
    }
    args.push(base);

    let out = run_git_allow_failure(repo_root, &args, &[], MAX_DIFF_PREVIEW_BYTES)?;
    if !out.success {
        return Err(GitError::CommandFailed {
            command: format!("git {}", args.join(" ")),
            code: out.status_code,
            stderr: out.stderr,
        });
    }

    let mut unified_diff = out.stdout_string();
    let mut truncated = out.stdout_truncated;

    // Synthesize unified patches for untracked files so working tree preview includes new files.
    if !truncated
        && let Ok(untracked_out) = run_git(
            repo_root,
            ["ls-files", "--others", "--exclude-standard", "-z"],
        )
    {
        for raw_rel in untracked_out.stdout.split(|&b| b == 0) {
            if raw_rel.is_empty() {
                continue;
            }
            let rel = String::from_utf8_lossy(raw_rel).into_owned();
            let full = repo_root.join(&rel);
            let Ok(meta) = fs::metadata(&full) else {
                continue;
            };
            if !meta.is_file() {
                continue;
            }
            let patch = synthesize_untracked_patch(&rel, &full);
            if unified_diff.len() + patch.len() > MAX_DIFF_PREVIEW_BYTES {
                truncated = true;
                break;
            }
            if !unified_diff.is_empty() && !unified_diff.ends_with('\n') {
                unified_diff.push('\n');
            }
            unified_diff.push_str(&patch);
        }
    }

    let parsed = parse_unified_diff(&unified_diff);
    let files = summarize_parsed_files(&parsed);

    Ok(DiffPreview {
        source_kind: DiffSourceKind::WorkingTree,
        title: "Working Tree Changes".to_string(),
        base_ref: Some(base.to_string()),
        head_ref: Some("WORKTREE".to_string()),
        merge_base: None,
        files,
        unified_diff,
        truncated,
    })
}

fn synthesize_untracked_patch(rel_path: &str, full_path: &Path) -> String {
    let bytes = match fs::read(full_path) {
        Ok(b) => b,
        Err(_) => return String::new(),
    };

    let norm_path = rel_path.replace('\\', "/");
    let header = format!(
        "diff --git a/{norm_path} b/{norm_path}\nnew file mode 100644\nindex 0000000..0000000\n"
    );

    if bytes.is_empty() {
        return header;
    }

    let sniff_len = bytes.len().min(8192);
    if bytes[..sniff_len].contains(&0) || bytes.len() > MAX_UNTRACKED_SYNTHETIC_BYTES {
        return format!(
            "{header}Binary files /dev/null and b/{norm_path} differ\n"
        );
    }

    let text = String::from_utf8_lossy(&bytes);
    let lines: Vec<&str> = text.lines().collect();
    let count = lines.len();
    let mut out = String::with_capacity(header.len() + bytes.len() + 128);
    out.push_str(&header);
    out.push_str("--- /dev/null\n");
    out.push_str(&format!("+++ b/{norm_path}\n"));
    out.push_str(&format!("@@ -0,0 +1,{count} @@\n"));
    for line in lines {
        out.push('+');
        out.push_str(line.strip_suffix('\r').unwrap_or(line));
        out.push('\n');
    }
    if !text.ends_with('\n') {
        out.push_str("\\ No newline at end of file\n");
    }
    out
}

fn diff_branch_range(
    repo_root: &Path,
    base_ref: Option<&str>,
    ignore_ws: bool,
) -> Result<DiffPreview, GitError> {
    let resolved_base = match base_ref {
        Some(b) if !b.trim().is_empty() => b.trim().to_string(),
        _ => detect_default_branch(repo_root).ok_or_else(|| {
            GitError::InvalidArgument(
                "could not determine base branch; pass base_ref explicitly".to_string(),
            )
        })?,
    };

    let merge_base = run_git(repo_root, ["merge-base", &resolved_base, "HEAD"])
        .ok()
        .map(|o| o.stdout_string().trim().to_string())
        .filter(|s| !s.is_empty());

    let range_spec = match merge_base.as_deref() {
        Some(mb) => format!("{mb}..HEAD"),
        None => format!("{resolved_base}..HEAD"),
    };

    let mut args = vec!["diff", "--find-renames", "--no-color"];
    if ignore_ws {
        args.push("-w");
    }
    args.push(&range_spec);

    let out = run_git_allow_failure(repo_root, &args, &[], MAX_DIFF_PREVIEW_BYTES)?;
    if !out.success {
        return Err(GitError::CommandFailed {
            command: format!("git {}", args.join(" ")),
            code: out.status_code,
            stderr: out.stderr,
        });
    }

    let unified_diff = out.stdout_string();
    let parsed = parse_unified_diff(&unified_diff);
    let files = summarize_parsed_files(&parsed);

    let head_branch = run_git(repo_root, ["rev-parse", "--abbrev-ref", "HEAD"])
        .ok()
        .map(|o| o.stdout_string().trim().to_string());

    Ok(DiffPreview {
        source_kind: DiffSourceKind::BranchRange,
        title: format!("Branch Diff ({resolved_base}...HEAD)"),
        base_ref: Some(resolved_base),
        head_ref: head_branch,
        merge_base,
        files,
        unified_diff,
        truncated: out.stdout_truncated,
    })
}

fn diff_commit(repo_root: &Path, sha: &str, ignore_ws: bool) -> Result<DiffPreview, GitError> {
    let mut args = vec!["show", "--format=", "--find-renames", "--no-color"];
    if ignore_ws {
        args.push("-w");
    }
    args.push(sha);

    let out = run_git_allow_failure(repo_root, &args, &[], MAX_DIFF_PREVIEW_BYTES)?;
    if !out.success {
        return Err(GitError::CommandFailed {
            command: format!("git {}", args.join(" ")),
            code: out.status_code,
            stderr: out.stderr,
        });
    }

    let subject = run_git(repo_root, ["show", "-s", "--format=%s", sha])
        .ok()
        .map(|o| o.stdout_string().trim().to_string())
        .filter(|s| !s.is_empty())
        .unwrap_or_else(|| format!("Commit {sha}"));

    let parent = run_git(repo_root, ["rev-parse", "--verify", &format!("{sha}^")])
        .ok()
        .map(|o| o.stdout_string().trim().to_string());

    let unified_diff = out.stdout_string();
    let parsed = parse_unified_diff(&unified_diff);
    let files = summarize_parsed_files(&parsed);

    Ok(DiffPreview {
        source_kind: DiffSourceKind::Commit,
        title: subject,
        base_ref: parent,
        head_ref: Some(sha.to_string()),
        merge_base: None,
        files,
        unified_diff,
        truncated: out.stdout_truncated,
    })
}

pub(crate) fn diff_file_contents(
    cwd: &Path,
    kind: DiffSourceKind,
    base_ref: Option<&str>,
    head_ref: Option<&str>,
    old_path: &str,
    new_path: &str,
) -> Result<DiffFileContents, GitError> {
    let repo_root = resolve_repo_root(cwd)?;

    match kind {
        DiffSourceKind::WorkingTree => {
            let old_contents = if !old_path.is_empty() && has_head_commit(&repo_root) {
                git_show_blob(&repo_root, "HEAD", old_path).unwrap_or_default()
            } else {
                String::new()
            };
            let new_contents = if !new_path.is_empty() {
                let target = safe_repo_file_path(&repo_root, new_path)?;
                fs::read_to_string(target).unwrap_or_default()
            } else {
                String::new()
            };
            Ok(DiffFileContents {
                old_contents,
                new_contents,
            })
        }
        DiffSourceKind::BranchRange => {
            let resolved_base = match base_ref {
                Some(b) if !b.trim().is_empty() => b.trim().to_string(),
                _ => detect_default_branch(&repo_root).unwrap_or_else(|| "HEAD".to_string()),
            };
            let resolved_head = head_ref
                .filter(|h| !h.trim().is_empty())
                .unwrap_or("HEAD");
            let effective_base = run_git(&repo_root, ["merge-base", &resolved_base, resolved_head])
                .ok()
                .map(|o| o.stdout_string().trim().to_string())
                .filter(|s| !s.is_empty())
                .unwrap_or(resolved_base);

            let old_contents = if !old_path.is_empty() {
                git_show_blob(&repo_root, &effective_base, old_path).unwrap_or_default()
            } else {
                String::new()
            };
            let new_contents = if !new_path.is_empty() {
                git_show_blob(&repo_root, resolved_head, new_path).unwrap_or_default()
            } else {
                String::new()
            };
            Ok(DiffFileContents {
                old_contents,
                new_contents,
            })
        }
        DiffSourceKind::Commit => {
            let sha = head_ref
                .or(base_ref)
                .ok_or_else(|| GitError::InvalidArgument("head_ref commit SHA required".into()))?;
            let parent_spec = format!("{sha}^");
            let old_contents = if !old_path.is_empty() {
                git_show_blob(&repo_root, &parent_spec, old_path).unwrap_or_default()
            } else {
                String::new()
            };
            let new_contents = if !new_path.is_empty() {
                git_show_blob(&repo_root, sha, new_path).unwrap_or_default()
            } else {
                String::new()
            };
            Ok(DiffFileContents {
                old_contents,
                new_contents,
            })
        }
    }
}

fn safe_repo_file_path(repo_root: &Path, rel_path: &str) -> Result<std::path::PathBuf, GitError> {
    if rel_path.contains('\0') {
        return Err(GitError::InvalidArgument(format!(
            "path traversal rejected: '{rel_path}'"
        )));
    }
    let trimmed = rel_path.trim();
    if Path::new(trimmed).is_absolute()
        || trimmed.starts_with('/')
        || trimmed.starts_with('\\')
        || (trimmed.len() >= 2 && trimmed.as_bytes()[1] == b':')
    {
        return Err(GitError::InvalidArgument(format!(
            "path traversal rejected: '{rel_path}'"
        )));
    }
    let canonical_root = fs::canonicalize(repo_root).unwrap_or_else(|_| repo_root.to_path_buf());
    let mut candidate = canonical_root.clone();
    for part in trimmed.split(['/', '\\']) {
        match part {
            "" | "." => continue,
            ".." => {
                return Err(GitError::InvalidArgument(format!(
                    "path traversal rejected: '{rel_path}'"
                )));
            }
            seg => candidate.push(seg),
        }
    }
    if candidate.exists() {
        let canonical_target = fs::canonicalize(&candidate)?;
        if !canonical_target.starts_with(&canonical_root) {
            return Err(GitError::InvalidArgument(format!(
                "path traversal rejected: '{rel_path}'"
            )));
        }
        return Ok(canonical_target);
    }
    Ok(candidate)
}

fn git_show_blob(repo_root: &Path, rev: &str, rel_path: &str) -> Option<String> {
    let norm = rel_path.replace('\\', "/");
    let spec = format!("{rev}:{norm}");
    let out = run_git(repo_root, ["show", &spec]).ok()?;
    Some(out.stdout_string())
}

pub(crate) fn branch_commits(
    cwd: &Path,
    base_ref: Option<&str>,
    limit: usize,
) -> Result<Vec<BranchCommitInfo>, GitError> {
    let repo_root = resolve_repo_root(cwd)?;
    if !has_head_commit(&repo_root) {
        return Ok(Vec::new());
    }

    let cap = if limit == 0 { 50 } else { limit.min(500) };
    let cap_str = cap.to_string();
    let mut args = vec![
        "log".to_string(),
        "--format=%H%x1f%s%x1f%cI".to_string(),
        "-n".to_string(),
        cap_str,
    ];

    if let Some(base) = base_ref.filter(|b| !b.trim().is_empty()) {
        args.push(format!("{base}..HEAD"));
    }

    let out = run_git(&repo_root, &args)?;
    let stdout = out.stdout_string();
    let mut commits = Vec::new();

    for line in stdout.lines() {
        if line.trim().is_empty() {
            continue;
        }
        let mut parts = line.splitn(3, '\x1f');
        let sha = parts.next().unwrap_or("").trim().to_string();
        let subject = parts.next().unwrap_or("").trim().to_string();
        let committed_at = parts.next().unwrap_or("").trim().to_string();
        if !sha.is_empty() {
            commits.push(BranchCommitInfo {
                sha,
                subject,
                committed_at,
            });
        }
    }

    Ok(commits)
}
