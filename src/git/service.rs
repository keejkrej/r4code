use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};

use crate::git::diff;
use crate::git::pr::PrService;
use crate::git::runner::{DEFAULT_MAX_STDOUT_BYTES, run_git, run_git_allow_failure};
use crate::git::types::{
    BranchCommitInfo, DiffFileContents, DiffPreview, DiffSource, DiffSourceKind, FileGitStatus,
    GitBranchRef, GitError, GitStackedAction, PullRequestSummary, StackedActionInput,
    StackedActionResult, StructuredDiffPreview, VcsStatus, WorkingTreeFileStat, WorktreeInfo,
};

const MAX_UNTRACKED_LINE_COUNT_BYTES: u64 = 1024 * 1024;

pub(crate) fn resolve_repo_root(cwd: &Path) -> Result<PathBuf, GitError> {
    let out = run_git(cwd, ["rev-parse", "--show-toplevel"])
        .map_err(|_| GitError::NotARepository(cwd.to_path_buf()))?;
    let root_str = out.stdout_string().trim().to_string();
    if root_str.is_empty() {
        return Err(GitError::NotARepository(cwd.to_path_buf()));
    }
    Ok(PathBuf::from(root_str))
}

pub(crate) fn has_head_commit(repo_root: &Path) -> bool {
    run_git(repo_root, ["rev-parse", "--verify", "--quiet", "HEAD"]).is_ok()
}

pub(crate) fn detect_default_branch(repo_root: &Path) -> Option<String> {
    // 1. Try remote origin/HEAD symbolic ref.
    if let Ok(out) = run_git(
        repo_root,
        ["symbolic-ref", "--short", "refs/remotes/origin/HEAD"],
    ) {
        let short = out.stdout_string().trim().to_string();
        if let Some(stripped) = short.strip_prefix("origin/")
            && !stripped.is_empty()
        {
            return Some(stripped.to_string());
        }
        if !short.is_empty() {
            return Some(short);
        }
    }

    // 2. Fallback to local main / master if they exist.
    for candidate in ["main", "master"] {
        let ref_path = format!("refs/heads/{candidate}");
        if run_git(repo_root, ["show-ref", "--verify", "--quiet", &ref_path]).is_ok() {
            return Some(candidate.to_string());
        }
    }

    // 3. Fallback to current branch name if repo has an unborn or single custom branch.
    run_git(repo_root, ["symbolic-ref", "--short", "HEAD"])
        .ok()
        .map(|o| o.stdout_string().trim().to_string())
        .filter(|s| !s.is_empty())
}

pub struct GitService;

impl GitService {
    pub fn status(cwd: &Path, include_remote: bool) -> Result<VcsStatus, GitError> {
        let repo_root = match resolve_repo_root(cwd) {
            Ok(root) => root,
            Err(GitError::NotARepository(_)) => {
                return Ok(VcsStatus {
                    is_repo: false,
                    ..Default::default()
                });
            }
            Err(err) => return Err(err),
        };

        let status_out = run_git(
            &repo_root,
            ["status", "--porcelain=v2", "--branch", "-uall", "-z"],
        )?;

        let mut branch: Option<String> = None;
        let mut has_upstream = false;
        let mut ahead_count = 0u32;
        let mut behind_count = 0u32;
        let mut files: Vec<WorkingTreeFileStat> = Vec::new();

        let tokens: Vec<&[u8]> = status_out.stdout.split(|&b| b == 0).collect();
        let mut i = 0usize;
        while i < tokens.len() {
            let tok = tokens[i];
            i += 1;
            if tok.is_empty() {
                continue;
            }
            let line = String::from_utf8_lossy(tok);
            if let Some(rest) = line.strip_prefix("# branch.head ") {
                let b = rest.trim();
                if b != "(detached)" && !b.is_empty() {
                    branch = Some(b.to_string());
                }
            } else if line.starts_with("# branch.upstream ") {
                has_upstream = true;
            } else if let Some(rest) = line.strip_prefix("# branch.ab ") {
                for part in rest.split_whitespace() {
                    if let Some(a) = part.strip_prefix('+') {
                        ahead_count = a.parse().unwrap_or(0);
                    } else if let Some(b) = part.strip_prefix('-') {
                        behind_count = b.parse().unwrap_or(0);
                    }
                }
            } else if line.starts_with("1 ") {
                let parts: Vec<&str> = line.splitn(9, ' ').collect();
                if parts.len() == 9 {
                    let xy = parts[1];
                    let path = parts[8].to_string();
                    let (staged, unstaged, status) = parse_xy_status(xy, false);
                    files.push(WorkingTreeFileStat {
                        path,
                        previous_path: None,
                        status,
                        staged,
                        unstaged,
                        insertions: 0,
                        deletions: 0,
                    });
                }
            } else if line.starts_with("2 ") {
                let parts: Vec<&str> = line.splitn(10, ' ').collect();
                let orig_path = if i < tokens.len() {
                    let p = String::from_utf8_lossy(tokens[i]).into_owned();
                    i += 1;
                    Some(p)
                } else {
                    None
                };
                if parts.len() == 10 {
                    let xy = parts[1];
                    let path = parts[9].to_string();
                    let (staged, unstaged, _) = parse_xy_status(xy, false);
                    files.push(WorkingTreeFileStat {
                        path,
                        previous_path: orig_path,
                        status: FileGitStatus::Renamed,
                        staged,
                        unstaged,
                        insertions: 0,
                        deletions: 0,
                    });
                }
            } else if line.starts_with("u ") {
                let parts: Vec<&str> = line.splitn(11, ' ').collect();
                if parts.len() == 11 {
                    let xy = parts[1];
                    let path = parts[10].to_string();
                    let (staged, unstaged, _) = parse_xy_status(xy, true);
                    files.push(WorkingTreeFileStat {
                        path,
                        previous_path: None,
                        status: FileGitStatus::Conflicted,
                        staged,
                        unstaged,
                        insertions: 0,
                        deletions: 0,
                    });
                }
            } else if let Some(path) = line.strip_prefix("? ") {
                files.push(WorkingTreeFileStat {
                    path: path.to_string(),
                    previous_path: None,
                    status: FileGitStatus::Untracked,
                    staged: false,
                    unstaged: true,
                    insertions: 0,
                    deletions: 0,
                });
            }
        }

        // Populate per-file line insertions/deletions from unstaged + staged numstats.
        let mut line_stats: BTreeMap<String, (u32, u32)> = BTreeMap::new();
        if let Ok(unstaged_numstat) = run_git(&repo_root, ["diff", "--numstat", "-z"]) {
            accumulate_numstat_z(&unstaged_numstat.stdout, &mut line_stats);
        }
        if let Ok(staged_numstat) = run_git(&repo_root, ["diff", "--cached", "--numstat", "-z"]) {
            accumulate_numstat_z(&staged_numstat.stdout, &mut line_stats);
        }

        let mut total_insertions = 0u32;
        let mut total_deletions = 0u32;

        for file in &mut files {
            if file.status == FileGitStatus::Untracked {
                let ins = count_file_lines(&repo_root.join(&file.path));
                file.insertions = ins;
                file.deletions = 0;
            } else if let Some(&(ins, del)) = line_stats.get(&file.path) {
                file.insertions = ins;
                file.deletions = del;
            }
            total_insertions = total_insertions.saturating_add(file.insertions);
            total_deletions = total_deletions.saturating_add(file.deletions);
        }

        let has_primary_remote = run_git(&repo_root, ["remote"])
            .map(|o| !o.stdout_string().trim().is_empty())
            .unwrap_or(false);

        let default_branch = detect_default_branch(&repo_root);
        let is_default_branch = match (&branch, &default_branch) {
            (Some(b), Some(d)) => b == d,
            _ => false,
        };

        let mut branch_insertions = 0u32;
        let mut branch_deletions = 0u32;
        if let Some(ref base) = default_branch
            && !is_default_branch
            && has_head_commit(&repo_root)
        {
            let range = format!("{base}...HEAD");
            if let Ok(out) = run_git(&repo_root, ["diff", "--numstat", "-z", &range]) {
                let mut b_stats = BTreeMap::new();
                accumulate_numstat_z(&out.stdout, &mut b_stats);
                for (ins, del) in b_stats.values() {
                    branch_insertions = branch_insertions.saturating_add(*ins);
                    branch_deletions = branch_deletions.saturating_add(*del);
                }
            }
        }

        let pr = if include_remote {
            PrService::current_branch_pr(&repo_root).ok().flatten()
        } else {
            None
        };

        Ok(VcsStatus {
            is_repo: true,
            repo_root: Some(repo_root.to_string_lossy().into_owned()),
            branch,
            is_default_branch,
            has_primary_remote,
            has_upstream,
            ahead_count,
            behind_count,
            files,
            total_insertions,
            total_deletions,
            branch_base_ref: default_branch,
            branch_insertions,
            branch_deletions,
            pr,
        })
    }

    pub fn init(cwd: &Path) -> Result<(), GitError> {
        fs::create_dir_all(cwd)?;
        run_git(cwd, ["init"])?;
        Ok(())
    }

    pub fn list_branches(
        cwd: &Path,
        query: Option<&str>,
    ) -> Result<Vec<GitBranchRef>, GitError> {
        let repo_root = resolve_repo_root(cwd)?;
        let default_branch = detect_default_branch(&repo_root);
        let worktrees = Self::list_worktrees(&repo_root).unwrap_or_default();
        let wt_by_branch: BTreeMap<String, String> = worktrees
            .into_iter()
            .filter(|w| !w.branch.is_empty())
            .map(|w| (w.branch, w.path.to_string_lossy().into_owned()))
            .collect();

        let out = run_git(
            &repo_root,
            [
                "for-each-ref",
                "--format=%(HEAD)%09%(refname)%09%(refname:short)%09%(upstream:short)",
                "refs/heads",
                "refs/remotes",
            ],
        )?;

        let q_lower = query.map(|q| q.trim().to_ascii_lowercase());
        let mut branches = Vec::new();

        for line in out.stdout_string().lines() {
            if line.trim().is_empty() {
                continue;
            }
            let parts: Vec<&str> = line.split('\t').collect();
            if parts.len() < 3 {
                continue;
            }
            let current = parts[0].trim() == "*";
            let full_ref = parts[1].trim();
            let short_name = parts[2].trim();
            let upstream = parts
                .get(3)
                .map(|s| s.trim())
                .filter(|s| !s.is_empty())
                .map(|s| s.to_string());

            // Skip symbolic remote HEAD pointers like `origin/HEAD`.
            if full_ref.ends_with("/HEAD") {
                continue;
            }

            let is_remote = full_ref.starts_with("refs/remotes/");
            let remote_name = if is_remote {
                short_name.split('/').next().map(|s| s.to_string())
            } else {
                None
            };

            if let Some(ref q) = q_lower
                && !q.is_empty()
                && !short_name.to_ascii_lowercase().contains(q)
            {
                continue;
            }

            let is_default = !is_remote
                && default_branch
                    .as_deref()
                    .is_some_and(|d| d == short_name);
            let worktree_path = if !is_remote {
                wt_by_branch.get(short_name).cloned()
            } else {
                None
            };

            branches.push(GitBranchRef {
                name: short_name.to_string(),
                is_remote,
                remote_name,
                upstream_ref: upstream,
                current,
                is_default,
                worktree_path,
            });
        }

        branches.sort_by(|a, b| {
            b.current
                .cmp(&a.current)
                .then_with(|| a.is_remote.cmp(&b.is_remote))
                .then_with(|| b.is_default.cmp(&a.is_default))
                .then_with(|| a.name.cmp(&b.name))
        });

        Ok(branches)
    }

    pub fn create_branch(cwd: &Path, name: &str, switch: bool) -> Result<(), GitError> {
        let branch = name.trim();
        if branch.is_empty() || branch.starts_with('-') {
            return Err(GitError::InvalidArgument(format!(
                "invalid branch name '{name}'"
            )));
        }
        let repo_root = resolve_repo_root(cwd)?;
        if switch {
            run_git(&repo_root, ["checkout", "-b", branch])?;
        } else {
            run_git(&repo_root, ["branch", branch])?;
        }
        Ok(())
    }

    pub fn switch_branch(cwd: &Path, name: &str) -> Result<(), GitError> {
        let branch = name.trim();
        if branch.is_empty() || branch.starts_with('-') {
            return Err(GitError::InvalidArgument(format!(
                "invalid branch name '{name}'"
            )));
        }
        let repo_root = resolve_repo_root(cwd)?;
        run_git(&repo_root, ["checkout", branch])?;
        Ok(())
    }

    pub fn stage_files(cwd: &Path, paths: &[String]) -> Result<(), GitError> {
        if paths.is_empty() {
            return Ok(());
        }
        let repo_root = resolve_repo_root(cwd)?;
        let mut args = vec!["add".to_string(), "--".to_string()];
        args.extend(paths.iter().cloned());
        run_git(&repo_root, &args)?;
        Ok(())
    }

    pub fn unstage_files(cwd: &Path, paths: &[String]) -> Result<(), GitError> {
        if paths.is_empty() {
            return Ok(());
        }
        let repo_root = resolve_repo_root(cwd)?;
        if has_head_commit(&repo_root) {
            let mut args = vec!["reset".to_string(), "HEAD".to_string(), "--".to_string()];
            args.extend(paths.iter().cloned());
            run_git(&repo_root, &args)?;
        } else {
            let mut args = vec![
                "rm".to_string(),
                "--cached".to_string(),
                "-r".to_string(),
                "--ignore-unmatch".to_string(),
                "--".to_string(),
            ];
            args.extend(paths.iter().cloned());
            run_git(&repo_root, &args)?;
        }
        Ok(())
    }

    pub fn discard_files(cwd: &Path, paths: &[String]) -> Result<(), GitError> {
        if paths.is_empty() {
            return Ok(());
        }
        let repo_root = resolve_repo_root(cwd)?;

        // Partition into tracked vs untracked so each is discarded cleanly.
        let mut tracked = Vec::new();
        let mut untracked = Vec::new();

        for p in paths {
            let check = run_git_allow_failure(
                &repo_root,
                ["ls-files", "--error-unmatch", "--", p],
                &[],
                DEFAULT_MAX_STDOUT_BYTES,
            )?;
            if check.success {
                tracked.push(p.clone());
            } else {
                untracked.push(p.clone());
            }
        }

        if !tracked.is_empty() {
            if has_head_commit(&repo_root) {
                let mut args = vec![
                    "checkout".to_string(),
                    "HEAD".to_string(),
                    "--".to_string(),
                ];
                args.extend(tracked.iter().cloned());
                let res = run_git(&repo_root, &args);
                if res.is_err() {
                    // Fallback for newly staged files not in HEAD: unstage then remove.
                    Self::unstage_files(&repo_root, &tracked)?;
                    let mut clean_args =
                        vec!["clean".to_string(), "-fd".to_string(), "--".to_string()];
                    clean_args.extend(tracked.iter().cloned());
                    let _ = run_git(&repo_root, &clean_args);
                }
            } else {
                Self::unstage_files(&repo_root, &tracked)?;
                let mut clean_args =
                    vec!["clean".to_string(), "-fd".to_string(), "--".to_string()];
                clean_args.extend(tracked.iter().cloned());
                let _ = run_git(&repo_root, &clean_args);
            }
        }

        if !untracked.is_empty() {
            let mut clean_args = vec!["clean".to_string(), "-fd".to_string(), "--".to_string()];
            clean_args.extend(untracked);
            run_git(&repo_root, &clean_args)?;
        }

        Ok(())
    }

    pub fn commit(
        cwd: &Path,
        message: &str,
        file_paths: Option<&[String]>,
    ) -> Result<String, GitError> {
        if message.trim().is_empty() {
            return Err(GitError::InvalidArgument(
                "commit message cannot be empty".to_string(),
            ));
        }
        let repo_root = resolve_repo_root(cwd)?;

        if let Some(paths) = file_paths
            && !paths.is_empty()
        {
            Self::stage_files(&repo_root, paths)?;
        }

        let mut args = vec!["commit".to_string(), "-m".to_string(), message.to_string()];
        if let Some(paths) = file_paths
            && !paths.is_empty()
        {
            args.push("--only".to_string());
            args.push("--".to_string());
            args.extend(paths.iter().cloned());
        }

        run_git(&repo_root, &args)?;
        let sha_out = run_git(&repo_root, ["rev-parse", "HEAD"])?;
        Ok(sha_out.stdout_string().trim().to_string())
    }

    pub fn push(cwd: &Path, set_upstream: bool) -> Result<(), GitError> {
        let repo_root = resolve_repo_root(cwd)?;
        if set_upstream {
            let branch = run_git(&repo_root, ["rev-parse", "--abbrev-ref", "HEAD"])?
                .stdout_string()
                .trim()
                .to_string();
            if branch == "HEAD" || branch.is_empty() {
                return Err(GitError::InvalidArgument(
                    "cannot set upstream on detached HEAD".to_string(),
                ));
            }
            run_git(&repo_root, ["push", "-u", "origin", &branch])?;
        } else {
            run_git(&repo_root, ["push"])?;
        }
        Ok(())
    }

    pub fn pull(cwd: &Path) -> Result<bool, GitError> {
        let repo_root = resolve_repo_root(cwd)?;
        let before = run_git(&repo_root, ["rev-parse", "HEAD"])
            .ok()
            .map(|o| o.stdout_string().trim().to_string());

        run_git(&repo_root, ["pull"])?;

        let after = run_git(&repo_root, ["rev-parse", "HEAD"])
            .ok()
            .map(|o| o.stdout_string().trim().to_string());

        Ok(before != after)
    }

    pub fn run_stacked_action(input: &StackedActionInput) -> Result<StackedActionResult, GitError> {
        let repo_root = resolve_repo_root(&input.cwd)?;
        let mut result = StackedActionResult::default();

        if let Some(ref feature_branch) = input.feature_branch
            && !feature_branch.trim().is_empty()
        {
            Self::create_branch(&repo_root, feature_branch, true)?;
            result.branch_created = Some(feature_branch.trim().to_string());
        }

        let needs_commit = matches!(
            input.action,
            GitStackedAction::Commit
                | GitStackedAction::CommitPush
                | GitStackedAction::CommitPushPr
        );
        let needs_push = matches!(
            input.action,
            GitStackedAction::Push
                | GitStackedAction::CommitPush
                | GitStackedAction::CommitPushPr
        );
        let needs_pr = matches!(
            input.action,
            GitStackedAction::CreatePr | GitStackedAction::CommitPushPr
        );

        if needs_commit {
            let msg = input
                .commit_message
                .as_deref()
                .filter(|m| !m.trim().is_empty())
                .ok_or_else(|| {
                    GitError::InvalidArgument(
                        "commit_message is required for commit action".to_string(),
                    )
                })?;
            let sha = Self::commit(&repo_root, msg, input.file_paths.as_deref())?;
            result.commit_sha = Some(sha);
        }

        if needs_push {
            let status = Self::status(&repo_root, false)?;
            Self::push(&repo_root, !status.has_upstream)?;
            result.pushed = true;
        }

        if needs_pr {
            let title = input
                .pr_title
                .as_deref()
                .or(input.commit_message.as_deref())
                .filter(|t| !t.trim().is_empty())
                .ok_or_else(|| {
                    GitError::InvalidArgument(
                        "pr_title or commit_message is required for PR creation".to_string(),
                    )
                })?;
            let body = input.pr_body.as_deref().unwrap_or("");
            let pr = Self::create_pr(&repo_root, title, body, None, input.pr_draft)?;
            result.pr_url = Some(pr.url);
            result.pr_number = Some(pr.number);
        }

        Ok(result)
    }

    pub fn create_worktree(
        repo_cwd: &Path,
        branch: &str,
        base_ref: Option<&str>,
        target_dir: &Path,
    ) -> Result<WorktreeInfo, GitError> {
        let branch = branch.trim();
        if branch.is_empty() || branch.starts_with('-') {
            return Err(GitError::InvalidArgument(format!(
                "invalid branch name '{branch}'"
            )));
        }
        let repo_root = resolve_repo_root(repo_cwd)?;
        if let Some(parent) = target_dir.parent() {
            fs::create_dir_all(parent)?;
        }

        let target_str = target_dir.to_string_lossy().into_owned();
        let ref_path = format!("refs/heads/{branch}");
        let branch_exists =
            run_git(&repo_root, ["show-ref", "--verify", "--quiet", &ref_path]).is_ok();

        if branch_exists {
            run_git(&repo_root, ["worktree", "add", &target_str, branch])?;
        } else {
            let mut args = vec![
                "worktree".to_string(),
                "add".to_string(),
                "-b".to_string(),
                branch.to_string(),
                target_str,
            ];
            if let Some(base) = base_ref.filter(|b| !b.trim().is_empty()) {
                args.push(base.trim().to_string());
            }
            run_git(&repo_root, &args)?;
        }

        let canonical_target = strip_verbatim_prefix(
            &fs::canonicalize(target_dir).unwrap_or_else(|_| target_dir.to_path_buf()),
        );
        Ok(WorktreeInfo {
            path: canonical_target,
            branch: branch.to_string(),
        })
    }

    pub fn remove_worktree(
        repo_cwd: &Path,
        worktree_path: &Path,
        force: bool,
    ) -> Result<(), GitError> {
        let repo_root = resolve_repo_root(repo_cwd)?;
        let path_str = worktree_path.to_string_lossy().into_owned();
        let mut args = vec!["worktree", "remove"];
        if force {
            args.push("--force");
        }
        args.push(&path_str);
        run_git(&repo_root, &args)?;
        Ok(())
    }

    pub fn list_worktrees(repo_cwd: &Path) -> Result<Vec<WorktreeInfo>, GitError> {
        let repo_root = resolve_repo_root(repo_cwd)?;
        let out = run_git(&repo_root, ["worktree", "list", "--porcelain"])?;
        let mut worktrees = Vec::new();
        let mut cur_path: Option<PathBuf> = None;
        let mut cur_branch = String::new();

        for raw_line in out.stdout_string().lines() {
            let line = raw_line.trim_end_matches('\r');
            if line.is_empty() {
                if let Some(path) = cur_path.take() {
                    worktrees.push(WorktreeInfo {
                        path,
                        branch: std::mem::take(&mut cur_branch),
                    });
                }
                continue;
            }
            if let Some(p) = line.strip_prefix("worktree ") {
                if let Some(path) = cur_path.take() {
                    worktrees.push(WorktreeInfo {
                        path,
                        branch: std::mem::take(&mut cur_branch),
                    });
                }
                cur_path = Some(PathBuf::from(p));
            } else if let Some(b) = line.strip_prefix("branch ") {
                cur_branch = b.strip_prefix("refs/heads/").unwrap_or(b).to_string();
            }
        }

        if let Some(path) = cur_path.take() {
            worktrees.push(WorktreeInfo {
                path,
                branch: cur_branch,
            });
        }

        Ok(worktrees)
    }

    // Diff & review delegations
    pub fn diff_preview(
        cwd: &Path,
        kind: DiffSourceKind,
        base_ref: Option<&str>,
        commit_sha: Option<&str>,
        ignore_ws: bool,
    ) -> Result<DiffPreview, GitError> {
        diff::diff_preview(cwd, kind, base_ref, commit_sha, ignore_ws)
    }

    pub fn get_diff_preview(
        cwd: &Path,
        source: &DiffSource,
        ignore_ws: bool,
    ) -> Result<StructuredDiffPreview, GitError> {
        diff::get_diff_preview(cwd, source, ignore_ws)
    }

    pub fn diff_file_contents(
        cwd: &Path,
        kind: DiffSourceKind,
        base_ref: Option<&str>,
        head_ref: Option<&str>,
        old_path: &str,
        new_path: &str,
    ) -> Result<DiffFileContents, GitError> {
        diff::diff_file_contents(cwd, kind, base_ref, head_ref, old_path, new_path)
    }

    pub fn branch_commits(
        cwd: &Path,
        base_ref: Option<&str>,
        limit: usize,
    ) -> Result<Vec<BranchCommitInfo>, GitError> {
        diff::branch_commits(cwd, base_ref, limit)
    }

    // PR delegations via `gh` CLI
    pub fn current_branch_pr(cwd: &Path) -> Result<Option<PullRequestSummary>, GitError> {
        PrService::current_branch_pr(cwd)
    }

    pub fn list_prs(
        cwd: &Path,
        state: &str,
        limit: usize,
    ) -> Result<Vec<PullRequestSummary>, GitError> {
        PrService::list_prs(cwd, state, limit)
    }

    pub fn create_pr(
        cwd: &Path,
        title: &str,
        body: &str,
        base: Option<&str>,
        draft: bool,
    ) -> Result<PullRequestSummary, GitError> {
        PrService::create_pr(cwd, title, body, base, draft)
    }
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

fn parse_xy_status(xy: &str, is_conflict: bool) -> (bool, bool, FileGitStatus) {
    let bytes = xy.as_bytes();
    let x = bytes.first().copied().unwrap_or(b'.') as char;
    let y = bytes.get(1).copied().unwrap_or(b'.') as char;

    let staged = x != '.' && x != '?';
    let unstaged = y != '.';

    if is_conflict {
        return (staged, unstaged, FileGitStatus::Conflicted);
    }

    let status = match (x, y) {
        ('A', _) | (_, 'A') => FileGitStatus::Added,
        ('D', _) | (_, 'D') => FileGitStatus::Deleted,
        ('R', _) | (_, 'R') => FileGitStatus::Renamed,
        ('?', '?') => FileGitStatus::Untracked,
        ('U', _) | (_, 'U') => FileGitStatus::Conflicted,
        _ => FileGitStatus::Modified,
    };

    (staged, unstaged, status)
}

fn accumulate_numstat_z(stdout: &[u8], out: &mut BTreeMap<String, (u32, u32)>) {
    let tokens: Vec<&[u8]> = stdout.split(|&b| b == 0).collect();
    let mut i = 0usize;
    while i < tokens.len() {
        let tok = tokens[i];
        i += 1;
        if tok.is_empty() {
            continue;
        }
        let s = String::from_utf8_lossy(tok);
        let mut parts = s.splitn(3, '\t');
        let add_str = parts.next().unwrap_or("0");
        let del_str = parts.next().unwrap_or("0");
        let path_part = parts.next().unwrap_or("");

        let add = add_str.parse::<u32>().unwrap_or(0);
        let del = del_str.parse::<u32>().unwrap_or(0);

        // In `--numstat -z`, renames have an empty third field followed by two NUL-separated paths (old, new).
        let path = if path_part.is_empty() {
            if i + 1 < tokens.len() {
                let new_p = String::from_utf8_lossy(tokens[i + 1]).into_owned();
                i += 2;
                new_p
            } else {
                continue;
            }
        } else {
            path_part.to_string()
        };

        let entry = out.entry(path).or_insert((0, 0));
        entry.0 = entry.0.saturating_add(add);
        entry.1 = entry.1.saturating_add(del);
    }
}

fn count_file_lines(path: &Path) -> u32 {
    let Ok(meta) = fs::metadata(path) else {
        return 0;
    };
    if !meta.is_file() || meta.len() == 0 || meta.len() > MAX_UNTRACKED_LINE_COUNT_BYTES {
        return 0;
    }
    let Ok(bytes) = fs::read(path) else {
        return 0;
    };
    let sniff = bytes.len().min(8192);
    if bytes[..sniff].contains(&0) {
        return 0;
    }
    let newlines = bytes.iter().filter(|&&b| b == b'\n').count();
    let count = if bytes.last() == Some(&b'\n') {
        newlines
    } else {
        newlines + 1
    };
    count.min(u32::MAX as usize) as u32
}
