//! Git integration.
//!
//! Read-only inspection (status, diff, log) is allowed under the `git`
//! capability. Anything that changes history or talks to a remote — commit,
//! push, reset, branch deletion — needs the separate `git_write` capability,
//! so the user can approve those individually.
//!
//! XELOXY never pushes on its own.

use std::path::Path;

use serde::{Deserialize, Serialize};
use xeloxy_core::{HideConsole, XeloxyError};
use xeloxy_security::exec::{self, ApprovedCommand, CommandPolicy};
use xeloxy_security::fsguard::WorkspaceGuard;
use xeloxy_security::permissions::{Capability, Decision, PermissionSet};

/// Result of a Git operation that can be refused by policy.
pub type GitResult<T> = std::result::Result<T, GitDenied>;

/// One file in the Git status.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct GitFile {
    /// Path relative to the repository root.
    pub path: String,
    /// The two-character porcelain status code, e.g. ` M` or `A `.
    pub code: String,
    /// A readable label, e.g. `modified`, `added`, `untracked`.
    pub label: String,
}

/// The state of a repository.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct GitStatus {
    /// Whether the folder is a Git repository at all.
    pub is_repo: bool,
    /// The current branch, when there is one.
    #[serde(default)]
    pub branch: Option<String>,
    /// The tracked upstream branch.
    #[serde(default)]
    pub upstream: Option<String>,
    /// Commits ahead of the upstream.
    #[serde(default)]
    pub ahead: u32,
    /// Commits behind the upstream.
    #[serde(default)]
    pub behind: u32,
    /// Files staged for commit.
    #[serde(default)]
    pub staged: Vec<GitFile>,
    /// Tracked files with uncommitted changes.
    #[serde(default)]
    pub modified: Vec<GitFile>,
    /// Files Git does not track yet.
    #[serde(default)]
    pub untracked: Vec<GitFile>,
    /// Files with merge conflicts.
    #[serde(default)]
    pub conflicted: Vec<GitFile>,
}

impl GitStatus {
    /// Whether the working tree has no changes at all.
    pub fn is_clean(&self) -> bool {
        self.staged.is_empty()
            && self.modified.is_empty()
            && self.untracked.is_empty()
            && self.conflicted.is_empty()
    }

    /// Every changed file, in one list.
    pub fn all_changed(&self) -> Vec<&GitFile> {
        self.staged
            .iter()
            .chain(self.modified.iter())
            .chain(self.untracked.iter())
            .chain(self.conflicted.iter())
            .collect()
    }
}

/// One commit in the history.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct GitCommit {
    pub hash: String,
    pub author: String,
    /// Epoch seconds of the commit date.
    pub date: i64,
    pub subject: String,
}

/// A Git operation that was refused.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum GitDenied {
    /// The capability is denied by policy.
    Denied(Capability),
    /// The capability needs user approval.
    NeedsApproval(Capability),
    /// The folder is not a Git repository.
    NotARepository,
    /// The Git executable is not available.
    GitMissing,
    /// The command failed.
    Failed(String),
}

impl std::fmt::Display for GitDenied {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            GitDenied::Denied(cap) => write!(f, "{} is denied by policy", cap.as_str()),
            GitDenied::NeedsApproval(cap) => {
                write!(f, "{} requires user approval", cap.as_str())
            }
            GitDenied::NotARepository => write!(f, "this folder is not a Git repository"),
            GitDenied::GitMissing => write!(f, "the `git` executable was not found"),
            GitDenied::Failed(reason) => write!(f, "git failed: {reason}"),
        }
    }
}

impl From<GitDenied> for XeloxyError {
    fn from(value: GitDenied) -> Self {
        XeloxyError::config(value.to_string())
    }
}

/// Git operations scoped to one repository.
#[derive(Debug, Clone)]
pub struct GitService {
    guard: WorkspaceGuard,
    permissions: PermissionSet,
    policy: CommandPolicy,
}

impl GitService {
    /// Create a service for a folder. The folder does not have to be a repo.
    pub fn new(root: impl AsRef<Path>, permissions: PermissionSet) -> Self {
        let root = root.as_ref();
        Self {
            guard: WorkspaceGuard::new(root),
            permissions,
            policy: CommandPolicy::default(),
        }
    }

    /// Whether the folder is inside a Git repository.
    pub fn detect(root: impl AsRef<Path>) -> bool {
        let root = root.as_ref();
        if root.join(".git").exists() {
            return true;
        }
        // A worktree or a subfolder: ask Git itself.
        std::process::Command::new("git")
            .arg("rev-parse")
            .arg("--is-inside-work-tree")
            .current_dir(root)
            .stdout(std::process::Stdio::null())
            .stderr(std::process::Stdio::null())
            // The desktop shell asks this while it is drawing; Git must
            // not open a console window.
            .hide_console()
            .status()
            .map(|s| s.success())
            .unwrap_or(false)
    }

    /// The repository root.
    pub fn root(&self) -> &Path {
        self.guard.root()
    }

    /// Read the repository status.
    pub async fn status(&self) -> GitResult<GitStatus> {
        self.require(Capability::Git)?;
        let output = self
            .git(&[
                "status".to_string(),
                "--porcelain=v1".to_string(),
                "--branch".to_string(),
            ])
            .await?;
        Ok(parse_status(&output.stdout))
    }

    /// Show a diff.
    ///
    /// With no path the whole working tree is diffed; with `staged` the index
    /// is diffed instead.
    pub async fn diff(&self, path: Option<&str>, staged: bool) -> GitResult<String> {
        self.require(Capability::Git)?;
        let mut args = vec!["diff".to_string()];
        if staged {
            args.push("--cached".to_string());
        }
        if let Some(path) = path {
            args.push("--".to_string());
            args.push(path.to_string());
        }
        let output = self.git(&args).await?;
        Ok(output.stdout)
    }

    /// Show the history.
    pub async fn log(&self, limit: usize) -> GitResult<Vec<GitCommit>> {
        self.require(Capability::Git)?;
        let output = self
            .git(&[
                "log".to_string(),
                format!("-{limit}"),
                "--pretty=format:%H%x1f%an%x1f%at%x1f%s".to_string(),
            ])
            .await?;
        Ok(parse_log(&output.stdout))
    }

    /// Stage files.
    pub async fn stage(&self, paths: &[String]) -> GitResult<()> {
        self.require(Capability::GitWrite)?;
        if paths.is_empty() {
            return Err(GitDenied::Failed("no files given".to_string()));
        }
        let mut args = vec!["add".to_string(), "--".to_string()];
        args.extend(paths.iter().cloned());
        self.git(&args).await?;
        Ok(())
    }

    /// Unstage files.
    pub async fn unstage(&self, paths: &[String]) -> GitResult<()> {
        self.require(Capability::GitWrite)?;
        if paths.is_empty() {
            return Err(GitDenied::Failed("no files given".to_string()));
        }
        let mut args = vec![
            "restore".to_string(),
            "--staged".to_string(),
            "--".to_string(),
        ];
        args.extend(paths.iter().cloned());
        self.git(&args).await?;
        Ok(())
    }

    /// Commit staged changes.
    pub async fn commit(&self, message: &str) -> GitResult<String> {
        self.require(Capability::GitWrite)?;
        if message.trim().is_empty() {
            return Err(GitDenied::Failed("commit message is empty".to_string()));
        }
        let output = self
            .git(&["commit".to_string(), "-m".to_string(), message.to_string()])
            .await?;
        Ok(output.stdout.trim().to_string())
    }

    /// Check a capability, returning the refusal when it is not granted.
    fn require(&self, capability: Capability) -> GitResult<()> {
        match self.permissions.decide(capability).decision {
            Decision::Allow => Ok(()),
            Decision::Deny => Err(GitDenied::Denied(capability)),
            Decision::NeedsApproval => Err(GitDenied::NeedsApproval(capability)),
        }
    }

    /// Run a Git command inside the repository.
    ///
    /// The command always runs with the repository as its working directory,
    /// so it cannot reach outside the project.
    async fn git(&self, args: &[String]) -> GitResult<exec::CommandOutcome> {
        let outcome = exec::run(
            ApprovedCommand {
                program: "git".to_string(),
                args: args.to_vec(),
                working_dir: self.guard.root().to_path_buf(),
                stdin: None,
                env: Vec::new(),
            },
            &self.policy,
        )
        .await
        .map_err(|e| {
            if e.kind() == std::io::ErrorKind::NotFound {
                GitDenied::GitMissing
            } else {
                GitDenied::Failed(e.to_string())
            }
        })?;

        if outcome.exit_code != Some(0) {
            let reason = if outcome.stderr.trim().is_empty() {
                outcome.stdout.trim().to_string()
            } else {
                outcome.stderr.trim().to_string()
            };
            return Err(GitDenied::Failed(reason));
        }
        Ok(outcome)
    }
}

/// Parse `git status --porcelain=v1 --branch` output.
pub fn parse_status(raw: &str) -> GitStatus {
    let mut status = GitStatus {
        is_repo: true,
        branch: None,
        upstream: None,
        ahead: 0,
        behind: 0,
        staged: Vec::new(),
        modified: Vec::new(),
        untracked: Vec::new(),
        conflicted: Vec::new(),
    };

    for line in raw.lines() {
        if let Some(rest) = line.strip_prefix("## ") {
            parse_branch(rest, &mut status);
            continue;
        }
        if line.len() < 3 {
            continue;
        }
        let code = &line[..2];
        let path = line[3..].trim().to_string();
        let index = code.chars().next().unwrap_or(' ');
        let worktree = code.chars().nth(1).unwrap_or(' ');

        if index == 'U' || worktree == 'U' {
            status.conflicted.push(GitFile {
                path,
                code: code.to_string(),
                label: "conflicted".to_string(),
            });
            continue;
        }
        if code == "??" {
            status.untracked.push(GitFile {
                path,
                code: code.to_string(),
                label: "untracked".to_string(),
            });
            continue;
        }
        if index != ' ' && index != '?' {
            status.staged.push(GitFile {
                path: path.clone(),
                code: code.to_string(),
                label: label_for(index),
            });
        }
        if worktree != ' ' && worktree != '?' {
            status.modified.push(GitFile {
                path,
                code: code.to_string(),
                label: label_for(worktree),
            });
        }
    }
    status
}

fn parse_branch(raw: &str, status: &mut GitStatus) {
    let mut rest = raw;
    if rest.starts_with("HEAD (no branch)") {
        status.branch = None;
        return;
    }
    if let Some((branch, upstream_raw)) = rest.split_once("...") {
        status.branch = Some(branch.to_string());
        let upstream = upstream_raw
            .split('[')
            .next()
            .unwrap_or(upstream_raw)
            .trim();
        if !upstream.is_empty() {
            status.upstream = Some(upstream.to_string());
        }
        rest = upstream_raw;
    } else {
        status.branch = Some(rest.split('[').next().unwrap_or(rest).trim().to_string());
        return;
    }
    if let Some(index) = rest.find('[') {
        let counters = &rest[index + 1..];
        for part in counters.split(',') {
            let part = part.trim();
            if let Some(value) = part.strip_prefix("ahead ") {
                status.ahead = value.trim().trim_end_matches(']').parse().unwrap_or(0);
            } else if let Some(value) = part.strip_prefix("behind ") {
                status.behind = value.trim().trim_end_matches(']').parse().unwrap_or(0);
            }
        }
    }
}

fn label_for(code: char) -> String {
    match code {
        'M' => "modified",
        'A' => "added",
        'D' => "deleted",
        'R' => "renamed",
        'C' => "copied",
        'T' => "type changed",
        _ => "changed",
    }
    .to_string()
}

/// Parse `git log` output produced with the field separator above.
pub fn parse_log(raw: &str) -> Vec<GitCommit> {
    raw.lines()
        .filter(|line| !line.trim().is_empty())
        .filter_map(|line| {
            let mut parts = line.split('\u{1f}');
            let hash = parts.next()?.to_string();
            let author = parts.next().unwrap_or("").to_string();
            let date = parts.next().unwrap_or("0").parse().unwrap_or(0);
            let subject = parts.next().unwrap_or("").to_string();
            Some(GitCommit {
                hash,
                author,
                date,
                subject,
            })
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_branch_and_counters() {
        let raw = "## main...origin/main [ahead 2, behind 1]\n";
        let status = parse_status(raw);
        assert_eq!(status.branch.as_deref(), Some("main"));
        assert_eq!(status.upstream.as_deref(), Some("origin/main"));
        assert_eq!(status.ahead, 2);
        assert_eq!(status.behind, 1);
    }

    #[test]
    fn parses_a_branch_without_upstream() {
        let status = parse_status("## feature/new\n");
        assert_eq!(status.branch.as_deref(), Some("feature/new"));
        assert!(status.upstream.is_none());
    }

    #[test]
    fn classifies_staged_modified_and_untracked() {
        let raw = "## main\nA  added.txt\n M changed.txt\n?? new.txt\n";
        let status = parse_status(raw);
        assert_eq!(status.staged.len(), 1);
        assert_eq!(status.staged[0].path, "added.txt");
        assert_eq!(status.staged[0].label, "added");
        assert_eq!(status.modified.len(), 1);
        assert_eq!(status.modified[0].path, "changed.txt");
        assert_eq!(status.untracked.len(), 1);
        assert_eq!(status.untracked[0].path, "new.txt");
        assert!(!status.is_clean());
    }

    #[test]
    fn classifies_conflicts() {
        let raw = "## main\nUU both.txt\n";
        let status = parse_status(raw);
        assert_eq!(status.conflicted.len(), 1);
        assert_eq!(status.conflicted[0].label, "conflicted");
    }

    #[test]
    fn clean_repository_reports_clean() {
        let status = parse_status("## main\n");
        assert!(status.is_clean());
    }

    #[test]
    fn parses_log_entries() {
        let raw = "abc123\u{1f}Sajjad\u{1f}1700000000\u{1f}Initial commit\n";
        let commits = parse_log(raw);
        assert_eq!(commits.len(), 1);
        assert_eq!(commits[0].hash, "abc123");
        assert_eq!(commits[0].author, "Sajjad");
        assert_eq!(commits[0].subject, "Initial commit");
    }

    #[tokio::test]
    async fn commit_requires_the_git_write_capability() {
        let dir = tempfile::tempdir().unwrap();
        let svc = GitService::new(dir.path(), PermissionSet::default_agent());
        let err = svc.commit("nope").await.unwrap_err();
        assert_eq!(err, GitDenied::NeedsApproval(Capability::GitWrite));
    }

    #[tokio::test]
    async fn read_only_permissions_deny_commits() {
        let dir = tempfile::tempdir().unwrap();
        let svc = GitService::new(dir.path(), PermissionSet::read_only());
        let err = svc.commit("nope").await.unwrap_err();
        assert_eq!(err, GitDenied::Denied(Capability::GitWrite));
    }

    #[tokio::test]
    async fn empty_commit_message_is_refused() {
        let dir = tempfile::tempdir().unwrap();
        let mut perms = PermissionSet::default_agent();
        perms.grant(Capability::GitWrite);
        let svc = GitService::new(dir.path(), perms);
        assert!(matches!(svc.commit("   ").await, Err(GitDenied::Failed(_))));
    }

    #[tokio::test]
    async fn staging_requires_the_git_write_capability() {
        let dir = tempfile::tempdir().unwrap();
        let svc = GitService::new(dir.path(), PermissionSet::default_agent());
        let err = svc.stage(&["a.txt".to_string()]).await.unwrap_err();
        assert_eq!(err, GitDenied::NeedsApproval(Capability::GitWrite));
    }
}
