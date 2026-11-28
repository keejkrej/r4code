//! Persistent `ProjectStore` with CRUD, pin/archive/scratch, `t3.json` merge, and repo-key grouping.

use std::fs;
use std::path::{Path, PathBuf};
use std::sync::RwLock;
use std::sync::atomic::{AtomicU64, Ordering};

use chrono::Utc;

use crate::config::{atomic_write_json, read_json_if_exists};
use crate::projects::ProjectError;
use crate::projects::t3_file::{
    discover_tracked_folders, load_t3_file, merge_scripts, resolve_favicon_path,
};
use crate::projects::types::{
    CreateProjectInput, Project, ProjectScript, T3ProjectFile, TrackedFolder, UpdateProjectInput,
    monogram_from_title,
};

static ID_SEQ: AtomicU64 = AtomicU64::new(1);

fn next_project_id() -> String {
    let mut buf = [0u8; 6];
    let _ = getrandom::fill(&mut buf);
    let seq = ID_SEQ.fetch_add(1, Ordering::Relaxed);
    format!("proj_{}_{seq:x}", hex::encode(buf))
}

fn strip_verbatim_prefix(path: &Path) -> PathBuf {
    #[cfg(windows)]
    {
        let raw = path.to_string_lossy();
        if let Some(unc) = raw.strip_prefix(r"\\?\UNC\") {
            return PathBuf::from(format!(r"\\{unc}"));
        }
        if let Some(stripped) = raw.strip_prefix(r"\\?\") {
            return PathBuf::from(stripped);
        }
    }
    path.to_path_buf()
}

fn normalize_workspace_key(path: &str) -> String {
    let raw = path.trim();
    let without_verbatim = if let Some(unc) = raw.strip_prefix(r"\\?\UNC\") {
        format!(r"\\{unc}")
    } else if let Some(stripped) = raw.strip_prefix(r"\\?\") {
        stripped.to_string()
    } else {
        raw.to_string()
    };
    let trimmed = without_verbatim.replace('\\', "/");
    let stripped = trimmed.trim_end_matches('/');
    if cfg!(windows) {
        stripped.to_ascii_lowercase()
    } else {
        stripped.to_string()
    }
}

/// Extracts a normalized remote repository identity from `<workspace_root>/.git/config`
/// (following git worktree `gitdir:` + `commondir` indirections when present).
fn read_repository_key(workspace_root: &Path) -> Option<String> {
    let git_path = workspace_root.join(".git");
    let config_path = if git_path.is_dir() {
        git_path.join("config")
    } else if git_path.is_file() {
        let ptr = fs::read_to_string(&git_path).ok()?;
        let gitdir = ptr.trim().strip_prefix("gitdir:")?.trim();
        let resolved = if Path::new(gitdir).is_absolute() {
            PathBuf::from(gitdir)
        } else {
            workspace_root.join(gitdir)
        };
        let direct = resolved.join("config");
        if direct.is_file() {
            direct
        } else {
            let commondir_raw = fs::read_to_string(resolved.join("commondir")).ok()?;
            let commondir_str = commondir_raw.trim();
            let common = if Path::new(commondir_str).is_absolute() {
                PathBuf::from(commondir_str)
            } else {
                resolved.join(commondir_str)
            };
            common.join("config")
        }
    } else {
        return None;
    };

    let content = fs::read_to_string(config_path).ok()?;
    let mut in_origin = false;
    for raw_line in content.lines() {
        let line = raw_line.trim();
        if line.starts_with('[') && line.ends_with(']') {
            in_origin = line.eq_ignore_ascii_case("[remote \"origin\"]");
            continue;
        }
        if in_origin
            && let Some((k, v)) = line.split_once('=')
            && k.trim().eq_ignore_ascii_case("url")
        {
            return Some(normalize_remote_url(v.trim()));
        }
    }
    None
}

fn normalize_remote_url(raw: &str) -> String {
    let s = raw.trim().trim_end_matches(".git").trim_end_matches('/');
    if let Some(rest) = s
        .strip_prefix("https://")
        .or_else(|| s.strip_prefix("http://"))
        .or_else(|| s.strip_prefix("ssh://"))
    {
        let without_user = rest.split_once('@').map(|(_, rhs)| rhs).unwrap_or(rest);
        return without_user.to_ascii_lowercase();
    }
    if let Some((_, rhs)) = s.split_once('@')
        && let Some((host, path)) = rhs.split_once(':')
    {
        return format!("{}/{}", host.to_ascii_lowercase(), path.trim_start_matches('/'));
    }
    s.to_ascii_lowercase()
}

pub struct ProjectStore {
    path: Option<PathBuf>,
    projects: RwLock<Vec<Project>>,
}

impl ProjectStore {
    /// Opens or initializes a `ProjectStore` backed by an atomic JSON file.
    pub fn open(path: &Path) -> Result<Self, ProjectError> {
        let projects = read_json_if_exists::<Vec<Project>>(path)?.unwrap_or_default();
        Ok(Self {
            path: Some(path.to_path_buf()),
            projects: RwLock::new(projects),
        })
    }

    pub fn in_memory() -> Self {
        Self {
            path: None,
            projects: RwLock::new(Vec::new()),
        }
    }

    fn persist(&self, list: &[Project]) -> Result<(), ProjectError> {
        if let Some(path) = &self.path {
            atomic_write_json(path, &list)?;
        }
        Ok(())
    }

    /// Lists all non-deleted projects (pinned first, then updated_at descending).
    pub fn list(&self) -> Vec<Project> {
        let mut items: Vec<Project> = self
            .projects
            .read()
            .expect("projects lock poisoned")
            .iter()
            .filter(|p| p.deleted_at.is_none())
            .cloned()
            .collect();
        items.sort_by(|a, b| {
            b.pinned_at
                .is_some()
                .cmp(&a.pinned_at.is_some())
                .then_with(|| b.updated_at.cmp(&a.updated_at))
        });
        items
    }

    pub fn get(&self, id: &str) -> Option<Project> {
        self.projects
            .read()
            .expect("projects lock poisoned")
            .iter()
            .find(|p| p.id == id && p.deleted_at.is_none())
            .cloned()
    }

    pub fn find_by_workspace_root(&self, root: &str) -> Option<Project> {
        let key = normalize_workspace_key(root);
        self.projects
            .read()
            .expect("projects lock poisoned")
            .iter()
            .find(|p| p.deleted_at.is_none() && normalize_workspace_key(&p.workspace_root) == key)
            .cloned()
    }

    pub fn create(&self, input: CreateProjectInput) -> Result<Project, ProjectError> {
        let trimmed_root = input.workspace_root.trim();
        if trimmed_root.is_empty() {
            return Err(ProjectError::Invalid(
                "workspace_root cannot be empty".to_string(),
            ));
        }
        let root_path = PathBuf::from(trimmed_root);
        if !root_path.exists() {
            if input.create_if_missing {
                fs::create_dir_all(&root_path)?;
            } else {
                return Err(ProjectError::Invalid(format!(
                    "workspace directory does not exist: {}",
                    root_path.display()
                )));
            }
        }
        let canonical =
            strip_verbatim_prefix(&fs::canonicalize(&root_path).unwrap_or(root_path));
        let workspace_root = canonical.to_string_lossy().to_string();
        let workspace_key = normalize_workspace_key(&workspace_root);

        let title = input
            .title
            .as_deref()
            .map(str::trim)
            .filter(|t| !t.is_empty())
            .map(str::to_string)
            .unwrap_or_else(|| {
                canonical
                    .file_name()
                    .and_then(|n| n.to_str())
                    .filter(|s| !s.is_empty())
                    .unwrap_or("Project")
                    .to_string()
            });

        let t3_file = load_t3_file(&canonical)?;
        let ignore = t3_file
            .as_ref()
            .map(|f| f.ignore_repositories.as_slice())
            .unwrap_or(&[]);
        let tracked_folders = discover_tracked_folders(&canonical, ignore);
        let favicon_path = resolve_favicon_path(&canonical, t3_file.as_ref());
        let repository_key = read_repository_key(&canonical);
        let default_thread_env_mode = input
            .default_thread_env_mode
            .or_else(|| t3_file.as_ref().and_then(|f| f.default_thread_env_mode));

        let now = Utc::now();
        let project = Project {
            id: next_project_id(),
            title: title.clone(),
            workspace_root,
            repository_key,
            favicon_path,
            project_icon: Some(monogram_from_title(&title)),
            default_model_selection: input.default_model_selection,
            default_thread_env_mode,
            auto_pull: false,
            scripts: input.scripts,
            tracked_folders,
            is_scratch: false,
            pinned_at: None,
            archived_at: None,
            created_at: now,
            updated_at: now,
            deleted_at: None,
        };

        let mut guard = self.projects.write().expect("projects lock poisoned");
        if guard
            .iter()
            .any(|p| p.deleted_at.is_none() && normalize_workspace_key(&p.workspace_root) == workspace_key)
        {
            return Err(ProjectError::AlreadyExists(project.workspace_root));
        }
        let mut next = guard.clone();
        next.push(project.clone());
        self.persist(&next)?;
        *guard = next;
        Ok(project)
    }

    pub fn update(&self, id: &str, input: UpdateProjectInput) -> Result<Project, ProjectError> {
        let mut guard = self.projects.write().expect("projects lock poisoned");
        let mut next = guard.clone();
        let Some(project) = next
            .iter_mut()
            .find(|p| p.id == id && p.deleted_at.is_none())
        else {
            return Err(ProjectError::NotFound(id.to_string()));
        };

        let now = Utc::now();
        if let Some(title) = input.title {
            let trimmed = title.trim();
            if trimmed.is_empty() {
                return Err(ProjectError::Invalid("project title cannot be empty".into()));
            }
            project.title = trimmed.to_string();
        }
        if let Some(root) = input.workspace_root {
            let trimmed = root.trim();
            if trimmed.is_empty() {
                return Err(ProjectError::Invalid(
                    "workspace_root cannot be empty".into(),
                ));
            }
            project.workspace_root = trimmed.to_string();
        }
        if let Some(model) = input.default_model_selection {
            project.default_model_selection = model;
        }
        if let Some(mode) = input.default_thread_env_mode {
            project.default_thread_env_mode = mode;
        }
        if let Some(auto_pull) = input.auto_pull {
            project.auto_pull = auto_pull;
        }
        if let Some(icon) = input.project_icon {
            project.project_icon = icon;
        }
        if let Some(favicon) = input.favicon_path {
            project.favicon_path = favicon;
        }
        if let Some(scripts) = input.scripts {
            project.scripts = scripts;
        }
        if let Some(folders) = input.tracked_folders {
            project.tracked_folders = folders;
        }
        if let Some(pinned) = input.pinned {
            project.pinned_at = if pinned { Some(now) } else { None };
        }
        if let Some(archived) = input.archived {
            project.archived_at = if archived { Some(now) } else { None };
        }
        project.updated_at = now;

        let updated = project.clone();
        self.persist(&next)?;
        *guard = next;
        Ok(updated)
    }

    pub fn delete(&self, id: &str) -> Result<(), ProjectError> {
        let mut guard = self.projects.write().expect("projects lock poisoned");
        let mut next = guard.clone();
        let Some(project) = next
            .iter_mut()
            .find(|p| p.id == id && p.deleted_at.is_none())
        else {
            return Err(ProjectError::NotFound(id.to_string()));
        };
        let now = Utc::now();
        project.deleted_at = Some(now);
        project.updated_at = now;
        self.persist(&next)?;
        *guard = next;
        Ok(())
    }

    /// Ensures the hidden/built-in scratch project exists for "Start without a project" threads.
    pub fn ensure_scratch(&self, scratch_root: &Path) -> Result<Project, ProjectError> {
        fs::create_dir_all(scratch_root)?;
        let canonical = strip_verbatim_prefix(
            &fs::canonicalize(scratch_root).unwrap_or_else(|_| scratch_root.to_path_buf()),
        );
        let workspace_root = canonical.to_string_lossy().to_string();

        let mut guard = self.projects.write().expect("projects lock poisoned");
        if let Some(existing) = guard
            .iter()
            .find(|p| p.is_scratch && p.deleted_at.is_none())
            .cloned()
        {
            return Ok(existing);
        }

        let now = Utc::now();
        let scratch = Project {
            id: "proj_scratch".to_string(),
            title: "No project".to_string(),
            workspace_root,
            repository_key: None,
            favicon_path: None,
            project_icon: None,
            default_model_selection: None,
            default_thread_env_mode: Some(crate::projects::ThreadEnvMode::Local),
            auto_pull: false,
            scripts: Vec::new(),
            tracked_folders: Vec::new(),
            is_scratch: true,
            pinned_at: None,
            archived_at: None,
            created_at: now,
            updated_at: now,
            deleted_at: None,
        };
        let mut next = guard.clone();
        next.push(scratch.clone());
        self.persist(&next)?;
        *guard = next;
        Ok(scratch)
    }

    pub fn load_t3_file(workspace_root: &Path) -> Result<Option<T3ProjectFile>, ProjectError> {
        load_t3_file(workspace_root)
    }

    /// Merges persisted project scripts with checked-in `<workspace_root>/t3.json` scripts.
    pub fn effective_scripts(&self, project_id: &str) -> Vec<ProjectScript> {
        let Some(project) = self.get(project_id) else {
            return Vec::new();
        };
        let file_scripts = load_t3_file(Path::new(&project.workspace_root))
            .ok()
            .flatten()
            .map(|f| f.scripts)
            .unwrap_or_default();
        merge_scripts(&project.scripts, &file_scripts)
    }

    pub fn discover_tracked_folders(workspace_root: &Path, ignore: &[String]) -> Vec<TrackedFolder> {
        discover_tracked_folders(workspace_root, ignore)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::projects::types::{ProjectIcon, ProjectScriptIcon, ThreadEnvMode};
    use tempfile::TempDir;

    #[test]
    fn project_store_crud_pin_archive_scratch_and_effective_scripts() {
        let state_dir = TempDir::new().unwrap();
        let repo_dir = TempDir::new().unwrap();
        let scratch_dir = TempDir::new().unwrap();

        // Add git origin and t3.json
        fs::create_dir_all(repo_dir.path().join(".git")).unwrap();
        fs::write(
            repo_dir.path().join(".git/config"),
            "[remote \"origin\"]\n\turl = git@github.com:Example/R4Code.git\n",
        )
        .unwrap();
        fs::write(
            repo_dir.path().join("t3.json"),
            r#"{"defaultThreadEnvMode":"worktree","scripts":[{"name":"Test","command":"cargo test","icon":"test"}]}"#,
        )
        .unwrap();

        let store_path = state_dir.path().join("projects.json");
        let store = ProjectStore::open(&store_path).unwrap();

        let created = store
            .create(CreateProjectInput {
                title: Some("R4Code".into()),
                workspace_root: repo_dir.path().to_string_lossy().to_string(),
                scripts: vec![ProjectScript {
                    id: "build".into(),
                    name: "Build".into(),
                    command: "cargo build".into(),
                    icon: ProjectScriptIcon::Build,
                    run_on_worktree_create: false,
                    run_on_settle: false,
                    stop_on_settle: false,
                    r#async: true,
                    preview_url: None,
                    auto_open_preview: false,
                }],
                ..Default::default()
            })
            .unwrap();

        assert_eq!(created.title, "R4Code");
        assert_eq!(
            created.repository_key.as_deref(),
            Some("github.com/Example/R4Code")
        );
        assert_eq!(created.default_thread_env_mode, Some(ThreadEnvMode::Worktree));

        let scripts = store.effective_scripts(&created.id);
        assert_eq!(scripts.len(), 2);
        assert_eq!(scripts[0].id, "build");
        assert_eq!(scripts[1].id, "test");

        let updated = store
            .update(
                &created.id,
                UpdateProjectInput {
                    pinned: Some(true),
                    archived: Some(false),
                    project_icon: Some(Some(ProjectIcon::Emoji { emoji: "🦀".into() })),
                    ..Default::default()
                },
            )
            .unwrap();
        assert!(updated.pinned_at.is_some());

        let scratch = store.ensure_scratch(scratch_dir.path()).unwrap();
        assert!(scratch.is_scratch);
        // Idempotent ensure_scratch
        let scratch2 = store.ensure_scratch(scratch_dir.path()).unwrap();
        assert_eq!(scratch.id, scratch2.id);

        // Reload from disk
        let reopened = ProjectStore::open(&store_path).unwrap();
        assert_eq!(reopened.list().len(), 2);
        assert!(reopened.find_by_workspace_root(&created.workspace_root).is_some());

        reopened.delete(&created.id).unwrap();
        assert!(reopened.get(&created.id).is_none());
        assert_eq!(reopened.list().len(), 1);
    }

    #[test]
    fn project_store_strips_verbatim_prefix_and_reads_worktree_commondir() {
        let root = TempDir::new().unwrap();
        let main_git = root.path().join("main-repo/.git");
        let wt_gitdir = main_git.join("worktrees/feat-x");
        let wt_dir = root.path().join("wt-feat-x");
        fs::create_dir_all(&wt_gitdir).unwrap();
        fs::create_dir_all(&wt_dir).unwrap();

        fs::write(
            main_git.join("config"),
            "[remote \"origin\"]\n\turl = https://github.com/Example/WorktreeRepo.git\n",
        )
        .unwrap();
        fs::write(wt_gitdir.join("commondir"), "../..\n").unwrap();
        fs::write(
            wt_dir.join(".git"),
            format!("gitdir: {}\n", wt_gitdir.display()),
        )
        .unwrap();

        let store = ProjectStore::in_memory();
        let raw_wt = wt_dir.to_string_lossy().to_string();
        let created = store
            .create(CreateProjectInput {
                workspace_root: raw_wt.clone(),
                ..Default::default()
            })
            .unwrap();

        assert!(
            !created.workspace_root.starts_with(r"\\?\"),
            "workspace_root must not carry Windows verbatim prefix: {}",
            created.workspace_root
        );
        assert!(
            store.find_by_workspace_root(&raw_wt).is_some(),
            "raw path lookup must find created project"
        );
        assert_eq!(
            created.repository_key.as_deref(),
            Some("github.com/example/worktreerepo")
        );
    }
}
