//! Real workspace workflows for XELOXY.
//!
//! This crate turns the workspace from a set of sidebar labels into working
//! behaviour: projects that can be opened and switched, a real file tree,
//! file editing with diffs, terminal sessions bound to the project, and Git
//! inspection with approval-gated writes.
//!
//! Every path operation goes through [`xeloxy_security::fsguard::WorkspaceGuard`]
//! and every mutating operation is checked against the permission set, so the
//! enforcement lives in backend code rather than in the UI.

pub mod diff;
pub mod files;
pub mod git;
pub mod project;
pub mod terminal;
pub mod tree;

pub use diff::{DiffHunk, DiffLine, FileDiff};
pub use files::{FileContent, FileDenied, FileService, WriteOutcome};
pub use git::{GitCommit, GitDenied, GitFile, GitService, GitStatus};
pub use project::{Project, ProjectRegistry};
pub use terminal::{TerminalDenied, TerminalManager, TerminalSession, TerminalState};
pub use tree::{build_tree, search, FileNode, NodeKind, SearchHit, TreeOptions};
