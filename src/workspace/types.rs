use std::fmt;
use std::path::PathBuf;

use serde::{Deserialize, Serialize};

#[derive(Debug)]
pub enum WorkspaceError {
    PathTraversal { root: PathBuf, path: String },
    NotFound(String),
    InvalidInput(String),
    Io(std::io::Error),
    WatchError(String),
}

impl fmt::Display for WorkspaceError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::PathTraversal { root, path } => {
                write!(
                    f,
                    "path traversal rejected: '{}' escapes workspace root '{}'",
                    path,
                    root.display()
                )
            }
            Self::NotFound(msg) => write!(f, "not found: {msg}"),
            Self::InvalidInput(msg) => write!(f, "invalid input: {msg}"),
            Self::Io(err) => write!(f, "io error: {err}"),
            Self::WatchError(msg) => write!(f, "watcher error: {msg}"),
        }
    }
}

impl std::error::Error for WorkspaceError {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match self {
            Self::Io(err) => Some(err),
            _ => None,
        }
    }
}

impl From<std::io::Error> for WorkspaceError {
    fn from(err: std::io::Error) -> Self {
        Self::Io(err)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum EntryKind {
    File,
    Directory,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct WorkspaceEntry {
    pub path: String,
    pub name: String,
    pub kind: EntryKind,
    #[serde(default)]
    pub ignored: bool,
    #[serde(default)]
    pub size_bytes: Option<u64>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SearchEntriesInput {
    pub cwd: PathBuf,
    #[serde(default)]
    pub query: String,
    #[serde(default = "default_entries_limit")]
    pub limit: usize,
    #[serde(default)]
    pub kind: Option<EntryKind>,
    #[serde(default)]
    pub image_only: bool,
}

fn default_entries_limit() -> usize {
    100
}

impl Default for SearchEntriesInput {
    fn default() -> Self {
        Self {
            cwd: PathBuf::new(),
            query: String::new(),
            limit: default_entries_limit(),
            kind: None,
            image_only: false,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SearchContentsInput {
    pub cwd: PathBuf,
    #[serde(default)]
    pub query: String,
    #[serde(default = "default_contents_limit")]
    pub limit: usize,
    #[serde(default)]
    pub case_sensitive: bool,
    #[serde(default)]
    pub whole_word: bool,
    #[serde(default)]
    pub use_regex: bool,
}

fn default_contents_limit() -> usize {
    200
}

impl Default for SearchContentsInput {
    fn default() -> Self {
        Self {
            cwd: PathBuf::new(),
            query: String::new(),
            limit: default_contents_limit(),
            case_sensitive: false,
            whole_word: false,
            use_regex: false,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ContentMatch {
    pub path: String,
    pub line_number: usize,
    pub line_content: String,
    pub match_ranges: Vec<(usize, usize)>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct ContentSearchResult {
    pub matches: Vec<ContentMatch>,
    #[serde(default)]
    pub truncated: bool,
    #[serde(default)]
    pub regex_fallback_error: Option<String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum FilePreviewKind {
    Text,
    Markdown,
    Image,
    Binary,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct FileReadResult {
    pub path: String,
    pub mime_type: String,
    pub preview_kind: FilePreviewKind,
    pub size_bytes: u64,
    #[serde(default)]
    pub text: Option<String>,
    #[serde(default)]
    pub truncated: bool,
}

impl FileReadResult {
    /// Returns the detected programming/markup language identifier for syntax highlighting.
    pub fn language(&self) -> Option<&'static str> {
        crate::workspace::files::detect_language(std::path::Path::new(&self.path))
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct WorkspaceWatchEvent {
    pub cwd: PathBuf,
    pub changed_paths: Vec<String>,
}
