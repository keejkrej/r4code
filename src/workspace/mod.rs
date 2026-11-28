//! Workspace filesystem tree, search, preview, attachments, and file watcher.

pub mod attachments;
pub mod files;
pub mod search;
pub mod tree;
pub mod types;
pub mod watcher;

use std::path::Path;

pub use attachments::AttachmentStore;
pub use files::{DEFAULT_MAX_READ_BYTES, detect_language, detect_mime};
pub use search::fuzzy_score;
pub use types::*;
pub use watcher::WorkspaceWatcher;

/// Safe, path-traversal-hardened workspace filesystem facade.
pub struct WorkspaceFs;

impl WorkspaceFs {
    pub fn list_entries(
        cwd: &Path,
        rel_dir: Option<&str>,
    ) -> Result<Vec<WorkspaceEntry>, WorkspaceError> {
        tree::list_entries(cwd, rel_dir)
    }

    pub fn list_ignored_files(
        cwd: &Path,
        query: Option<&str>,
        limit: usize,
    ) -> Result<Vec<WorkspaceEntry>, WorkspaceError> {
        tree::list_ignored_files(cwd, query, limit)
    }

    pub fn search_entries(
        input: &SearchEntriesInput,
    ) -> Result<(Vec<WorkspaceEntry>, bool), WorkspaceError> {
        search::search_entries(input)
    }

    pub fn search_contents(
        input: &SearchContentsInput,
    ) -> Result<ContentSearchResult, WorkspaceError> {
        search::search_contents(input, &[], &[])
    }

    pub fn search_contents_with_globs(
        input: &SearchContentsInput,
        include_globs: &[String],
        exclude_globs: &[String],
    ) -> Result<ContentSearchResult, WorkspaceError> {
        search::search_contents(input, include_globs, exclude_globs)
    }

    pub fn read_file(
        cwd: &Path,
        rel_path: &str,
        max_bytes: usize,
    ) -> Result<FileReadResult, WorkspaceError> {
        files::read_file(cwd, rel_path, max_bytes)
    }

    pub fn write_file(cwd: &Path, rel_path: &str, contents: &str) -> Result<(), WorkspaceError> {
        files::write_file(cwd, rel_path, contents)
    }

    pub fn detect_mime(path: &Path, header: &[u8]) -> (String, FilePreviewKind) {
        files::detect_mime(path, header)
    }

    pub fn detect_language(path: &Path) -> Option<&'static str> {
        files::detect_language(path)
    }
}

#[cfg(test)]
mod tests;
