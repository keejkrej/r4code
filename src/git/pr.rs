use std::path::Path;

use serde_json::Value;

use crate::git::runner::run_gh;
use crate::git::types::{GitError, IssueSummary, PullRequestSummary};

const PR_JSON_FIELDS: &str =
    "number,title,url,baseRefName,headRefName,state,isDraft,statusCheckRollup";
const ISSUE_JSON_FIELDS: &str = "number,title,url,state,labels,author";

/// GitHub CLI (`gh`) integration for Pull Requests and Issues with graceful fallback when `gh` is absent.
pub struct PrService;

impl PrService {
    /// Checks whether the `gh` executable is available on PATH.
    pub fn is_gh_available(cwd: &Path) -> bool {
        run_gh(cwd, ["--version"]).is_ok()
    }

    /// Returns the PR associated with the current branch, or `Ok(None)` if `gh` is missing or no PR exists.
    pub fn current_branch_pr(cwd: &Path) -> Result<Option<PullRequestSummary>, GitError> {
        match run_gh(cwd, ["pr", "view", "--json", PR_JSON_FIELDS]) {
            Ok(out) => {
                let pr = parse_pr_json(&out.stdout_string())?;
                Ok(Some(pr))
            }
            Err(GitError::Unavailable(_)) => Ok(None),
            Err(GitError::CommandFailed { stderr, .. }) => {
                let lower = stderr.to_ascii_lowercase();
                if lower.contains("no pull requests found")
                    || lower.contains("not a git repository")
                    || lower.contains("could not resolve to a pullrequest")
                    || lower.contains("no open pull requests")
                    || lower.contains("not logged into")
                    || lower.contains("no git remotes")
                    || lower.contains("none of the git remotes")
                {
                    Ok(None)
                } else {
                    Err(GitError::CommandFailed {
                        command: "gh pr view".to_string(),
                        code: None,
                        stderr,
                    })
                }
            }
            Err(other) => Err(other),
        }
    }

    /// Lists PRs in the repository. Returns `Err(GitError::Unavailable)` when `gh` is missing.
    pub fn list_prs(
        cwd: &Path,
        state: &str,
        limit: usize,
    ) -> Result<Vec<PullRequestSummary>, GitError> {
        let effective_state = if state.trim().is_empty() {
            "open"
        } else {
            state.trim()
        };
        let cap = if limit == 0 { 30 } else { limit.min(200) };
        let cap_str = cap.to_string();

        let out = run_gh(
            cwd,
            [
                "pr",
                "list",
                "--state",
                effective_state,
                "--limit",
                &cap_str,
                "--json",
                PR_JSON_FIELDS,
            ],
        )?;
        parse_pr_list_json(&out.stdout_string())
    }

    /// Views a single PR by number.
    pub fn view_pr(cwd: &Path, number: u64) -> Result<PullRequestSummary, GitError> {
        let num_str = number.to_string();
        let out = run_gh(cwd, ["pr", "view", &num_str, "--json", PR_JSON_FIELDS])?;
        parse_pr_json(&out.stdout_string())
    }

    /// Creates a new PR for the current branch using `gh pr create`.
    pub fn create_pr(
        cwd: &Path,
        title: &str,
        body: &str,
        base: Option<&str>,
        draft: bool,
    ) -> Result<PullRequestSummary, GitError> {
        if title.trim().is_empty() {
            return Err(GitError::InvalidArgument(
                "PR title cannot be empty".to_string(),
            ));
        }

        let mut args = vec![
            "pr".to_string(),
            "create".to_string(),
            "--title".to_string(),
            title.to_string(),
            "--body".to_string(),
            body.to_string(),
        ];
        if let Some(b) = base.filter(|s| !s.trim().is_empty()) {
            args.push("--base".to_string());
            args.push(b.trim().to_string());
        }
        if draft {
            args.push("--draft".to_string());
        }

        let out = run_gh(cwd, &args)?;
        let url = out.stdout_string().trim().to_string();

        // Try fetching the created PR metadata via `gh pr view`.
        if let Ok(Some(summary)) = Self::current_branch_pr(cwd) {
            return Ok(summary);
        }

        // Fallback summary parsed from URL if view didn't return immediately.
        let number = url
            .rsplit('/')
            .next()
            .and_then(|s| s.parse::<u64>().ok())
            .unwrap_or(0);

        Ok(PullRequestSummary {
            number,
            title: title.to_string(),
            url,
            base_branch: base.unwrap_or("").to_string(),
            head_branch: String::new(),
            state: "open".to_string(),
            is_draft: draft,
            checks_status: None,
        })
    }

    /// Lists GitHub issues via `gh issue list`.
    pub fn list_issues(
        cwd: &Path,
        state: &str,
        limit: usize,
    ) -> Result<Vec<IssueSummary>, GitError> {
        let effective_state = if state.trim().is_empty() {
            "open"
        } else {
            state.trim()
        };
        let cap = if limit == 0 { 30 } else { limit.min(200) };
        let cap_str = cap.to_string();

        let out = run_gh(
            cwd,
            [
                "issue",
                "list",
                "--state",
                effective_state,
                "--limit",
                &cap_str,
                "--json",
                ISSUE_JSON_FIELDS,
            ],
        )?;
        parse_issue_list_json(&out.stdout_string())
    }

    /// Views a single GitHub issue by number.
    pub fn view_issue(cwd: &Path, number: u64) -> Result<IssueSummary, GitError> {
        let num_str = number.to_string();
        let out = run_gh(cwd, ["issue", "view", &num_str, "--json", ISSUE_JSON_FIELDS])?;
        parse_issue_json(&out.stdout_string())
    }

    /// Creates a new GitHub issue via `gh issue create`.
    pub fn create_issue(
        cwd: &Path,
        title: &str,
        body: &str,
        labels: &[String],
    ) -> Result<IssueSummary, GitError> {
        if title.trim().is_empty() {
            return Err(GitError::InvalidArgument(
                "issue title cannot be empty".to_string(),
            ));
        }
        let mut args = vec![
            "issue".to_string(),
            "create".to_string(),
            "--title".to_string(),
            title.to_string(),
            "--body".to_string(),
            body.to_string(),
        ];
        for label in labels {
            let trimmed = label.trim();
            if !trimmed.is_empty() {
                args.push("--label".to_string());
                args.push(trimmed.to_string());
            }
        }
        let out = run_gh(cwd, &args)?;
        let url = out.stdout_string().trim().to_string();
        let number = url
            .rsplit('/')
            .next()
            .and_then(|s| s.parse::<u64>().ok())
            .unwrap_or(0);

        if number > 0
            && let Ok(summary) = Self::view_issue(cwd, number)
        {
            return Ok(summary);
        }

        Ok(IssueSummary {
            number,
            title: title.to_string(),
            url,
            state: "open".to_string(),
            labels: labels.to_vec(),
            author: None,
        })
    }
}

pub(crate) fn parse_pr_json(raw: &str) -> Result<PullRequestSummary, GitError> {
    let val: Value = serde_json::from_str(raw)
        .map_err(|e| GitError::ParseError(format!("invalid gh pr JSON: {e}")))?;
    parse_pr_value(&val)
}

pub(crate) fn parse_pr_list_json(raw: &str) -> Result<Vec<PullRequestSummary>, GitError> {
    let val: Value = serde_json::from_str(raw)
        .map_err(|e| GitError::ParseError(format!("invalid gh pr list JSON: {e}")))?;
    let arr = val
        .as_array()
        .ok_or_else(|| GitError::ParseError("expected JSON array for gh pr list".to_string()))?;
    arr.iter().map(parse_pr_value).collect()
}

fn parse_pr_value(val: &Value) -> Result<PullRequestSummary, GitError> {
    let number = val
        .get("number")
        .and_then(Value::as_u64)
        .ok_or_else(|| GitError::ParseError("PR JSON missing number".to_string()))?;
    let title = val
        .get("title")
        .and_then(Value::as_str)
        .unwrap_or("")
        .to_string();
    let url = val
        .get("url")
        .and_then(Value::as_str)
        .unwrap_or("")
        .to_string();
    let base_branch = val
        .get("baseRefName")
        .and_then(Value::as_str)
        .unwrap_or("")
        .to_string();
    let head_branch = val
        .get("headRefName")
        .and_then(Value::as_str)
        .unwrap_or("")
        .to_string();
    let state = val
        .get("state")
        .and_then(Value::as_str)
        .unwrap_or("open")
        .to_ascii_lowercase();
    let is_draft = val
        .get("isDraft")
        .and_then(Value::as_bool)
        .unwrap_or(false);
    let checks_status = summarize_checks(val.get("statusCheckRollup"));

    Ok(PullRequestSummary {
        number,
        title,
        url,
        base_branch,
        head_branch,
        state,
        is_draft,
        checks_status,
    })
}

fn summarize_checks(rollup: Option<&Value>) -> Option<String> {
    let items = rollup?.as_array()?;
    if items.is_empty() {
        return None;
    }

    let mut any_pending = false;
    let mut any_failing = false;
    let mut any_passing = false;

    for item in items {
        let conclusion = item
            .get("conclusion")
            .and_then(Value::as_str)
            .unwrap_or("")
            .to_ascii_uppercase();
        let state = item
            .get("state")
            .and_then(Value::as_str)
            .or_else(|| item.get("status").and_then(Value::as_str))
            .unwrap_or("")
            .to_ascii_uppercase();

        match conclusion.as_str() {
            "FAILURE" | "TIMED_OUT" | "CANCELLED" | "ACTION_REQUIRED" | "STARTUP_FAILURE" => {
                any_failing = true;
            }
            "SUCCESS" | "NEUTRAL" | "SKIPPED" => {
                any_passing = true;
            }
            "" => match state.as_str() {
                "FAILURE" | "ERROR" => any_failing = true,
                "SUCCESS" => any_passing = true,
                "PENDING" | "QUEUED" | "IN_PROGRESS" | "EXPECTED" => any_pending = true,
                _ => {}
            },
            _ => any_pending = true,
        }
    }

    if any_failing {
        Some("failing".to_string())
    } else if any_pending {
        Some("pending".to_string())
    } else if any_passing {
        Some("passing".to_string())
    } else {
        None
    }
}

pub(crate) fn parse_issue_json(raw: &str) -> Result<IssueSummary, GitError> {
    let val: Value = serde_json::from_str(raw)
        .map_err(|e| GitError::ParseError(format!("invalid gh issue JSON: {e}")))?;
    parse_issue_value(&val)
}

pub(crate) fn parse_issue_list_json(raw: &str) -> Result<Vec<IssueSummary>, GitError> {
    let val: Value = serde_json::from_str(raw)
        .map_err(|e| GitError::ParseError(format!("invalid gh issue list JSON: {e}")))?;
    let arr = val.as_array().ok_or_else(|| {
        GitError::ParseError("expected JSON array for gh issue list".to_string())
    })?;
    arr.iter().map(parse_issue_value).collect()
}

fn parse_issue_value(val: &Value) -> Result<IssueSummary, GitError> {
    let number = val
        .get("number")
        .and_then(Value::as_u64)
        .ok_or_else(|| GitError::ParseError("issue JSON missing number".to_string()))?;
    let title = val
        .get("title")
        .and_then(Value::as_str)
        .unwrap_or("")
        .to_string();
    let url = val
        .get("url")
        .and_then(Value::as_str)
        .unwrap_or("")
        .to_string();
    let state = val
        .get("state")
        .and_then(Value::as_str)
        .unwrap_or("open")
        .to_ascii_lowercase();
    let labels = val
        .get("labels")
        .and_then(Value::as_array)
        .map(|arr| {
            arr.iter()
                .filter_map(|item| {
                    item.get("name")
                        .and_then(Value::as_str)
                        .or_else(|| item.as_str())
                        .map(|s| s.to_string())
                })
                .collect()
        })
        .unwrap_or_default();
    let author = val
        .get("author")
        .and_then(|a| a.get("login").and_then(Value::as_str).or_else(|| a.as_str()))
        .map(|s| s.to_string());

    Ok(IssueSummary {
        number,
        title,
        url,
        state,
        labels,
        author,
    })
}
