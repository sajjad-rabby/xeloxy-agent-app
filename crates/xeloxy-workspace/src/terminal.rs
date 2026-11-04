//! Integrated terminal sessions.
//!
//! A terminal session is bound to a project root. Commands never run from a
//! raw string: the program and arguments are validated against the command
//! policy and the permission set first, and the working directory is forced
//! inside the project.

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use serde::{Deserialize, Serialize};
use tokio::sync::mpsc;
use tokio_util::sync::CancellationToken;
use xeloxy_core::XeloxyError;
use xeloxy_security::exec::{self, ApprovedCommand, CommandOutcome, CommandPolicy, StreamChunk};
use xeloxy_security::fsguard::WorkspaceGuard;
use xeloxy_security::permissions::{Capability, PermissionSet};

/// Result of a terminal operation that can be refused by policy.
pub type TerminalResult<T> = std::result::Result<T, TerminalDenied>;

/// The state of a terminal session.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "state", rename_all = "snake_case")]
pub enum TerminalState {
    /// Ready for a command.
    Idle,
    /// A command is running.
    Running,
    /// The last command finished with this exit code.
    Exited { code: Option<i32> },
    /// The last command failed to start.
    Failed { reason: String },
    /// The last command was cancelled.
    Cancelled,
}

/// One terminal session.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct TerminalSession {
    /// Stable session id.
    pub id: String,
    /// The project this session belongs to.
    pub project_id: String,
    /// Working directory, relative to the project root.
    pub cwd: String,
    pub state: TerminalState,
    /// Epoch milliseconds when the session was opened.
    pub created_at: i64,
    /// Number of commands run in this session.
    #[serde(default)]
    pub commands_run: u64,
}

impl TerminalSession {
    fn new(project_id: &str, cwd: &str) -> Self {
        Self {
            id: format!("trm_{}", uuid::Uuid::new_v4().simple()),
            project_id: project_id.to_string(),
            cwd: cwd.to_string(),
            state: TerminalState::Idle,
            created_at: chrono::Utc::now().timestamp_millis(),
            commands_run: 0,
        }
    }
}

/// A command that was refused before it ran.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum TerminalDenied {
    /// The capability is denied by policy.
    Denied(Capability),
    /// The capability needs user approval.
    NeedsApproval(Capability),
    /// The command matched a blocked pattern.
    Blocked(String),
    /// The working directory is outside the project.
    OutsideProject,
    /// The command was empty.
    Empty,
    /// The session does not exist.
    SessionNotFound(String),
    /// An I/O error stopped the command.
    Io(String),
}

impl std::fmt::Display for TerminalDenied {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            TerminalDenied::Denied(cap) => write!(f, "{} is denied by policy", cap.as_str()),
            TerminalDenied::NeedsApproval(cap) => {
                write!(f, "{} requires user approval", cap.as_str())
            }
            TerminalDenied::Blocked(pattern) => {
                write!(f, "command matched blocked pattern `{pattern}`")
            }
            TerminalDenied::OutsideProject => write!(f, "working directory is outside the project"),
            TerminalDenied::Empty => write!(f, "command is empty"),
            TerminalDenied::SessionNotFound(id) => write!(f, "terminal session {id} not found"),
            TerminalDenied::Io(reason) => write!(f, "terminal error: {reason}"),
        }
    }
}

impl From<TerminalDenied> for XeloxyError {
    fn from(value: TerminalDenied) -> Self {
        XeloxyError::config(value.to_string())
    }
}

/// A running command, kept so it can be cancelled.
struct Running {
    cancel: CancellationToken,
}

/// Manages the terminal sessions of one project.
#[derive(Clone)]
pub struct TerminalManager {
    guard: Arc<WorkspaceGuard>,
    project_id: String,
    permissions: Arc<PermissionSet>,
    policy: Arc<CommandPolicy>,
    sessions: Arc<std::sync::Mutex<HashMap<String, TerminalSession>>>,
    running: Arc<std::sync::Mutex<HashMap<String, Running>>>,
}

impl TerminalManager {
    /// Create a manager for a project root.
    pub fn new(
        project_id: impl Into<String>,
        root: impl AsRef<Path>,
        permissions: PermissionSet,
        policy: CommandPolicy,
    ) -> Self {
        Self {
            guard: Arc::new(WorkspaceGuard::new(root)),
            project_id: project_id.into(),
            permissions: Arc::new(permissions),
            policy: Arc::new(policy),
            sessions: Arc::new(std::sync::Mutex::new(HashMap::new())),
            running: Arc::new(std::sync::Mutex::new(HashMap::new())),
        }
    }

    /// Open a new session rooted at the project.
    pub fn open_session(&self, cwd: &str) -> TerminalResult<TerminalSession> {
        let session = TerminalSession::new(&self.project_id, cwd);
        self.sessions
            .lock()
            .expect("terminal sessions")
            .insert(session.id.clone(), session.clone());
        Ok(session)
    }

    /// Every session.
    pub fn sessions(&self) -> Vec<TerminalSession> {
        let mut list: Vec<TerminalSession> = self
            .sessions
            .lock()
            .expect("terminal sessions")
            .values()
            .cloned()
            .collect();
        list.sort_by_key(|s| s.created_at);
        list
    }

    /// Look a session up.
    pub fn session(&self, id: &str) -> Option<TerminalSession> {
        self.sessions
            .lock()
            .expect("terminal sessions")
            .get(id)
            .cloned()
    }

    /// Close a session, cancelling anything still running in it.
    pub fn close_session(&self, id: &str) -> xeloxy_core::Result<()> {
        self.cancel(id);
        self.sessions
            .lock()
            .expect("terminal sessions")
            .remove(id)
            .ok_or_else(|| XeloxyError::NotFound(format!("terminal session {id}")))?;
        Ok(())
    }

    /// Cancel the command running in a session.
    pub fn cancel(&self, id: &str) -> bool {
        let running = self.running.lock().expect("running commands");
        match running.get(id) {
            Some(entry) => {
                entry.cancel.cancel();
                true
            }
            None => false,
        }
    }

    /// Run a command in a session, streaming output to `sink`.
    ///
    /// The command is validated first: an unapproved command never starts.
    pub async fn run(
        &self,
        session_id: &str,
        program: &str,
        args: &[String],
        approved: &[Capability],
        sink: mpsc::UnboundedSender<StreamChunk>,
    ) -> TerminalResult<CommandOutcome> {
        let session = self
            .session(session_id)
            .ok_or_else(|| TerminalDenied::SessionNotFound(session_id.to_string()))?;

        let working_dir = self.resolve_cwd(&session.cwd)?;

        exec::validate(
            &self.permissions,
            &self.policy,
            program,
            args,
            &working_dir,
            &self.guard,
            approved,
        )
        .map_err(|violation| match violation {
            exec::PolicyViolation::Denied(cap) => TerminalDenied::Denied(cap),
            exec::PolicyViolation::NeedsApproval(cap) => TerminalDenied::NeedsApproval(cap),
            exec::PolicyViolation::BlockedPattern(pattern) => TerminalDenied::Blocked(pattern),
            exec::PolicyViolation::OutsideWorkspace => TerminalDenied::OutsideProject,
            exec::PolicyViolation::Empty => TerminalDenied::Empty,
        })?;

        let cancel = CancellationToken::new();
        self.running.lock().expect("running commands").insert(
            session_id.to_string(),
            Running {
                cancel: cancel.clone(),
            },
        );
        self.set_state(session_id, TerminalState::Running);

        let outcome = exec::run_streaming(
            ApprovedCommand {
                program: program.to_string(),
                args: args.to_vec(),
                working_dir,
                stdin: None,
                env: Vec::new(),
            },
            &self.policy,
            sink,
            Some(cancel),
        )
        .await;

        self.running
            .lock()
            .expect("running commands")
            .remove(session_id);

        let outcome = outcome.map_err(|e| TerminalDenied::Io(e.to_string()))?;
        let state = if outcome.cancelled {
            TerminalState::Cancelled
        } else if outcome.timed_out {
            TerminalState::Failed {
                reason: "command timed out".to_string(),
            }
        } else {
            TerminalState::Exited {
                code: outcome.exit_code,
            }
        };
        self.set_state(session_id, state);
        self.bump_commands(session_id);
        Ok(outcome)
    }

    /// Resolve a session's working directory inside the project.
    fn resolve_cwd(&self, cwd: &str) -> TerminalResult<PathBuf> {
        let trimmed = cwd.trim();
        if trimmed.is_empty() || trimmed == "." {
            return Ok(self.guard.root().to_path_buf());
        }
        self.guard
            .resolve(trimmed)
            .map_err(|_| TerminalDenied::OutsideProject)
    }

    fn set_state(&self, id: &str, state: TerminalState) {
        if let Some(session) = self.sessions.lock().expect("terminal sessions").get_mut(id) {
            session.state = state;
        }
    }

    fn bump_commands(&self, id: &str) {
        if let Some(session) = self.sessions.lock().expect("terminal sessions").get_mut(id) {
            session.commands_run += 1;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn manager() -> (tempfile::TempDir, TerminalManager) {
        let dir = tempfile::tempdir().unwrap();
        let mgr = TerminalManager::new(
            "prj_test",
            dir.path(),
            PermissionSet::default_agent(),
            CommandPolicy::default(),
        );
        (dir, mgr)
    }

    #[tokio::test]
    async fn session_starts_idle() {
        let (_dir, mgr) = manager();
        let session = mgr.open_session("").unwrap();
        assert_eq!(session.state, TerminalState::Idle);
        assert_eq!(mgr.sessions().len(), 1);
    }

    #[tokio::test]
    async fn shell_needs_approval_before_running() {
        let (_dir, mgr) = manager();
        let session = mgr.open_session("").unwrap();
        let (tx, _rx) = mpsc::unbounded_channel();
        let err = mgr
            .run(
                &session.id,
                "cmd",
                &["/C".into(), "echo hi".into()],
                &[],
                tx,
            )
            .await
            .unwrap_err();
        assert_eq!(err, TerminalDenied::NeedsApproval(Capability::Shell));
    }

    #[tokio::test]
    async fn approved_command_runs_and_reports_exit_code() {
        let (_dir, mgr) = manager();
        let session = mgr.open_session("").unwrap();
        let (tx, mut rx) = mpsc::unbounded_channel();
        let outcome = mgr
            .run(
                &session.id,
                "cmd",
                &["/C".into(), "echo terminal-ok".into()],
                &[Capability::Shell],
                tx,
            )
            .await
            .unwrap();
        assert_eq!(outcome.exit_code, Some(0));
        assert!(outcome.stdout.contains("terminal-ok"));

        let mut streamed = String::new();
        while let Ok(chunk) = rx.try_recv() {
            streamed.push_str(&chunk.text);
        }
        assert!(streamed.contains("terminal-ok"));

        let after = mgr.session(&session.id).unwrap();
        assert_eq!(after.state, TerminalState::Exited { code: Some(0) });
        assert_eq!(after.commands_run, 1);
    }

    #[tokio::test]
    async fn working_directory_outside_the_project_is_refused() {
        let (_dir, mgr) = manager();
        let session = mgr.open_session("..").unwrap();
        let (tx, _rx) = mpsc::unbounded_channel();
        let err = mgr
            .run(
                &session.id,
                "cmd",
                &["/C".into(), "echo hi".into()],
                &[Capability::Shell],
                tx,
            )
            .await
            .unwrap_err();
        assert_eq!(err, TerminalDenied::OutsideProject);
    }

    #[tokio::test]
    async fn blocked_executables_are_refused() {
        let (_dir, mgr) = manager();
        let session = mgr.open_session("").unwrap();
        let (tx, _rx) = mpsc::unbounded_channel();
        let err = mgr
            .run(&session.id, "format", &[], &[Capability::Shell], tx)
            .await
            .unwrap_err();
        assert!(matches!(err, TerminalDenied::Blocked(_)));
    }

    #[tokio::test]
    async fn closing_a_session_removes_it() {
        let (_dir, mgr) = manager();
        let session = mgr.open_session("").unwrap();
        mgr.close_session(&session.id).unwrap();
        assert!(mgr.session(&session.id).is_none());
    }
}
