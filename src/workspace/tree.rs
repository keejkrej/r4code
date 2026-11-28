use std::fs;
use std::path::{Component, Path, PathBuf};

use ignore::WalkBuilder;
use ignore::gitignore::{Gitignore, GitignoreBuilder};

use crate::workspace::search::fuzzy_score;
use crate::workspace::types::{EntryKind, WorkspaceEntry, WorkspaceError};

/// Normalizes a path relative to `root` using forward slashes.
pub(crate) fn to_rel_slash(root: &Path, path: &Path) -> Option<String> {
    let rel = path.strip_prefix(root).ok()?;
    let mut parts = Vec::new();
    for comp in rel.components() {
        match comp {
            Component::Normal(os) => parts.push(os.to_string_lossy().into_owned()),
            Component::CurDir => {}
            _ => return None,
        }
    }
    Some(parts.join("/"))
}

/// Canonicalizes `cwd` and resolves `rel_path` strictly inside `cwd`, rejecting
/// path traversal (`..`), absolute paths, Windows prefixes, NUL bytes, and symlink escapes.
///
/// Returns `(canonical_root, target_path, normalized_rel_slash)`.
pub(crate) fn resolve_safe_path(
    cwd: &Path,
    rel_path: &str,
    must_exist: bool,
) -> Result<(PathBuf, PathBuf, String), WorkspaceError> {
    if rel_path.contains('\0') {
        return Err(WorkspaceError::PathTraversal {
            root: cwd.to_path_buf(),
            path: rel_path.to_string(),
        });
    }

    let root = fs::canonicalize(cwd).map_err(|err| {
        if err.kind() == std::io::ErrorKind::NotFound {
            WorkspaceError::NotFound(cwd.display().to_string())
        } else {
            WorkspaceError::Io(err)
        }
    })?;

    let trimmed = rel_path.trim();
    if trimmed.is_empty() || trimmed == "." {
        return Ok((root.clone(), root, String::new()));
    }

    // Reject absolute or drive-prefixed paths across platforms (including Windows drive letters and UNC).
    let raw_path = Path::new(trimmed);
    if raw_path.is_absolute()
        || trimmed.starts_with('/')
        || trimmed.starts_with('\\')
        || (trimmed.len() >= 2 && trimmed.as_bytes()[1] == b':')
    {
        return Err(WorkspaceError::PathTraversal {
            root,
            path: rel_path.to_string(),
        });
    }

    let mut clean_parts = Vec::new();
    for part in trimmed.split(['/', '\\']) {
        match part {
            "" | "." => continue,
            ".." => {
                return Err(WorkspaceError::PathTraversal {
                    root,
                    path: rel_path.to_string(),
                });
            }
            seg => clean_parts.push(seg),
        }
    }

    let mut candidate = root.clone();
    for part in &clean_parts {
        candidate.push(part);
    }

    if must_exist {
        let canonical_target = fs::canonicalize(&candidate).map_err(|err| {
            if err.kind() == std::io::ErrorKind::NotFound {
                WorkspaceError::NotFound(rel_path.to_string())
            } else {
                WorkspaceError::Io(err)
            }
        })?;
        if !canonical_target.starts_with(&root) {
            return Err(WorkspaceError::PathTraversal {
                root,
                path: rel_path.to_string(),
            });
        }
        let rel_norm = to_rel_slash(&root, &canonical_target).unwrap_or_else(|| clean_parts.join("/"));
        return Ok((root, canonical_target, rel_norm));
    }

    // For write targets that may not exist yet:
    // Verify the deepest existing ancestor stays inside `root` (blocks symlink escapes).
    if candidate.exists() {
        let canonical_target = fs::canonicalize(&candidate)?;
        if !canonical_target.starts_with(&root) {
            return Err(WorkspaceError::PathTraversal {
                root,
                path: rel_path.to_string(),
            });
        }
        let rel_norm = to_rel_slash(&root, &canonical_target).unwrap_or_else(|| clean_parts.join("/"));
        return Ok((root, canonical_target, rel_norm));
    }

    let mut ancestor = candidate.as_path();
    while let Some(parent) = ancestor.parent() {
        if parent.exists() {
            let canonical_parent = fs::canonicalize(parent)?;
            if !canonical_parent.starts_with(&root) {
                return Err(WorkspaceError::PathTraversal {
                    root,
                    path: rel_path.to_string(),
                });
            }
            break;
        }
        ancestor = parent;
    }

    Ok((root, candidate, clean_parts.join("/")))
}

/// Builds a `Gitignore` matcher collecting `.gitignore` rules from `root` through `target_dir`
/// plus `.git/info/exclude` if present.
pub(crate) fn build_gitignore_matcher(root: &Path, target_dir: &Path) -> Gitignore {
    let mut builder = GitignoreBuilder::new(root);

    let exclude = root.join(".git").join("info").join("exclude");
    if exclude.is_file() {
        let _ = builder.add(exclude);
    }

    // Collect ancestors from root down to target_dir.
    let mut dirs = Vec::new();
    let mut cur = target_dir;
    while cur.starts_with(root) {
        dirs.push(cur.to_path_buf());
        if cur == root {
            break;
        }
        match cur.parent() {
            Some(p) => cur = p,
            None => break,
        }
    }
    dirs.reverse();

    for dir in dirs {
        let gi = dir.join(".gitignore");
        if gi.is_file() {
            let _ = builder.add(gi);
        }
    }

    builder.build().unwrap_or_else(|_| Gitignore::empty())
}

pub(crate) fn list_entries(
    cwd: &Path,
    rel_dir: Option<&str>,
) -> Result<Vec<WorkspaceEntry>, WorkspaceError> {
    let (root, dir_path, _) = resolve_safe_path(cwd, rel_dir.unwrap_or(""), true)?;
    if !dir_path.is_dir() {
        return Err(WorkspaceError::InvalidInput(format!(
            "'{}' is not a directory",
            dir_path.display()
        )));
    }

    let gitignore = build_gitignore_matcher(&root, &dir_path);
    let mut entries = Vec::new();

    for item in fs::read_dir(&dir_path)? {
        let item = item?;
        let name = item.file_name().to_string_lossy().into_owned();
        if name == ".git" {
            continue;
        }

        let path = item.path();
        let meta = match fs::metadata(&path) {
            Ok(m) => m,
            Err(_) => continue,
        };
        let is_dir = meta.is_dir();
        let kind = if is_dir {
            EntryKind::Directory
        } else {
            EntryKind::File
        };
        let rel = to_rel_slash(&root, &path).unwrap_or_else(|| name.clone());
        let ignored = gitignore
            .matched_path_or_any_parents(&path, is_dir)
            .is_ignore();

        entries.push(WorkspaceEntry {
            path: rel,
            name,
            kind,
            ignored,
            size_bytes: if is_dir { None } else { Some(meta.len()) },
        });
    }

    entries.sort_by(|a, b| {
        let kind_ord = matches!(a.kind, EntryKind::File).cmp(&matches!(b.kind, EntryKind::File));
        kind_ord
            .then_with(|| a.name.to_lowercase().cmp(&b.name.to_lowercase()))
            .then_with(|| a.name.cmp(&b.name))
    });

    Ok(entries)
}

const MAX_IGNORED_WALK_ENTRIES: usize = 10_000;

pub(crate) fn list_ignored_files(
    cwd: &Path,
    query: Option<&str>,
    limit: usize,
) -> Result<Vec<WorkspaceEntry>, WorkspaceError> {
    let (root, _, _) = resolve_safe_path(cwd, "", true)?;
    let cap = if limit == 0 { 100 } else { limit.min(500) };
    let query_str = query.unwrap_or("").trim();

    // Collect `.gitignore` files while bounding traversal so giant ignored trees
    // (such as `node_modules/` or `target/`) cannot stall the UI.
    let mut gi_builder = GitignoreBuilder::new(&root);
    let exclude = root.join(".git").join("info").join("exclude");
    if exclude.is_file() {
        let _ = gi_builder.add(exclude);
    }

    let mut all_candidates = Vec::new();
    let walker = WalkBuilder::new(&root)
        .git_ignore(false)
        .git_global(false)
        .git_exclude(false)
        .ignore(false)
        .hidden(false)
        .filter_entry(|entry| entry.file_name() != ".git")
        .build();

    let mut visited = 0usize;
    for dent in walker.flatten() {
        let path = dent.path();
        if path == root {
            continue;
        }
        visited += 1;
        if visited > MAX_IGNORED_WALK_ENTRIES {
            break;
        }
        if path.file_name().is_some_and(|n| n == ".gitignore") && path.is_file() {
            let _ = gi_builder.add(path);
        }
        all_candidates.push(dent);
    }

    let gitignore = gi_builder.build().unwrap_or_else(|_| Gitignore::empty());
    let mut scored: Vec<(i32, WorkspaceEntry)> = Vec::new();

    for dent in all_candidates {
        let path = dent.path();
        let meta = match dent.metadata() {
            Ok(m) => m,
            Err(_) => continue,
        };
        if !meta.is_file() {
            continue;
        }
        if !gitignore
            .matched_path_or_any_parents(path, false)
            .is_ignore()
        {
            continue;
        }
        let Some(rel) = to_rel_slash(&root, path) else {
            continue;
        };
        let name = path
            .file_name()
            .map(|n| n.to_string_lossy().into_owned())
            .unwrap_or_else(|| rel.clone());

        let score = if query_str.is_empty() {
            0
        } else {
            match fuzzy_score(query_str, &rel, &name) {
                Some(s) => s,
                None => continue,
            }
        };

        scored.push((
            score,
            WorkspaceEntry {
                path: rel,
                name,
                kind: EntryKind::File,
                ignored: true,
                size_bytes: Some(meta.len()),
            },
        ));
    }

    if query_str.is_empty() {
        scored.sort_by(|a, b| a.1.path.cmp(&b.1.path));
    } else {
        scored.sort_by(|a, b| b.0.cmp(&a.0).then_with(|| a.1.path.cmp(&b.1.path)));
    }

    Ok(scored.into_iter().take(cap).map(|(_, e)| e).collect())
}
