//! Project, script, tracked-folder, icon, and `t3.json` data models.

use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};

use crate::orchestration::types::ModelSelection;

fn default_true() -> bool {
    true
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, Default)]
#[serde(rename_all = "kebab-case")]
pub enum ProjectScriptIcon {
    #[default]
    Play,
    Test,
    Lint,
    Configure,
    Build,
    Debug,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ProjectScript {
    pub id: String,
    pub name: String,
    pub command: String,
    #[serde(default)]
    pub icon: ProjectScriptIcon,
    #[serde(default)]
    pub run_on_worktree_create: bool,
    #[serde(default)]
    pub run_on_settle: bool,
    #[serde(default)]
    pub stop_on_settle: bool,
    #[serde(default = "default_true")]
    pub r#async: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub preview_url: Option<String>,
    #[serde(default)]
    pub auto_open_preview: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TrackedFolder {
    pub path: String,
    pub name: String,
    #[serde(default)]
    pub discovered: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "camelCase")]
pub enum ProjectIcon {
    Lucide { name: String, color: String },
    Emoji { emoji: String },
    Monogram { text: String, color: String },
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, Default)]
#[serde(rename_all = "kebab-case")]
pub enum ThreadEnvMode {
    #[default]
    Local,
    Worktree,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, Default)]
#[serde(rename_all = "kebab-case")]
pub enum WorktreeSubmodules {
    #[default]
    Recursive,
    TopLevel,
    None,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct WorktreeLayoutConfig {
    pub create: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub remove: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Project {
    pub id: String,
    pub title: String,
    pub workspace_root: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub repository_key: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub favicon_path: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub project_icon: Option<ProjectIcon>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub default_model_selection: Option<ModelSelection>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub default_thread_env_mode: Option<ThreadEnvMode>,
    #[serde(default)]
    pub auto_pull: bool,
    #[serde(default)]
    pub scripts: Vec<ProjectScript>,
    #[serde(default)]
    pub tracked_folders: Vec<TrackedFolder>,
    #[serde(default)]
    pub is_scratch: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub pinned_at: Option<DateTime<Utc>>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub archived_at: Option<DateTime<Utc>>,
    pub created_at: DateTime<Utc>,
    pub updated_at: DateTime<Utc>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub deleted_at: Option<DateTime<Utc>>,
}

/// Raw script entry inside checked-in `t3.json` (`id` is optional and derived from `name`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct T3ProjectFileScript {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub id: Option<String>,
    pub name: String,
    pub command: String,
    #[serde(default)]
    pub icon: ProjectScriptIcon,
    #[serde(default)]
    pub run_on_worktree_create: bool,
    #[serde(default)]
    pub run_on_settle: bool,
    #[serde(default)]
    pub stop_on_settle: bool,
    #[serde(default = "default_true")]
    pub r#async: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub preview_url: Option<String>,
    #[serde(default)]
    pub auto_open_preview: bool,
}

impl T3ProjectFileScript {
    pub fn into_project_script(self) -> ProjectScript {
        let name = self.name.trim().to_string();
        let command = self.command.trim().to_string();
        let id = self
            .id
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(str::to_string)
            .unwrap_or_else(|| script_id_from_name(&name));
        let preview_url = self
            .preview_url
            .map(|u| u.trim().to_string())
            .filter(|u| !u.is_empty());
        ProjectScript {
            id,
            name,
            command,
            icon: self.icon,
            run_on_worktree_create: self.run_on_worktree_create,
            run_on_settle: self.run_on_settle,
            stop_on_settle: self.stop_on_settle,
            r#async: self.r#async,
            preview_url,
            auto_open_preview: self.auto_open_preview,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct T3ProjectFile {
    #[serde(rename = "$schema", default, skip_serializing_if = "Option::is_none")]
    pub schema: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub icon_path: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub default_thread_env_mode: Option<ThreadEnvMode>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub worktree_submodules: Option<WorktreeSubmodules>,
    #[serde(default)]
    pub ignore_repositories: Vec<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub worktree_layout: Option<WorktreeLayoutConfig>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub worktree_sparse_patterns_path: Option<String>,
    #[serde(default)]
    pub scripts: Vec<ProjectScript>,
}

#[derive(Debug, Clone, Default)]
pub struct CreateProjectInput {
    pub title: Option<String>,
    pub workspace_root: String,
    pub create_if_missing: bool,
    pub default_model_selection: Option<ModelSelection>,
    pub default_thread_env_mode: Option<ThreadEnvMode>,
    pub scripts: Vec<ProjectScript>,
}

#[derive(Debug, Clone, Default)]
pub struct UpdateProjectInput {
    pub title: Option<String>,
    pub workspace_root: Option<String>,
    pub default_model_selection: Option<Option<ModelSelection>>,
    pub default_thread_env_mode: Option<Option<ThreadEnvMode>>,
    pub auto_pull: Option<bool>,
    pub project_icon: Option<Option<ProjectIcon>>,
    pub favicon_path: Option<Option<String>>,
    pub scripts: Option<Vec<ProjectScript>>,
    pub tracked_folders: Option<Vec<TrackedFolder>>,
    pub pinned: Option<bool>,
    pub archived: Option<bool>,
}

/// Derives a URL/keybinding-safe lowercase slug (`^[a-z0-9][a-z0-9-]*$`, max 24 chars) from a script name.
pub fn script_id_from_name(name: &str) -> String {
    let mut slug = String::new();
    let mut last_dash = false;
    for ch in name.chars() {
        if ch.is_ascii_alphanumeric() {
            slug.push(ch.to_ascii_lowercase());
            last_dash = false;
        } else if !slug.is_empty() && !last_dash {
            slug.push('-');
            last_dash = true;
        }
        if slug.len() >= 24 {
            break;
        }
    }
    while slug.ends_with('-') {
        slug.pop();
    }
    if slug.is_empty() {
        "script".to_string()
    } else {
        slug
    }
}

const MONOGRAM_PALETTE: [&str; 8] = [
    "#346bf1", "#10b981", "#8b5cf6", "#f59e0b", "#ec4899", "#06b6d4", "#ef4444", "#6366f1",
];

/// Generates a deterministic 1-2 character monogram icon for a project title.
pub fn monogram_from_title(title: &str) -> ProjectIcon {
    let words: Vec<&str> = title
        .split(|c: char| c.is_whitespace() || matches!(c, '-' | '_' | '/' | '.'))
        .filter(|w| !w.is_empty())
        .collect();
    let text = if words.len() >= 2 {
        let a = words[0].chars().next().unwrap_or('P');
        let b = words[1].chars().next().unwrap_or('R');
        format!("{}{}", a.to_uppercase(), b.to_uppercase())
    } else {
        let mut chars = title.trim().chars();
        let a = chars.next().unwrap_or('P');
        match chars.next() {
            Some(b) => format!("{}{}", a.to_uppercase(), b.to_uppercase()),
            None => a.to_uppercase().to_string(),
        }
    };
    let hash = title
        .bytes()
        .fold(0usize, |acc, b| acc.wrapping_mul(31).wrapping_add(b as usize));
    let color = MONOGRAM_PALETTE[hash % MONOGRAM_PALETTE.len()].to_string();
    ProjectIcon::Monogram { text, color }
}
