//! Checked-in `t3.json` loader, favicon resolution, script merging, and nested-repo discovery.

use std::collections::HashSet;
use std::fs;
use std::path::{Component, Path};

use serde::Deserialize;

use crate::projects::ProjectError;
use crate::projects::types::{
    ProjectScript, T3ProjectFile, T3ProjectFileScript, ThreadEnvMode, TrackedFolder,
    WorktreeLayoutConfig, WorktreeSubmodules,
};

pub const T3_PROJECT_FILE_NAME: &str = "t3.json";
const MAX_T3_FILE_SCRIPTS: usize = 50;

const BUILT_IN_ICON_CANDIDATES: [&str; 9] = [
    "favicon.svg",
    "favicon.png",
    "favicon.ico",
    "public/favicon.svg",
    "public/favicon.png",
    "public/favicon.ico",
    "assets/icon.svg",
    "assets/logo.svg",
    "app/favicon.ico",
];

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
struct RawT3ProjectFile {
    #[serde(rename = "$schema", default)]
    schema: Option<String>,
    #[serde(default)]
    icon_path: Option<String>,
    #[serde(default)]
    default_thread_env_mode: Option<ThreadEnvMode>,
    #[serde(default)]
    worktree_submodules: Option<WorktreeSubmodules>,
    #[serde(default)]
    ignore_repositories: Vec<String>,
    #[serde(default)]
    worktree_layout: Option<WorktreeLayoutConfig>,
    #[serde(default)]
    worktree_sparse_patterns_path: Option<String>,
    #[serde(default)]
    scripts: Vec<T3ProjectFileScript>,
}

/// Parses raw `t3.json` text strictly (rejecting empty script names/commands or > 50 scripts).
pub fn parse_t3_file_strict(raw_json: &str) -> Result<T3ProjectFile, ProjectError> {
    let raw: RawT3ProjectFile = serde_json::from_str(raw_json)?;
    if raw.scripts.len() > MAX_T3_FILE_SCRIPTS {
        return Err(ProjectError::Invalid(format!(
            "t3.json defines {} scripts (max {MAX_T3_FILE_SCRIPTS})",
            raw.scripts.len()
        )));
    }

    let mut seen_ids = HashSet::new();
    let mut scripts = Vec::with_capacity(raw.scripts.len());
    for entry in raw.scripts {
        if entry.name.trim().is_empty() || entry.command.trim().is_empty() {
            return Err(ProjectError::Invalid(
                "t3.json script name and command must be non-empty".to_string(),
            ));
        }
        let mut script = entry.into_project_script();
        let base_id = script.id.clone();
        let mut suffix = 2usize;
        while !seen_ids.insert(script.id.clone()) {
            let candidate = format!("{base_id}-{suffix}");
            script.id = candidate.chars().take(24).collect();
            suffix += 1;
        }
        scripts.push(script);
    }

    let worktree_layout = match raw.worktree_layout {
        Some(layout) => {
            let create = layout.create.trim().to_string();
            if create.is_empty() {
                return Err(ProjectError::Invalid(
                    "t3.json worktreeLayout.create must be non-empty".to_string(),
                ));
            }
            let remove = layout
                .remove
                .map(|r| r.trim().to_string())
                .filter(|r| !r.is_empty());
            Some(WorktreeLayoutConfig { create, remove })
        }
        None => None,
    };

    Ok(T3ProjectFile {
        schema: raw.schema,
        icon_path: raw
            .icon_path
            .map(|p| p.trim().to_string())
            .filter(|p| !p.is_empty()),
        default_thread_env_mode: raw.default_thread_env_mode,
        worktree_submodules: raw.worktree_submodules,
        ignore_repositories: raw
            .ignore_repositories
            .into_iter()
            .map(|p| normalize_rel_path(&p))
            .filter(|p| !p.is_empty())
            .collect(),
        worktree_layout,
        worktree_sparse_patterns_path: raw
            .worktree_sparse_patterns_path
            .map(|p| p.trim().to_string())
            .filter(|p| !p.is_empty()),
        scripts,
    })
}

/// Reads `<workspace_root>/t3.json` if present; invalid JSON returns `Ok(None)` so broken files never block opening a project.
pub fn load_t3_file(workspace_root: &Path) -> Result<Option<T3ProjectFile>, ProjectError> {
    let path = workspace_root.join(T3_PROJECT_FILE_NAME);
    let content = match fs::read_to_string(&path) {
        Ok(text) => text,
        Err(err) if err.kind() == std::io::ErrorKind::NotFound => return Ok(None),
        Err(err) => return Err(ProjectError::Io(err)),
    };
    match parse_t3_file_strict(&content) {
        Ok(parsed) => Ok(Some(parsed)),
        Err(err) => {
            eprintln!(
                "r4code: ignoring invalid {} ({err})",
                path.display()
            );
            Ok(None)
        }
    }
}

/// Merges stored project scripts with checked-in `t3.json` scripts (stored entries win on matching id).
pub fn merge_scripts(
    stored: &[ProjectScript],
    file_scripts: &[ProjectScript],
) -> Vec<ProjectScript> {
    let mut merged = Vec::with_capacity(stored.len() + file_scripts.len());
    let mut seen_ids = HashSet::new();
    for script in stored {
        if seen_ids.insert(script.id.clone()) {
            merged.push(script.clone());
        }
    }
    for script in file_scripts {
        if seen_ids.insert(script.id.clone()) {
            merged.push(script.clone());
        }
    }
    merged
}

/// Safely resolves a workspace-relative favicon/icon path, preferring `t3.json`'s `iconPath`.
pub fn resolve_favicon_path(
    workspace_root: &Path,
    t3_file: Option<&T3ProjectFile>,
) -> Option<String> {
    if let Some(rel) = t3_file.and_then(|f| f.icon_path.as_deref())
        && let Some(resolved) = safe_join_existing_file(workspace_root, rel)
    {
        return Some(resolved);
    }
    for candidate in BUILT_IN_ICON_CANDIDATES {
        if let Some(resolved) = safe_join_existing_file(workspace_root, candidate) {
            return Some(resolved);
        }
    }
    None
}

fn safe_join_existing_file(root: &Path, rel: &str) -> Option<String> {
    let rel_path = Path::new(rel);
    if rel_path.is_absolute() {
        return None;
    }
    for comp in rel_path.components() {
        if matches!(comp, Component::ParentDir | Component::RootDir | Component::Prefix(_)) {
            return None;
        }
    }
    let full = root.join(rel_path);
    if full.is_file() {
        Some(full.to_string_lossy().to_string())
    } else {
        None
    }
}

fn normalize_rel_path(raw: &str) -> String {
    raw.trim()
        .replace('\\', "/")
        .trim_start_matches("./")
        .trim_matches('/')
        .to_string()
}

/// Auto-discovers nested git repositories inside `workspace_root` up to depth 2.
pub fn discover_tracked_folders(workspace_root: &Path, ignore: &[String]) -> Vec<TrackedFolder> {
    let ignored: HashSet<String> = ignore.iter().map(|s| normalize_rel_path(s)).collect();
    let mut found = Vec::new();
    scan_nested_repos(workspace_root, workspace_root, 0, 2, &ignored, &mut found);
    found.sort_by(|a, b| a.path.cmp(&b.path));
    found
}

fn scan_nested_repos(
    root: &Path,
    current: &Path,
    depth: usize,
    max_depth: usize,
    ignored: &HashSet<String>,
    out: &mut Vec<TrackedFolder>,
) {
    if depth >= max_depth {
        return;
    }
    let Ok(entries) = fs::read_dir(current) else {
        return;
    };
    for entry in entries.flatten() {
        let path = entry.path();
        let Ok(ft) = entry.file_type() else {
            continue;
        };
        if !ft.is_dir() {
            continue;
        }
        let name = entry.file_name().to_string_lossy().to_string();
        if matches!(
            name.as_str(),
            ".git" | "node_modules" | "target" | "dist" | ".venv" | "__pycache__"
        ) || name.starts_with('.')
        {
            continue;
        }
        let rel = match path.strip_prefix(root) {
            Ok(p) => normalize_rel_path(&p.to_string_lossy()),
            Err(_) => continue,
        };
        if ignored.contains(&rel) {
            continue;
        }
        if path.join(".git").exists() {
            out.push(TrackedFolder {
                path: rel,
                name,
                discovered: true,
            });
            // Don't recurse inside a discovered git repository.
            continue;
        }
        scan_nested_repos(root, &path, depth + 1, max_depth, ignored, out);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::projects::types::ProjectScriptIcon;
    use tempfile::TempDir;

    #[test]
    fn parses_t3_json_with_scripts_and_worktree_settings() {
        let dir = TempDir::new().unwrap();
        let json = r#"{
            "$schema": "https://t3.codes/schema/t3.json",
            "iconPath": "assets/logo.svg",
            "defaultThreadEnvMode": "worktree",
            "worktreeSubmodules": "top-level",
            "ignoreRepositories": ["vendor/big"],
            "worktreeLayout": {
                "create": "scripts/setup-wt.sh",
                "remove": "scripts/teardown-wt.sh"
            },
            "worktreeSparsePatternsPath": ".t3/sparse-checkout",
            "scripts": [
                {
                    "name": "Dev Server",
                    "command": "pnpm dev",
                    "icon": "play",
                    "runOnWorktreeCreate": true,
                    "stopOnSettle": true,
                    "previewUrl": "http://localhost:3000",
                    "autoOpenPreview": true
                },
                {
                    "name": "Clean Build",
                    "command": "rm -rf dist",
                    "icon": "build",
                    "runOnSettle": true,
                    "async": false
                }
            ]
        }"#;
        fs::write(dir.path().join("t3.json"), json).unwrap();
        fs::create_dir_all(dir.path().join("assets")).unwrap();
        fs::write(dir.path().join("assets/logo.svg"), "<svg/>").unwrap();

        let loaded = load_t3_file(dir.path()).unwrap().expect("t3.json loaded");
        assert_eq!(loaded.default_thread_env_mode, Some(ThreadEnvMode::Worktree));
        assert_eq!(loaded.worktree_submodules, Some(WorktreeSubmodules::TopLevel));
        assert_eq!(loaded.ignore_repositories, vec!["vendor/big"]);
        assert_eq!(
            loaded.worktree_sparse_patterns_path.as_deref(),
            Some(".t3/sparse-checkout")
        );
        assert_eq!(loaded.scripts.len(), 2);
        assert_eq!(loaded.scripts[0].id, "dev-server");
        assert!(loaded.scripts[0].r#async);
        assert_eq!(loaded.scripts[1].icon, ProjectScriptIcon::Build);
        assert!(!loaded.scripts[1].r#async);

        let fav = resolve_favicon_path(dir.path(), Some(&loaded)).unwrap();
        assert!(fav.ends_with("logo.svg"));
    }

    #[test]
    fn invalid_t3_json_degrades_gracefully() {
        let dir = TempDir::new().unwrap();
        fs::write(dir.path().join("t3.json"), "{ invalid json").unwrap();
        assert_eq!(load_t3_file(dir.path()).unwrap(), None);
        assert!(parse_t3_file_strict("{ invalid json").is_err());
    }

    #[test]
    fn discovers_nested_git_repos_respecting_ignore() {
        let dir = TempDir::new().unwrap();
        fs::create_dir_all(dir.path().join("services/api/.git")).unwrap();
        fs::create_dir_all(dir.path().join("vendor/big/.git")).unwrap();
        fs::create_dir_all(dir.path().join("node_modules/pkg/.git")).unwrap();

        let repos = discover_tracked_folders(dir.path(), &["vendor/big".into()]);
        assert_eq!(repos.len(), 1);
        assert_eq!(repos[0].path, "services/api");
        assert_eq!(repos[0].name, "api");
        assert!(repos[0].discovered);
    }
}
