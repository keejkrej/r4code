use std::fs;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};

use crate::git::runner::{run_git, run_git_with_env};
use crate::git::service::{has_head_commit, resolve_repo_root};
use crate::git::types::GitError;

static TMP_INDEX_COUNTER: AtomicU64 = AtomicU64::new(1);

struct TempIndexGuard {
    dir: PathBuf,
    index_path: PathBuf,
}

impl TempIndexGuard {
    fn new() -> Result<Self, GitError> {
        let seq = TMP_INDEX_COUNTER.fetch_add(1, Ordering::Relaxed);
        let dir = std::env::temp_dir().join(format!(
            "r4code-ckpt-{}-{seq}",
            std::process::id()
        ));
        fs::create_dir_all(&dir)?;
        // Intentionally do NOT create the index file itself so git initializes a fresh valid index.
        let index_path = dir.join("index");
        Ok(Self { dir, index_path })
    }
}

impl Drop for TempIndexGuard {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.dir);
    }
}

/// Git-ref-backed checkpoints under `refs/t3code/checkpoints/<thread>/<turn>`.
pub struct CheckpointStore;

impl CheckpointStore {
    /// Builds a valid git ref name `refs/t3code/checkpoints/<thread>/<turn>`.
    pub fn ref_name(thread_id: &str, turn: u64) -> String {
        let safe_thread: String = thread_id
            .chars()
            .map(|c| {
                if c.is_ascii_alphanumeric() || matches!(c, '-' | '_' | '.') {
                    c
                } else {
                    '_'
                }
            })
            .collect();
        let clean = safe_thread.trim_matches('.');
        let seg = if clean.is_empty() { "thread" } else { clean };
        format!("refs/t3code/checkpoints/{seg}/{turn}")
    }

    /// Captures the full current working tree (tracked + untracked, honoring `.gitignore`)
    /// into a commit stored at `checkpoint_ref` WITHOUT mutating the repository's real `.git/index` or `HEAD`.
    pub fn capture(cwd: &Path, checkpoint_ref: &str) -> Result<String, GitError> {
        validate_checkpoint_ref(checkpoint_ref)?;
        let repo_root = resolve_repo_root(cwd)?;

        let guard = TempIndexGuard::new()?;
        let index_str = guard.index_path.to_string_lossy().into_owned();
        let idx_env = [("GIT_INDEX_FILE", index_str.as_str())];

        // Stage everything (tracked + untracked, respecting .gitignore) into the isolated temp index.
        run_git_with_env(&repo_root, ["add", "-A"], &idx_env)?;

        // Write a tree object from the isolated temp index.
        let tree_out = run_git_with_env(&repo_root, ["write-tree"], &idx_env)?;
        let tree_sha = tree_out.stdout_string().trim().to_string();
        if tree_sha.is_empty() {
            return Err(GitError::ParseError(
                "git write-tree returned empty OID".to_string(),
            ));
        }

        // Commit the tree with HEAD as parent if HEAD exists (fallback author/committer so bare repos work).
        let mut commit_args = vec!["commit-tree".to_string(), tree_sha];
        if has_head_commit(&repo_root)
            && let Ok(head_out) = run_git(&repo_root, ["rev-parse", "HEAD"])
        {
            let head_sha = head_out.stdout_string().trim().to_string();
            if !head_sha.is_empty() {
                commit_args.push("-p".to_string());
                commit_args.push(head_sha);
            }
        }
        commit_args.push("-m".to_string());
        commit_args.push(format!("r4code checkpoint {checkpoint_ref}"));

        let commit_envs = [
            ("GIT_AUTHOR_NAME", "r4code"),
            ("GIT_AUTHOR_EMAIL", "r4code@local"),
            ("GIT_COMMITTER_NAME", "r4code"),
            ("GIT_COMMITTER_EMAIL", "r4code@local"),
        ];
        let commit_out = run_git_with_env(&repo_root, &commit_args, &commit_envs)?;
        let commit_sha = commit_out.stdout_string().trim().to_string();
        if commit_sha.is_empty() {
            return Err(GitError::ParseError(
                "git commit-tree returned empty SHA".to_string(),
            ));
        }

        run_git(&repo_root, ["update-ref", checkpoint_ref, &commit_sha])?;
        Ok(commit_sha)
    }

    /// Computes a unified diff between two checkpoint refs (or any two git refs/SHAs).
    pub fn diff(
        cwd: &Path,
        from_ref: &str,
        to_ref: &str,
        ignore_ws: bool,
    ) -> Result<String, GitError> {
        let repo_root = resolve_repo_root(cwd)?;
        let mut args = vec!["diff", "--find-renames", "--no-color"];
        if ignore_ws {
            args.push("-w");
        }
        args.push(from_ref);
        args.push(to_ref);

        let out = run_git(&repo_root, &args)?;
        Ok(out.stdout_string())
    }

    /// Safely rolls back the working tree to the exact snapshot stored at `checkpoint_ref`
    /// without moving `HEAD` or touching ignored files.
    pub fn restore(cwd: &Path, checkpoint_ref: &str) -> Result<(), GitError> {
        validate_checkpoint_ref(checkpoint_ref)?;
        let repo_root = resolve_repo_root(cwd)?;

        // Ensure checkpoint ref resolves to a commit before modifying anything on disk.
        let verify_arg = format!("{checkpoint_ref}^{{commit}}");
        run_git(&repo_root, ["rev-parse", "--verify", &verify_arg])?;

        // Remove untracked non-ignored files introduced after the checkpoint.
        run_git(&repo_root, ["clean", "-fd"])?;

        // Reset working tree & index to the checkpoint tree (deletes tracked files absent in checkpoint,
        // restores modified/deleted files and files that existed at checkpoint capture time).
        let tree_spec = format!("{checkpoint_ref}^{{tree}}");
        run_git(&repo_root, ["read-tree", "--reset", "-u", &tree_spec])?;

        // Re-align the index with HEAD (if HEAD exists) so restored files aren't spuriously staged.
        if has_head_commit(&repo_root) {
            run_git(&repo_root, ["reset", "--mixed", "HEAD", "--quiet"])?;
        } else {
            let _ = run_git(&repo_root, ["rm", "-r", "--cached", "--quiet", "."]);
        }

        Ok(())
    }

    /// Deletes one or more checkpoint refs. Missing refs are ignored cleanly.
    pub fn delete_refs(cwd: &Path, refs: &[String]) -> Result<(), GitError> {
        let repo_root = resolve_repo_root(cwd)?;
        for r in refs {
            validate_checkpoint_ref(r)?;
            // Only delete if ref exists so this operation is idempotent.
            if run_git(&repo_root, ["show-ref", "--verify", "--quiet", r]).is_ok() {
                run_git(&repo_root, ["update-ref", "-d", r])?;
            }
        }
        Ok(())
    }

    /// Lists stored checkpoint refs matching an optional prefix (defaults to `refs/t3code/checkpoints/`).
    pub fn list_refs(
        cwd: &Path,
        prefix: Option<&str>,
    ) -> Result<Vec<(String, String)>, GitError> {
        let repo_root = resolve_repo_root(cwd)?;
        let effective_prefix = prefix.unwrap_or("refs/t3code/checkpoints/");
        let out = run_git(
            &repo_root,
            [
                "for-each-ref",
                "--format=%(refname)%09%(objectname)",
                effective_prefix,
            ],
        )?;
        let mut results = Vec::new();
        for line in out.stdout_string().lines() {
            if let Some((name, sha)) = line.split_once('\t') {
                results.push((name.to_string(), sha.to_string()));
            }
        }
        Ok(results)
    }
}

fn validate_checkpoint_ref(checkpoint_ref: &str) -> Result<(), GitError> {
    let trimmed = checkpoint_ref.trim();
    if trimmed.is_empty()
        || trimmed.contains("..")
        || trimmed.contains(' ')
        || trimmed.starts_with('-')
    {
        return Err(GitError::InvalidArgument(format!(
            "invalid checkpoint ref '{checkpoint_ref}'"
        )));
    }
    Ok(())
}
