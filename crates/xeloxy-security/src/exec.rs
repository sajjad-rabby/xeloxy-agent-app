//! Policy-checked process execution.
//!
//! Model output is never executed directly. A command must pass through
//! [`CommandPolicy`] first, run with a working directory inside the workspace,
//! under a timeout, with a bounded output size, and with its whole process
//! tree terminated on cancellation.

use std::collections::BTreeSet;
use std::path::{Path, PathBuf};
use std::process::Stdio;
use std::time::Duration;

use serde::{Deserialize, Serialize};
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::process::Command;
use xeloxy_core::HideConsole;

use crate::fsguard::WorkspaceGuard;
use crate::permissions::{Capability, Decision, PermissionSet};

/// A command that failed policy validation.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PolicyViolation {
    /// The capability is denied outright.
    Denied(Capability),
    /// The capability needs user approval and none was given.
    NeedsApproval(Capability),
    /// The working directory is outside the workspace.
    OutsideWorkspace,
    /// The command matched a blocked pattern.
    BlockedPattern(String),
    /// The command is empty.
    Empty,
}

impl std::fmt::Display for PolicyViolation {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            PolicyViolation::Denied(cap) => write!(f, "{} is denied", cap.as_str()),
            PolicyViolation::NeedsApproval(cap) => {
                write!(f, "{} requires user approval", cap.as_str())
            }
            PolicyViolation::OutsideWorkspace => {
                write!(f, "working directory is outside the workspace")
            }
            PolicyViolation::BlockedPattern(p) => {
                write!(f, "command matched blocked pattern `{p}`")
            }
            PolicyViolation::Empty => write!(f, "command is empty"),
        }
    }
}

/// Rules applied to every command before it runs.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CommandPolicy {
    /// Executable names that may never run.
    #[serde(default)]
    pub blocked_executables: BTreeSet<String>,
    /// Substrings that may never appear in a command line.
    #[serde(default)]
    pub blocked_substrings: Vec<String>,
    /// Whether commands may reach the network.
    #[serde(default)]
    pub allow_network: bool,
    /// Whether commands may install or modify the machine.
    #[serde(default)]
    pub allow_install: bool,
    /// Maximum wall-clock runtime.
    #[serde(default = "default_timeout_ms")]
    pub timeout_ms: u64,
    /// Maximum captured stdout+stderr bytes.
    #[serde(default = "default_output_limit")]
    pub output_limit_bytes: usize,
}

fn default_timeout_ms() -> u64 {
    120_000
}

fn default_output_limit() -> usize {
    1_048_576
}

impl Default for CommandPolicy {
    fn default() -> Self {
        Self {
            blocked_executables: [
                "format", "diskpart", "bcdedit", "shutdown", "cipher", "mkfs", "fdisk",
            ]
            .into_iter()
            .map(String::from)
            .collect(),
            blocked_substrings: vec![
                "rm -rf /".to_string(),
                "Remove-Item -Recurse -Force C:\\".to_string(),
                "del /f /s /q C:\\".to_string(),
                "Invoke-Expression".to_string(),
                "iex(".to_string(),
            ],
            allow_network: false,
            allow_install: false,
            timeout_ms: default_timeout_ms(),
            output_limit_bytes: default_output_limit(),
        }
    }
}

/// The result of running a command.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CommandOutcome {
    pub command: String,
    pub exit_code: Option<i32>,
    pub stdout: String,
    pub stderr: String,
    pub truncated: bool,
    pub timed_out: bool,
    /// True when the caller cancelled the command.
    #[serde(default)]
    pub cancelled: bool,
    pub duration_ms: u64,
}

/// A command request that has already passed policy validation.
#[derive(Debug, Clone)]
pub struct ApprovedCommand {
    pub program: String,
    pub args: Vec<String>,
    pub working_dir: PathBuf,
    pub stdin: Option<String>,
    pub env: Vec<(String, String)>,
}

/// Validate a command against the permission set and the command policy.
///
/// `approved` lists capabilities the user has explicitly approved for this
/// call; a capability in `ask` is allowed only when it appears there.
pub fn validate(
    permissions: &PermissionSet,
    policy: &CommandPolicy,
    program: &str,
    args: &[String],
    working_dir: &Path,
    guard: &WorkspaceGuard,
    approved: &[Capability],
) -> Result<(), PolicyViolation> {
    if program.trim().is_empty() {
        return Err(PolicyViolation::Empty);
    }

    let executable = Path::new(program)
        .file_name()
        .map(|n| n.to_string_lossy().to_ascii_lowercase())
        .unwrap_or_else(|| program.to_ascii_lowercase());

    if policy.blocked_executables.contains(&executable) {
        return Err(PolicyViolation::BlockedPattern(executable));
    }

    let joined = format!("{program} {}", args.join(" "));
    for pattern in &policy.blocked_substrings {
        if joined.contains(pattern.as_str()) {
            return Err(PolicyViolation::BlockedPattern(pattern.clone()));
        }
    }

    // The working directory must live inside the workspace.
    if !guard.contains(working_dir) {
        return Err(PolicyViolation::OutsideWorkspace);
    }

    // Shell execution always needs the shell capability.
    let reason = permissions.decide(Capability::Shell);
    match reason.decision {
        Decision::Deny => return Err(PolicyViolation::Denied(Capability::Shell)),
        Decision::NeedsApproval => {
            if !approved.contains(&Capability::Shell) {
                return Err(PolicyViolation::NeedsApproval(Capability::Shell));
            }
        }
        Decision::Allow => {}
    }

    // Network-touching commands need their own capability.
    if touches_network(&executable, args) && !policy.allow_network {
        let reason = permissions.decide(Capability::Network);
        match reason.decision {
            Decision::Deny => return Err(PolicyViolation::Denied(Capability::Network)),
            Decision::NeedsApproval => {
                if !approved.contains(&Capability::Network) {
                    return Err(PolicyViolation::NeedsApproval(Capability::Network));
                }
            }
            Decision::Allow => {}
        }
    }

    // Install-style commands need their own capability.
    if is_install_command(&executable, args) && !policy.allow_install {
        let reason = permissions.decide(Capability::Install);
        match reason.decision {
            Decision::Deny => return Err(PolicyViolation::Denied(Capability::Install)),
            Decision::NeedsApproval => {
                if !approved.contains(&Capability::Install) {
                    return Err(PolicyViolation::NeedsApproval(Capability::Install));
                }
            }
            Decision::Allow => {}
        }
    }

    Ok(())
}

/// Heuristic: does this command reach the network?
fn touches_network(executable: &str, args: &[String]) -> bool {
    const NETWORK_BINARIES: [&str; 10] = [
        "curl", "wget", "ssh", "scp", "sftp", "ftp", "nc", "ncat", "telnet", "git",
    ];
    if NETWORK_BINARIES.contains(&executable) {
        return true;
    }
    // `git push`/`git fetch` reach a remote even though git itself is generic.
    if executable == "git" {
        if let Some(sub) = args.first() {
            if matches!(
                sub.as_str(),
                "push" | "fetch" | "pull" | "clone" | "remote" | "ls-remote"
            ) {
                return true;
            }
        }
    }
    false
}

/// Heuristic: does this command install or modify the machine?
fn is_install_command(executable: &str, args: &[String]) -> bool {
    const INSTALL_BINARIES: [&str; 8] = [
        "npm", "pnpm", "yarn", "pip", "pip3", "cargo", "winget", "choco",
    ];
    if INSTALL_BINARIES.contains(&executable) {
        return true;
    }
    if executable == "cargo" {
        if let Some(sub) = args.first() {
            if matches!(sub.as_str(), "install" | "add" | "update" | "build") {
                return true;
            }
        }
    }
    false
}

/// A chunk of output produced while a command runs.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct StreamChunk {
    /// `stdout` or `stderr`.
    pub stream: String,
    /// The text produced.
    pub text: String,
}

/// Run an approved command with a timeout, output cap and process-tree cleanup.
pub async fn run(
    command: ApprovedCommand,
    policy: &CommandPolicy,
) -> std::io::Result<CommandOutcome> {
    let (sink, _receiver) = tokio::sync::mpsc::unbounded_channel();
    run_streaming(command, policy, sink, None).await
}

/// Run an approved command, streaming output as it arrives.
///
/// `sink` receives every chunk of stdout and stderr while the command runs.
/// `cancel` lets the caller stop the command; the whole process tree is
/// terminated, not just the direct child.
pub async fn run_streaming(
    command: ApprovedCommand,
    policy: &CommandPolicy,
    sink: tokio::sync::mpsc::UnboundedSender<StreamChunk>,
    cancel: Option<tokio_util::sync::CancellationToken>,
) -> std::io::Result<CommandOutcome> {
    let started = std::time::Instant::now();
    let display = format!("{} {}", command.program, command.args.join(" "));

    let mut cmd = Command::new(&command.program);
    cmd.args(&command.args)
        .current_dir(&command.working_dir)
        .stdin(if command.stdin.is_some() {
            Stdio::piped()
        } else {
            Stdio::null()
        })
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .kill_on_drop(true)
        // The output is captured, so the person never needs a window for
        // it. A desktop application must not flash one.
        .hide_console();

    for (key, value) in &command.env {
        cmd.env(key, value);
    }

    let mut child = cmd.spawn()?;

    if let Some(input) = &command.stdin {
        if let Some(mut stdin) = child.stdin.take() {
            let _ = stdin.write_all(input.as_bytes()).await;
            let _ = stdin.shutdown().await;
        }
    }

    let mut stdout_pipe = child.stdout.take();
    let mut stderr_pipe = child.stderr.take();

    let limit = policy.output_limit_bytes;
    let stdout_task = read_stream(stdout_pipe.take(), "stdout", limit, sink.clone());
    let stderr_task = read_stream(stderr_pipe.take(), "stderr", limit, sink);

    // Read both pipes concurrently on their own tasks so a full pipe buffer
    // can never block the child.
    let stdout_handle = tokio::spawn(stdout_task);
    let stderr_handle = tokio::spawn(stderr_task);

    let timeout = Duration::from_millis(policy.timeout_ms);
    let mut timed_out = false;
    let mut cancelled = false;

    let status = match cancel {
        Some(token) => {
            tokio::select! {
                result = tokio::time::timeout(timeout, child.wait()) => match result {
                    Ok(Ok(status)) => Some(status),
                    Ok(Err(_)) => None,
                    Err(_) => {
                        timed_out = true;
                        terminate_tree(&mut child).await;
                        child.wait().await.ok()
                    }
                },
                _ = token.cancelled() => {
                    cancelled = true;
                    terminate_tree(&mut child).await;
                    child.wait().await.ok()
                }
            }
        }
        None => match tokio::time::timeout(timeout, child.wait()).await {
            Ok(Ok(status)) => Some(status),
            Ok(Err(_)) => None,
            Err(_) => {
                timed_out = true;
                terminate_tree(&mut child).await;
                child.wait().await.ok()
            }
        },
    };

    // After the child is gone the pipes close, so the readers finish. Bound
    // the wait so a wedged handle cannot hang the caller.
    let stdout_buf = tokio::time::timeout(Duration::from_secs(5), stdout_handle)
        .await
        .ok()
        .and_then(|joined| joined.ok())
        .unwrap_or_default();
    let stderr_buf = tokio::time::timeout(Duration::from_secs(5), stderr_handle)
        .await
        .ok()
        .and_then(|joined| joined.ok())
        .unwrap_or_default();

    let truncated = stdout_buf.len() >= limit || stderr_buf.len() >= limit;

    Ok(CommandOutcome {
        command: display,
        exit_code: status.and_then(|s| s.code()),
        stdout: String::from_utf8_lossy(&stdout_buf).to_string(),
        stderr: String::from_utf8_lossy(&stderr_buf).to_string(),
        truncated,
        timed_out,
        cancelled,
        duration_ms: started.elapsed().as_millis() as u64,
    })
}

/// Read one pipe, forwarding chunks to the sink and keeping the full buffer.
async fn read_stream<R>(
    mut pipe: Option<R>,
    stream: &'static str,
    limit: usize,
    sink: tokio::sync::mpsc::UnboundedSender<StreamChunk>,
) -> Vec<u8>
where
    R: tokio::io::AsyncRead + Unpin,
{
    let mut buf = Vec::new();
    if let Some(mut pipe) = pipe.take() {
        let mut chunk = [0u8; 8192];
        loop {
            match pipe.read(&mut chunk).await {
                Ok(0) | Err(_) => break,
                Ok(n) => {
                    if buf.len() < limit {
                        let take = n.min(limit - buf.len());
                        buf.extend_from_slice(&chunk[..take]);
                        let _ = sink.send(StreamChunk {
                            stream: stream.to_string(),
                            text: String::from_utf8_lossy(&chunk[..take]).to_string(),
                        });
                    }
                }
            }
        }
    }
    buf
}

/// Terminate a child and its descendants.
///
/// On Windows this uses `taskkill /T /F` so the whole tree dies; elsewhere it
/// falls back to killing the direct child.
async fn terminate_tree(child: &mut tokio::process::Child) {
    #[cfg(windows)]
    {
        if let Some(pid) = child.id() {
            let mut killer = Command::new("taskkill");
            killer
                .args(["/PID", &pid.to_string(), "/T", "/F"])
                .stdin(Stdio::null())
                .stdout(Stdio::null())
                .stderr(Stdio::null())
                // The tree is killed from a desktop application, so the
                // helper must not flash a console window.
                .hide_console();
            let _ = killer.status().await;
        }
    }
    #[cfg(not(windows))]
    {
        let _ = child.kill().await;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn guard() -> (tempfile::TempDir, WorkspaceGuard) {
        let dir = tempfile::tempdir().unwrap();
        let guard = WorkspaceGuard::new(dir.path());
        (dir, guard)
    }

    #[test]
    fn empty_command_is_rejected() {
        let (_d, g) = guard();
        let perms = PermissionSet::default_agent();
        let policy = CommandPolicy::default();
        let err = validate(&perms, &policy, "  ", &[], g.root(), &g, &[]).unwrap_err();
        assert_eq!(err, PolicyViolation::Empty);
    }

    #[test]
    fn blocked_executable_is_rejected() {
        let (_d, g) = guard();
        let perms = PermissionSet::default_agent();
        let policy = CommandPolicy::default();
        let err = validate(&perms, &policy, "format", &[], g.root(), &g, &[]).unwrap_err();
        assert!(matches!(err, PolicyViolation::BlockedPattern(_)));
    }

    #[test]
    fn working_directory_outside_workspace_is_rejected() {
        let (_d, g) = guard();
        let perms = PermissionSet::default_agent();
        let policy = CommandPolicy::default();
        let outside = std::env::temp_dir();
        let err = validate(&perms, &policy, "cmd", &[], &outside, &g, &[]).unwrap_err();
        assert_eq!(err, PolicyViolation::OutsideWorkspace);
    }

    #[test]
    fn shell_requires_approval_when_not_granted() {
        let (_d, g) = guard();
        let perms = PermissionSet::default_agent();
        let policy = CommandPolicy::default();
        let err = validate(&perms, &policy, "cmd", &[], g.root(), &g, &[]).unwrap_err();
        assert_eq!(err, PolicyViolation::NeedsApproval(Capability::Shell));
    }

    #[test]
    fn shell_passes_with_approval() {
        let (_d, g) = guard();
        let perms = PermissionSet::default_agent();
        let policy = CommandPolicy::default();
        let ok = validate(
            &perms,
            &policy,
            "cmd",
            &[],
            g.root(),
            &g,
            &[Capability::Shell],
        );
        assert!(ok.is_ok());
    }

    #[test]
    fn network_command_requires_network_approval() {
        let (_d, g) = guard();
        let perms = PermissionSet::default_agent();
        let policy = CommandPolicy::default();
        let err = validate(
            &perms,
            &policy,
            "curl",
            &["https://example.com".into()],
            g.root(),
            &g,
            &[Capability::Shell],
        )
        .unwrap_err();
        assert_eq!(err, PolicyViolation::NeedsApproval(Capability::Network));
    }

    #[tokio::test]
    async fn run_captures_output_and_exit_code() {
        let (dir, g) = guard();
        let policy = CommandPolicy::default();
        let outcome = run(
            ApprovedCommand {
                program: "cmd".into(),
                args: vec!["/C".into(), "echo hello-xeloxy".into()],
                working_dir: dir.path().to_path_buf(),
                stdin: None,
                env: vec![],
            },
            &policy,
        )
        .await
        .unwrap();
        assert!(outcome.stdout.contains("hello-xeloxy"));
        assert_eq!(outcome.exit_code, Some(0));
        assert!(!outcome.timed_out);
        let _ = g;
    }

    #[tokio::test]
    async fn run_enforces_timeout() {
        let (dir, _g) = guard();
        let policy = CommandPolicy {
            timeout_ms: 300,
            ..CommandPolicy::default()
        };
        let outcome = run(
            ApprovedCommand {
                program: "cmd".into(),
                args: vec!["/C".into(), "ping -n 20 127.0.0.1 > nul".into()],
                working_dir: dir.path().to_path_buf(),
                stdin: None,
                env: vec![],
            },
            &policy,
        )
        .await
        .unwrap();
        assert!(outcome.timed_out);
    }
}
