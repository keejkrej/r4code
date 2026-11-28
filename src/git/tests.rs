use std::fs;
use std::path::Path;
use std::time::Duration;

use tempfile::TempDir;

use crate::git::checkpoint::CheckpointStore;
use crate::git::diff::parse_unified_diff;
use crate::git::pr::{
    PrService, parse_issue_json, parse_issue_list_json, parse_pr_json, parse_pr_list_json,
};
use crate::git::runner::run_git;
use crate::git::service::GitService;
use crate::git::types::{
    DiffChangeType, DiffLineKind, DiffSource, DiffSourceKind, FileGitStatus, GitStackedAction,
    StackedActionInput,
};
use crate::git::watcher::VcsStatusWatcher;

fn init_configured_repo() -> TempDir {
    let dir = TempDir::new().expect("tempdir");
    GitService::init(dir.path()).expect("git init");
    run_git(dir.path(), ["config", "user.name", "Test Author"]).expect("set user.name");
    run_git(dir.path(), ["config", "user.email", "test@example.com"]).expect("set user.email");
    run_git(dir.path(), ["config", "core.autocrlf", "false"]).expect("set autocrlf false");
    // Ensure consistent default branch name across git configurations.
    let _ = run_git(dir.path(), ["checkout", "-B", "main"]);
    dir
}

fn write_text(root: &Path, rel: &str, content: &str) {
    let full = root.join(rel);
    if let Some(parent) = full.parent() {
        fs::create_dir_all(parent).expect("mkdirs");
    }
    fs::write(full, content).expect("write file");
}

#[test]
fn status_non_repo_and_init_and_unborn() {
    let dir = TempDir::new().expect("tempdir");
    let non_repo = GitService::status(dir.path(), false).expect("status non-repo");
    assert!(!non_repo.is_repo);
    assert!(non_repo.repo_root.is_none());

    GitService::init(dir.path()).expect("git init");
    write_text(dir.path(), "hello.txt", "line1\nline2\nline3\n");

    let status = GitService::status(dir.path(), false).expect("status unborn");
    assert!(status.is_repo);
    assert_eq!(status.files.len(), 1);
    assert_eq!(status.files[0].path, "hello.txt");
    assert_eq!(status.files[0].status, FileGitStatus::Untracked);
    assert_eq!(status.files[0].insertions, 3);
    assert_eq!(status.total_insertions, 3);
}

#[test]
fn stage_unstage_discard_commit_and_detached_head() {
    let repo = init_configured_repo();
    write_text(repo.path(), "a.txt", "one\ntwo\n");

    GitService::stage_files(repo.path(), &["a.txt".to_string()]).expect("stage");
    let st = GitService::status(repo.path(), false).expect("status staged");
    assert_eq!(st.files.len(), 1);
    assert!(st.files[0].staged);
    assert_eq!(st.files[0].status, FileGitStatus::Added);

    // Unstage on unborn HEAD works cleanly.
    GitService::unstage_files(repo.path(), &["a.txt".to_string()]).expect("unstage unborn");
    let st = GitService::status(repo.path(), false).expect("status unstaged");
    assert_eq!(st.files[0].status, FileGitStatus::Untracked);
    assert!(!st.files[0].staged);

    // Stage and commit.
    let sha1 = GitService::commit(repo.path(), "initial commit", Some(&["a.txt".to_string()]))
        .expect("commit");
    assert!(!sha1.is_empty());
    let clean = GitService::status(repo.path(), false).expect("status clean");
    assert!(clean.files.is_empty());
    assert_eq!(clean.branch.as_deref(), Some("main"));
    assert!(clean.is_default_branch);

    // Modify tracked file + add untracked file, then discard both.
    write_text(repo.path(), "a.txt", "one\ntwo\nthree\nfour\n");
    write_text(repo.path(), "temp.txt", "scratch\n");
    let dirty = GitService::status(repo.path(), false).expect("status dirty");
    assert_eq!(dirty.files.len(), 2);
    assert!(dirty.total_insertions >= 3);

    GitService::discard_files(
        repo.path(),
        &["a.txt".to_string(), "temp.txt".to_string()],
    )
    .expect("discard");
    let after_discard = GitService::status(repo.path(), false).expect("status after discard");
    assert!(after_discard.files.is_empty());
    assert_eq!(
        fs::read_to_string(repo.path().join("a.txt")).unwrap(),
        "one\ntwo\n"
    );
    assert!(!repo.path().join("temp.txt").exists());

    // Detached HEAD reports branch: None.
    run_git(repo.path(), ["checkout", "--detach", &sha1]).expect("detach");
    let detached = GitService::status(repo.path(), false).expect("status detached");
    assert!(detached.is_repo);
    assert!(detached.branch.is_none());
}

#[test]
fn branches_create_list_filter_and_switch() {
    let repo = init_configured_repo();
    write_text(repo.path(), "README.md", "# r4code\n");
    GitService::commit(repo.path(), "init", Some(&["README.md".to_string()])).expect("commit");

    GitService::create_branch(repo.path(), "feat/alpha", false).expect("create no switch");
    GitService::create_branch(repo.path(), "feat/beta", true).expect("create switch");

    let st = GitService::status(repo.path(), false).expect("status");
    assert_eq!(st.branch.as_deref(), Some("feat/beta"));
    assert!(!st.is_default_branch);

    let all = GitService::list_branches(repo.path(), None).expect("list all");
    assert_eq!(all.len(), 3);
    assert_eq!(all[0].name, "feat/beta");
    assert!(all[0].current);
    assert!(all.iter().any(|b| b.name == "main" && b.is_default));

    let filtered = GitService::list_branches(repo.path(), Some("alpha")).expect("list filtered");
    assert_eq!(filtered.len(), 1);
    assert_eq!(filtered[0].name, "feat/alpha");

    GitService::switch_branch(repo.path(), "main").expect("switch main");
    let st2 = GitService::status(repo.path(), false).expect("status main");
    assert_eq!(st2.branch.as_deref(), Some("main"));
}

#[test]
fn worktree_create_list_and_remove() {
    let repo = init_configured_repo();
    write_text(repo.path(), "lib.rs", "pub fn ok() {}\n");
    GitService::commit(repo.path(), "init", Some(&["lib.rs".to_string()])).expect("commit");

    let wt_parent = TempDir::new().expect("wt parent");
    let wt_dir = wt_parent.path().join("wt-feature");

    let info = GitService::create_worktree(repo.path(), "wt/feature", Some("main"), &wt_dir)
        .expect("create worktree");
    assert_eq!(info.branch, "wt/feature");
    assert!(info.path.join("lib.rs").is_file());

    let listed = GitService::list_worktrees(repo.path()).expect("list worktrees");
    assert_eq!(listed.len(), 2);
    assert!(listed.iter().any(|w| w.branch == "wt/feature"));

    let branches = GitService::list_branches(repo.path(), Some("wt/feature")).expect("branches");
    assert_eq!(branches.len(), 1);
    assert!(branches[0].worktree_path.is_some());

    GitService::remove_worktree(repo.path(), &wt_dir, false).expect("remove worktree");
    let listed_after = GitService::list_worktrees(repo.path()).expect("list after remove");
    assert_eq!(listed_after.len(), 1);
}

#[test]
fn diff_preview_working_tree_branch_range_commit_and_contents() {
    let repo = init_configured_repo();
    write_text(repo.path(), "app.rs", "fn main() {\n    println!(\"v1\");\n}\n");
    let sha_base =
        GitService::commit(repo.path(), "base commit", Some(&["app.rs".to_string()])).expect("base");

    // 1. Working tree diff (tracked modification + untracked file)
    write_text(
        repo.path(),
        "app.rs",
        "fn main() {\n    println!(\"v2\");\n    println!(\"extra\");\n}\n",
    );
    write_text(repo.path(), "new_file.rs", "pub const X: i32 = 42;\n");

    let wt_structured =
        GitService::get_diff_preview(repo.path(), &DiffSource::WorkingTree, false)
            .expect("wt diff");
    assert_eq!(wt_structured.preview.source_kind, DiffSourceKind::WorkingTree);
    assert_eq!(wt_structured.preview.files.len(), 2);
    assert_eq!(wt_structured.parsed_files.len(), 2);

    let app_diff = wt_structured
        .parsed_files
        .iter()
        .find(|f| f.path == "app.rs")
        .expect("app.rs diff");
    assert_eq!(app_diff.change_type, DiffChangeType::Change);
    assert_eq!(app_diff.additions, 2);
    assert_eq!(app_diff.deletions, 1);
    assert_eq!(app_diff.hunks.len(), 1);
    assert!(
        app_diff.hunks[0]
            .lines
            .iter()
            .any(|l| l.kind == DiffLineKind::Addition && l.content.contains("extra"))
    );

    let new_diff = wt_structured
        .parsed_files
        .iter()
        .find(|f| f.path == "new_file.rs")
        .expect("new_file.rs diff");
    assert_eq!(new_diff.change_type, DiffChangeType::New);
    assert_eq!(new_diff.additions, 1);

    let wt_contents = GitService::diff_file_contents(
        repo.path(),
        DiffSourceKind::WorkingTree,
        None,
        None,
        "app.rs",
        "app.rs",
    )
    .expect("wt contents");
    assert!(wt_contents.old_contents.contains("v1"));
    assert!(wt_contents.new_contents.contains("v2"));

    // 2. Branch range & Commit diffs
    GitService::create_branch(repo.path(), "feat/diff-test", true).expect("branch");
    let sha_feat = GitService::commit(
        repo.path(),
        "feat: update app and add new_file",
        Some(&["app.rs".to_string(), "new_file.rs".to_string()]),
    )
    .expect("feat commit");
    assert_ne!(sha_base, sha_feat);

    let branch_diff = GitService::diff_preview(
        repo.path(),
        DiffSourceKind::BranchRange,
        Some("main"),
        None,
        false,
    )
    .expect("branch diff");
    assert_eq!(branch_diff.source_kind, DiffSourceKind::BranchRange);
    assert_eq!(branch_diff.merge_base.as_deref(), Some(sha_base.as_str()));
    assert_eq!(branch_diff.files.len(), 2);

    let commits = GitService::branch_commits(repo.path(), Some("main"), 10).expect("commits");
    assert_eq!(commits.len(), 1);
    assert_eq!(commits[0].sha, sha_feat);
    assert_eq!(commits[0].subject, "feat: update app and add new_file");

    let commit_diff = GitService::get_diff_preview(
        repo.path(),
        &DiffSource::Commit {
            sha: sha_feat.clone(),
        },
        false,
    )
    .expect("commit diff");
    assert_eq!(commit_diff.preview.title, "feat: update app and add new_file");
    assert_eq!(commit_diff.parsed_files.len(), 2);

    let commit_contents = GitService::diff_file_contents(
        repo.path(),
        DiffSourceKind::Commit,
        None,
        Some(&sha_feat),
        "app.rs",
        "app.rs",
    )
    .expect("commit contents");
    assert!(commit_contents.old_contents.contains("v1"));
    assert!(commit_contents.new_contents.contains("extra"));
}

#[test]
fn stacked_action_commit_push_and_pull_with_local_bare_remote() {
    let bare = TempDir::new().expect("bare dir");
    run_git(bare.path(), ["init", "--bare"]).expect("init bare");

    let repo = init_configured_repo();
    write_text(repo.path(), "init.txt", "hello\n");
    GitService::commit(repo.path(), "init", Some(&["init.txt".to_string()])).expect("init commit");

    let remote_url = bare.path().to_string_lossy().into_owned();
    run_git(repo.path(), ["remote", "add", "origin", &remote_url]).expect("add remote");
    GitService::push(repo.path(), true).expect("push main");

    // Verify pull reports false when already up-to-date.
    let pulled_noop = GitService::pull(repo.path()).expect("pull noop");
    assert!(!pulled_noop);

    // Run stacked CommitPush with a new feature branch.
    write_text(repo.path(), "feature.txt", "new feature\n");
    let res = GitService::run_stacked_action(&StackedActionInput {
        cwd: repo.path().to_path_buf(),
        action: GitStackedAction::CommitPush,
        commit_message: Some("feat: stacked commit".to_string()),
        feature_branch: Some("feat/stacked".to_string()),
        file_paths: Some(vec!["feature.txt".to_string()]),
        pr_title: None,
        pr_body: None,
        pr_draft: false,
    })
    .expect("stacked commit+push");

    assert_eq!(res.branch_created.as_deref(), Some("feat/stacked"));
    assert!(res.commit_sha.is_some());
    assert!(res.pushed);
    assert!(res.pr_url.is_none());

    let status = GitService::status(repo.path(), false).expect("status after stacked");
    assert_eq!(status.branch.as_deref(), Some("feat/stacked"));
    assert!(status.has_primary_remote);
    assert!(status.has_upstream);
    assert_eq!(status.ahead_count, 0);
    assert_eq!(status.behind_count, 0);
}

#[test]
fn checkpoint_capture_preserves_index_diff_and_rollback() {
    let repo = init_configured_repo();
    write_text(repo.path(), ".gitignore", "*.log\n");
    write_text(repo.path(), "base.txt", "base-v1\n");
    write_text(repo.path(), "staged.txt", "staged-v0\n");
    GitService::commit(
        repo.path(),
        "initial",
        Some(&[
            ".gitignore".to_string(),
            "base.txt".to_string(),
            "staged.txt".to_string(),
        ]),
    )
    .expect("initial commit");
    let head_before = run_git(repo.path(), ["rev-parse", "HEAD"])
        .unwrap()
        .stdout_string()
        .trim()
        .to_string();

    // Create a mixed working state:
    // - staged.txt is STAGED with "staged-v1"
    // - base.txt has UNSTAGED edit "base-v2"
    // - notes.txt is UNTRACKED with "note-v1"
    // - debug.log is GITIGNORED
    write_text(repo.path(), "staged.txt", "staged-v1\n");
    GitService::stage_files(repo.path(), &["staged.txt".to_string()]).expect("stage staged.txt");
    write_text(repo.path(), "base.txt", "base-v2\n");
    write_text(repo.path(), "notes.txt", "note-v1\n");
    write_text(repo.path(), "debug.log", "ignored log\n");

    let ref1 = CheckpointStore::ref_name("thread-1", 1);
    assert_eq!(ref1, "refs/t3code/checkpoints/thread-1/1");
    let sha1 = CheckpointStore::capture(repo.path(), &ref1).expect("capture ckpt 1");
    assert!(!sha1.is_empty());

    // Confirm real index was NOT mutated by capture!
    let status_after_capture = GitService::status(repo.path(), false).expect("status after capture");
    let staged_entry = status_after_capture
        .files
        .iter()
        .find(|f| f.path == "staged.txt")
        .expect("staged.txt present");
    assert!(staged_entry.staged);
    let notes_entry = status_after_capture
        .files
        .iter()
        .find(|f| f.path == "notes.txt")
        .expect("notes.txt present");
    assert_eq!(notes_entry.status, FileGitStatus::Untracked);
    assert!(!notes_entry.staged);

    // Mutate workspace further: modify base.txt, delete notes.txt, add extra.txt.
    write_text(repo.path(), "base.txt", "base-v3-broken\n");
    fs::remove_file(repo.path().join("notes.txt")).expect("remove notes");
    write_text(repo.path(), "extra.txt", "should disappear on rollback\n");

    let ref2 = CheckpointStore::ref_name("thread-1", 2);
    CheckpointStore::capture(repo.path(), &ref2).expect("capture ckpt 2");

    // Diff between checkpoints shows exact changes.
    let ckpt_diff = CheckpointStore::diff(repo.path(), &ref1, &ref2, false).expect("ckpt diff");
    assert!(ckpt_diff.contains("base-v3-broken"));
    assert!(ckpt_diff.contains("extra.txt"));
    let parsed_ckpt = parse_unified_diff(&ckpt_diff);
    assert!(parsed_ckpt.iter().any(|f| f.path == "extra.txt"));

    let refs = CheckpointStore::list_refs(repo.path(), None).expect("list refs");
    assert_eq!(refs.len(), 2);

    // Rollback to checkpoint 1!
    CheckpointStore::restore(repo.path(), &ref1).expect("restore ckpt 1");

    assert_eq!(
        fs::read_to_string(repo.path().join("base.txt")).unwrap(),
        "base-v2\n"
    );
    assert_eq!(
        fs::read_to_string(repo.path().join("staged.txt")).unwrap(),
        "staged-v1\n"
    );
    assert_eq!(
        fs::read_to_string(repo.path().join("notes.txt")).unwrap(),
        "note-v1\n"
    );
    assert!(!repo.path().join("extra.txt").exists());
    // Ignored file must still be preserved!
    assert_eq!(
        fs::read_to_string(repo.path().join("debug.log")).unwrap(),
        "ignored log\n"
    );
    // HEAD must not have moved.
    let head_after = run_git(repo.path(), ["rev-parse", "HEAD"])
        .unwrap()
        .stdout_string()
        .trim()
        .to_string();
    assert_eq!(head_before, head_after);

    // Delete refs (including idempotent delete of already-deleted ref).
    CheckpointStore::delete_refs(repo.path(), &[ref1.clone(), ref2]).expect("delete refs");
    CheckpointStore::delete_refs(repo.path(), &[ref1]).expect("idempotent delete");
    assert!(
        CheckpointStore::list_refs(repo.path(), None)
            .expect("list empty")
            .is_empty()
    );
}

#[test]
fn pr_and_issue_json_parsing_and_graceful_fallback() {
    let pr_json = r#"{
        "number": 42,
        "title": "Add Rune diff viewer",
        "url": "https://github.com/org/repo/pull/42",
        "baseRefName": "main",
        "headRefName": "feat/diff-viewer",
        "state": "OPEN",
        "isDraft": true,
        "statusCheckRollup": [
            {"conclusion": "SUCCESS", "status": "COMPLETED"},
            {"conclusion": "", "status": "IN_PROGRESS"}
        ]
    }"#;
    let pr = parse_pr_json(pr_json).expect("parse pr");
    assert_eq!(pr.number, 42);
    assert_eq!(pr.state, "open");
    assert!(pr.is_draft);
    assert_eq!(pr.checks_status.as_deref(), Some("pending"));

    let list_json = format!("[{pr_json}]");
    let prs = parse_pr_list_json(&list_json).expect("parse pr list");
    assert_eq!(prs.len(), 1);

    let issue_json = r#"{
        "number": 7,
        "title": "Crash on empty repo",
        "url": "https://github.com/org/repo/issues/7",
        "state": "OPEN",
        "labels": [{"name": "bug"}, {"name": "windows"}],
        "author": {"login": "alice"}
    }"#;
    let issue = parse_issue_json(issue_json).expect("parse issue");
    assert_eq!(issue.number, 7);
    assert_eq!(issue.labels, vec!["bug", "windows"]);
    assert_eq!(issue.author.as_deref(), Some("alice"));
    assert_eq!(parse_issue_list_json(&format!("[{issue_json}]")).unwrap().len(), 1);

    // Local repo without GitHub remote returns Ok(None) gracefully.
    let repo = init_configured_repo();
    let current = PrService::current_branch_pr(repo.path()).expect("graceful none");
    assert!(current.is_none());
}

#[test]
fn vcs_status_watcher_emits_initial_and_updated_status() {
    let repo = init_configured_repo();
    write_text(repo.path(), "a.txt", "hello\n");
    GitService::commit(repo.path(), "init", Some(&["a.txt".to_string()])).expect("commit");

    let watcher = VcsStatusWatcher::with_intervals(
        Duration::from_millis(200),
        Duration::from_millis(40),
    );
    let sub = watcher.watch(repo.path().to_path_buf());

    let initial = sub
        .recv_timeout(Duration::from_secs(5))
        .expect("initial status");
    assert!(initial.is_repo);
    assert!(initial.files.is_empty());

    write_text(repo.path(), "b.txt", "world\n");
    watcher.trigger_refresh(repo.path());

    let deadline = std::time::Instant::now() + Duration::from_secs(5);
    let mut saw_b = false;
    while std::time::Instant::now() < deadline {
        if let Ok(st) = sub.recv_timeout(Duration::from_millis(300))
            && st.files.iter().any(|f| f.path == "b.txt")
        {
            saw_b = true;
            break;
        }
    }
    assert!(saw_b, "expected VcsStatusWatcher to emit status containing b.txt");
}

#[test]
fn diff_file_contents_rejects_path_traversal_and_worktree_strips_verbatim_prefix() {
    let repo = init_configured_repo();
    write_text(repo.path(), "ok.txt", "safe\n");
    GitService::commit(repo.path(), "init", Some(&["ok.txt".to_string()])).expect("commit");

    let err = GitService::diff_file_contents(
        repo.path(),
        DiffSourceKind::WorkingTree,
        None,
        None,
        "ok.txt",
        "../../outside.txt",
    )
    .unwrap_err();
    assert!(matches!(err, crate::git::GitError::InvalidArgument(_)));

    let wt_parent = TempDir::new().expect("wt parent");
    let wt_dir = wt_parent.path().join("wt-clean-path");
    let info = GitService::create_worktree(repo.path(), "feat/clean-wt", None, &wt_dir)
        .expect("create worktree");
    assert!(
        !info.path.to_string_lossy().starts_with(r"\\?\"),
        "worktree path must not carry Windows verbatim prefix: {:?}",
        info.path
    );
    GitService::remove_worktree(repo.path(), &info.path, true).expect("remove worktree");
}
