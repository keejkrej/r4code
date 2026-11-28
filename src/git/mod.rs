//! Git/VCS operations, diffs, branches, worktrees, checkpoints, and PR status.

pub mod checkpoint;
pub mod diff;
pub mod pr;
pub mod runner;
pub mod service;
pub mod types;
pub mod watcher;

pub use checkpoint::CheckpointStore;
pub use diff::parse_unified_diff;
pub use pr::PrService;
pub use service::GitService;
pub use types::*;
pub use watcher::VcsStatusWatcher;

#[cfg(test)]
mod tests;
