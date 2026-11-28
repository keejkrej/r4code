//! Project catalog, `t3.json` configuration, worktree lifecycle, project scripts, and editor launchers.

pub mod editor;
pub mod scripts;
pub mod store;
pub mod t3_file;
pub mod types;

use std::fmt;

pub use editor::{EditorKind, detect_installed_editors, open_in_editor};
pub use scripts::{ScriptRunHandle, ScriptRunner, ScriptStatus, run_project_script};
pub use store::ProjectStore;
pub use t3_file::{
    T3_PROJECT_FILE_NAME, discover_tracked_folders, load_t3_file, merge_scripts,
    parse_t3_file_strict, resolve_favicon_path,
};
pub use types::{
    CreateProjectInput, Project, ProjectIcon, ProjectScript, ProjectScriptIcon, T3ProjectFile,
    T3ProjectFileScript, ThreadEnvMode, TrackedFolder, UpdateProjectInput, WorktreeLayoutConfig,
    WorktreeSubmodules, monogram_from_title, script_id_from_name,
};

#[derive(Debug)]
pub enum ProjectError {
    Io(std::io::Error),
    Json(serde_json::Error),
    NotFound(String),
    AlreadyExists(String),
    Invalid(String),
    EditorUnavailable(String),
    ScriptFailed(String),
}

impl fmt::Display for ProjectError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Io(err) => write!(f, "project I/O error: {err}"),
            Self::Json(err) => write!(f, "project JSON error: {err}"),
            Self::NotFound(id) => write!(f, "project not found: {id}"),
            Self::AlreadyExists(msg) => write!(f, "project already exists: {msg}"),
            Self::Invalid(msg) => write!(f, "invalid project configuration: {msg}"),
            Self::EditorUnavailable(msg) => write!(f, "editor unavailable: {msg}"),
            Self::ScriptFailed(msg) => write!(f, "project script failed: {msg}"),
        }
    }
}

impl std::error::Error for ProjectError {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match self {
            Self::Io(err) => Some(err),
            Self::Json(err) => Some(err),
            _ => None,
        }
    }
}

impl From<std::io::Error> for ProjectError {
    fn from(value: std::io::Error) -> Self {
        Self::Io(value)
    }
}

impl From<serde_json::Error> for ProjectError {
    fn from(value: serde_json::Error) -> Self {
        Self::Json(value)
    }
}

impl From<crate::config::ConfigError> for ProjectError {
    fn from(value: crate::config::ConfigError) -> Self {
        match value {
            crate::config::ConfigError::Io(e) => Self::Io(e),
            crate::config::ConfigError::Json(e) => Self::Json(e),
            crate::config::ConfigError::Invalid(m) => Self::Invalid(m),
        }
    }
}
