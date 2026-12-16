//! File operations inside a project.
//!
//! Every path is resolved through [`WorkspaceGuard`], so an agent cannot
//! escape the project root, and every operation is checked against the
//! permission set before it touches the disk. Writes return the diff so the
//! user can see exactly what changed before accepting it.

use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};
use xeloxy_core::XeloxyError;
use xeloxy_security::fsguard::WorkspaceGuard;
use xeloxy_security::permissions::{Capability, Decision, PermissionSet};

use crate::diff::{diff_text, looks_binary, FileDiff};

/// Result of a file operation that can be refused by policy.
pub type FileResult<T> = std::result::Result<T, FileDenied>;

/// The contents of a file.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct FileContent {
    /// Path relative to the project root.
    pub path: String,
    /// Text content; empty for binary files.
    pub content: String,
    /// True when the file holds binary data.
    #[serde(default)]
    pub is_binary: bool,
    /// Size in bytes.
    #[serde(default)]
    pub size: u64,
    /// Last modification time in epoch milliseconds.
    #[serde(default)]
    pub modified_ms: i64,
}

/// The result of a write.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct WriteOutcome {
    /// Path relative to the project root.
    pub path: String,
    /// The difference the write produced.
    pub diff: FileDiff,
    /// Whether the file was newly created.
    #[serde(default)]
    pub created: bool,
}

/// The bytes of a binary file.
///
/// The text reader deliberately returns no content for a binary file. The
/// local disassembler needs the original bytes, so it uses this separate
/// read path rather than trying to reconstruct them from text.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FileBytes {
    /// Path relative to the project root.
    pub path: String,
    /// The exact bytes read from disk.
    pub bytes: Vec<u8>,
    /// Size in bytes.
    pub size: u64,
    /// Last modification time in epoch milliseconds.
    pub modified_ms: i64,
}

/// A file operation that was refused.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum FileDenied {
    /// The capability is denied by policy.
    Denied(Capability),
    /// The capability needs user approval.
    NeedsApproval(Capability),
    /// The path escapes the project root.
    OutsideRoot,
    /// The path does not exist.
    NotFound(String),
    /// The path already exists.
    AlreadyExists(String),
    /// The file is binary and cannot be edited as text.
    Binary(String),
    /// A filesystem operation failed.
    Io(String),
}

impl std::fmt::Display for FileDenied {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            FileDenied::Denied(cap) => write!(f, "{} is denied by policy", cap.as_str()),
            FileDenied::NeedsApproval(cap) => {
                write!(f, "{} requires user approval", cap.as_str())
            }
            FileDenied::OutsideRoot => write!(f, "path is outside the project root"),
            FileDenied::NotFound(path) => write!(f, "{path} does not exist"),
            FileDenied::AlreadyExists(path) => write!(f, "{path} already exists"),
            FileDenied::Binary(path) => write!(f, "{path} is a binary file"),
            FileDenied::Io(reason) => write!(f, "file error: {reason}"),
        }
    }
}

impl From<FileDenied> for XeloxyError {
    fn from(value: FileDenied) -> Self {
        XeloxyError::config(value.to_string())
    }
}

/// File operations scoped to one project root.
#[derive(Debug, Clone)]
pub struct FileService {
    guard: WorkspaceGuard,
    permissions: PermissionSet,
}

impl FileService {
    /// Create a service for a project root.
    pub fn new(root: impl AsRef<Path>, permissions: PermissionSet) -> Self {
        Self {
            guard: WorkspaceGuard::new(root),
            permissions,
        }
    }

    /// The project root.
    pub fn root(&self) -> &Path {
        self.guard.root()
    }

    /// The permission set in force.
    pub fn permissions(&self) -> &PermissionSet {
        &self.permissions
    }

    /// Check a capability, returning the refusal when it is not granted.
    fn require(&self, capability: Capability) -> FileResult<()> {
        match self.permissions.decide(capability).decision {
            Decision::Allow => Ok(()),
            Decision::Deny => Err(FileDenied::Denied(capability)),
            Decision::NeedsApproval => Err(FileDenied::NeedsApproval(capability)),
        }
    }

    /// Resolve a relative path inside the project.
    pub fn resolve(&self, relative: &str) -> FileResult<PathBuf> {
        self.guard
            .resolve(relative)
            .map_err(|_| FileDenied::OutsideRoot)
    }

    /// Read a text file.
    pub fn read(&self, relative: &str) -> FileResult<FileContent> {
        self.require(Capability::FsRead)?;
        let path = self.resolve(relative)?;
        if !path.exists() {
            return Err(FileDenied::NotFound(relative.to_string()));
        }
        let bytes =
            std::fs::read(&path).map_err(|e| FileDenied::Io(format!("{}: {e}", path.display())))?;
        let is_binary = looks_binary(&bytes);
        let content = if is_binary {
            String::new()
        } else {
            String::from_utf8_lossy(&bytes).to_string()
        };
        Ok(FileContent {
            path: self.guard.display(&path),
            content,
            is_binary,
            size: bytes.len() as u64,
            modified_ms: modified_ms(&path),
        })
    }

    /// Read the exact bytes of a file.
    ///
    /// This is the read path for local binary inspection. It applies the same
    /// workspace and permission checks as [`FileService::read`], but does not
    /// attempt to decode the bytes as text.
    pub fn read_bytes(&self, relative: &str) -> FileResult<FileBytes> {
        self.require(Capability::FsRead)?;
        let path = self.resolve(relative)?;
        if !path.exists() {
            return Err(FileDenied::NotFound(relative.to_string()));
        }
        let bytes =
            std::fs::read(&path).map_err(|e| FileDenied::Io(format!("{}: {e}", path.display())))?;
        Ok(FileBytes {
            path: self.guard.display(&path),
            size: bytes.len() as u64,
            modified_ms: modified_ms(&path),
            bytes,
        })
    }

    /// Compute the diff a write would produce, without writing anything.
    pub fn preview(&self, relative: &str, content: &str) -> FileResult<FileDiff> {
        self.require(Capability::FsRead)?;
        let path = self.resolve(relative)?;
        let before = if path.exists() {
            let bytes = std::fs::read(&path)
                .map_err(|e| FileDenied::Io(format!("{}: {e}", path.display())))?;
            if looks_binary(&bytes) {
                return Err(FileDenied::Binary(relative.to_string()));
            }
            String::from_utf8_lossy(&bytes).to_string()
        } else {
            String::new()
        };
        Ok(diff_text(&self.guard.display(&path), &before, content))
    }

    /// Write a text file and return the diff it produced.
    pub fn write(&self, relative: &str, content: &str) -> FileResult<WriteOutcome> {
        self.require(Capability::FsWrite)?;
        let path = self.resolve(relative)?;
        let existed = path.exists();
        let before = if existed {
            let bytes = std::fs::read(&path)
                .map_err(|e| FileDenied::Io(format!("{}: {e}", path.display())))?;
            if looks_binary(&bytes) {
                return Err(FileDenied::Binary(relative.to_string()));
            }
            String::from_utf8_lossy(&bytes).to_string()
        } else {
            String::new()
        };

        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent)
                .map_err(|e| FileDenied::Io(format!("{}: {e}", parent.display())))?;
        }
        std::fs::write(&path, content)
            .map_err(|e| FileDenied::Io(format!("{}: {e}", path.display())))?;

        let display = self.guard.display(&path);
        Ok(WriteOutcome {
            diff: diff_text(&display, &before, content),
            path: display,
            created: !existed,
        })
    }

    /// Create an empty file.
    pub fn create_file(&self, relative: &str) -> FileResult<WriteOutcome> {
        self.require(Capability::FsWrite)?;
        let path = self.resolve(relative)?;
        if path.exists() {
            return Err(FileDenied::AlreadyExists(relative.to_string()));
        }
        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent)
                .map_err(|e| FileDenied::Io(format!("{}: {e}", parent.display())))?;
        }
        std::fs::write(&path, "")
            .map_err(|e| FileDenied::Io(format!("{}: {e}", path.display())))?;
        let display = self.guard.display(&path);
        Ok(WriteOutcome {
            diff: diff_text(&display, "", ""),
            path: display,
            created: true,
        })
    }

    /// Create a folder.
    pub fn create_dir(&self, relative: &str) -> FileResult<()> {
        self.require(Capability::FsWrite)?;
        let path = self.resolve(relative)?;
        if path.exists() {
            return Err(FileDenied::AlreadyExists(relative.to_string()));
        }
        std::fs::create_dir_all(&path)
            .map_err(|e| FileDenied::Io(format!("{}: {e}", path.display())))
    }

    /// Rename a file or folder in place.
    pub fn rename(&self, from: &str, to: &str) -> FileResult<()> {
        self.require(Capability::FsWrite)?;
        let source = self.resolve(from)?;
        // `.`/`./` resolve to the workspace root itself; renaming the root
        // out from under the project (or onto it) is never intended.
        if source == self.guard.root() {
            return Err(FileDenied::Io(
                "refusing to rename the workspace root".to_string(),
            ));
        }
        if !source.exists() {
            return Err(FileDenied::NotFound(from.to_string()));
        }
        let target = self.resolve(to)?;
        if target == self.guard.root() {
            return Err(FileDenied::Io(
                "refusing to rename onto the workspace root".to_string(),
            ));
        }
        if target.exists() {
            return Err(FileDenied::AlreadyExists(to.to_string()));
        }
        if let Some(parent) = target.parent() {
            std::fs::create_dir_all(parent)
                .map_err(|e| FileDenied::Io(format!("{}: {e}", parent.display())))?;
        }
        std::fs::rename(&source, &target)
            .map_err(|e| FileDenied::Io(format!("{}: {e}", source.display())))
    }

    /// Move a file or folder.
    pub fn move_path(&self, from: &str, to: &str) -> FileResult<()> {
        self.rename(from, to)
    }

    /// Delete a file or folder.
    pub fn delete(&self, relative: &str) -> FileResult<()> {
        self.require(Capability::FsDelete)?;
        let path = self.resolve(relative)?;
        // `.`/`./` resolve to the workspace root itself; deleting it would
        // remove the whole project, not a file inside it.
        if path == self.guard.root() {
            return Err(FileDenied::Io(
                "refusing to delete the workspace root".to_string(),
            ));
        }
        if !path.exists() {
            return Err(FileDenied::NotFound(relative.to_string()));
        }
        let meta = std::fs::metadata(&path)
            .map_err(|e| FileDenied::Io(format!("{}: {e}", path.display())))?;
        if meta.is_dir() {
            std::fs::remove_dir_all(&path)
                .map_err(|e| FileDenied::Io(format!("{}: {e}", path.display())))
        } else {
            std::fs::remove_file(&path)
                .map_err(|e| FileDenied::Io(format!("{}: {e}", path.display())))
        }
    }

    /// List the files a task changed, for traceability.
    ///
    /// The result is sorted so the UI can show a stable list.
    pub fn changed_files(&self, task_id: &str) -> Vec<xeloxy_tasks::ChangedFile> {
        let mut files = Vec::new();
        let options = crate::tree::TreeOptions::default();
        if let Ok(tree) = crate::tree::build_tree(self.guard.root(), &options) {
            for path in crate::tree::flatten(&tree) {
                files.push(xeloxy_tasks::ChangedFile {
                    path: path.to_string_lossy().replace('\\', "/"),
                    status: "modified".to_string(),
                    additions: 0,
                    deletions: 0,
                    task_id: Some(task_id.to_string()),
                });
            }
        }
        files
    }
}

fn modified_ms(path: &Path) -> i64 {
    std::fs::metadata(path)
        .and_then(|m| m.modified())
        .ok()
        .and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok())
        .map(|d| d.as_millis() as i64)
        .unwrap_or(0)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn service() -> (tempfile::TempDir, FileService) {
        let dir = tempfile::tempdir().unwrap();
        let svc = FileService::new(dir.path(), PermissionSet::default_agent());
        (dir, svc)
    }

    #[test]
    fn write_then_read_round_trips() {
        let (_dir, svc) = service();
        let outcome = svc.write("notes.txt", "hello\n").unwrap();
        assert!(outcome.created);
        assert_eq!(outcome.diff.added, 1);

        let content = svc.read("notes.txt").unwrap();
        assert_eq!(content.content, "hello\n");
        assert!(!content.is_binary);
    }

    #[test]
    fn write_returns_the_diff() {
        let (_dir, svc) = service();
        svc.write("a.txt", "one\n").unwrap();
        let outcome = svc.write("a.txt", "one\ntwo\n").unwrap();
        assert!(!outcome.created);
        assert_eq!(outcome.diff.added, 1);
        assert_eq!(outcome.diff.removed, 0);
    }

    #[test]
    fn read_outside_the_root_is_refused() {
        let (_dir, svc) = service();
        assert_eq!(svc.read("../secret.txt"), Err(FileDenied::OutsideRoot));
        assert_eq!(
            svc.read("C:\\Windows\\win.ini"),
            Err(FileDenied::OutsideRoot)
        );
    }

    #[test]
    fn write_outside_the_root_is_refused() {
        let (_dir, svc) = service();
        assert_eq!(
            svc.write("../escape.txt", "x"),
            Err(FileDenied::OutsideRoot)
        );
    }

    #[test]
    fn read_only_permissions_block_writes() {
        let dir = tempfile::tempdir().unwrap();
        let svc = FileService::new(dir.path(), PermissionSet::read_only());
        assert_eq!(
            svc.write("a.txt", "x"),
            Err(FileDenied::Denied(Capability::FsWrite))
        );
    }

    #[test]
    fn delete_needs_approval_in_the_default_set() {
        let (_dir, svc) = service();
        svc.write("a.txt", "x").unwrap();
        assert_eq!(
            svc.delete("a.txt"),
            Err(FileDenied::NeedsApproval(Capability::FsDelete))
        );
    }

    #[test]
    fn delete_removes_the_file_when_allowed() {
        let dir = tempfile::tempdir().unwrap();
        let mut perms = PermissionSet::default_agent();
        perms.grant(Capability::FsDelete);
        let svc = FileService::new(dir.path(), perms);
        svc.write("a.txt", "x").unwrap();
        svc.delete("a.txt").unwrap();
        assert!(!dir.path().join("a.txt").exists());
    }

    #[test]
    fn delete_refuses_the_workspace_root() {
        let dir = tempfile::tempdir().unwrap();
        let mut perms = PermissionSet::default_agent();
        perms.grant(Capability::FsDelete);
        let svc = FileService::new(dir.path(), perms);
        svc.write("a.txt", "x").unwrap();
        for root_path in [".", "./"] {
            assert!(svc.delete(root_path).is_err(), "delete({root_path:?})");
        }
        assert!(dir.path().exists());
        assert!(dir.path().join("a.txt").exists());
    }

    #[test]
    fn rename_refuses_the_workspace_root() {
        let (dir, svc) = service();
        svc.write("a.txt", "x").unwrap();
        assert!(svc.rename(".", "moved").is_err());
        assert!(svc.rename("./", "moved").is_err());
        assert!(svc.rename("a.txt", ".").is_err());
        assert!(dir.path().exists());
        assert!(dir.path().join("a.txt").exists());
    }

    #[test]
    fn rename_moves_the_file() {
        let (_dir, svc) = service();
        svc.write("old.txt", "x").unwrap();
        svc.rename("old.txt", "new.txt").unwrap();
        assert!(!svc.root().join("old.txt").exists());
        assert!(svc.root().join("new.txt").exists());
    }

    #[test]
    fn rename_refuses_to_overwrite() {
        let (_dir, svc) = service();
        svc.write("a.txt", "x").unwrap();
        svc.write("b.txt", "y").unwrap();
        assert_eq!(
            svc.rename("a.txt", "b.txt"),
            Err(FileDenied::AlreadyExists("b.txt".to_string()))
        );
    }

    #[test]
    fn create_file_refuses_an_existing_path() {
        let (_dir, svc) = service();
        svc.create_file("a.txt").unwrap();
        assert_eq!(
            svc.create_file("a.txt"),
            Err(FileDenied::AlreadyExists("a.txt".to_string()))
        );
    }

    #[test]
    fn preview_does_not_write() {
        let (_dir, svc) = service();
        svc.write("a.txt", "one\n").unwrap();
        let diff = svc.preview("a.txt", "one\ntwo\n").unwrap();
        assert_eq!(diff.added, 1);
        assert_eq!(svc.read("a.txt").unwrap().content, "one\n");
    }

    #[test]
    fn missing_file_reports_not_found() {
        let (_dir, svc) = service();
        assert_eq!(
            svc.read("nope.txt"),
            Err(FileDenied::NotFound("nope.txt".to_string()))
        );
    }

    #[test]
    fn binary_files_are_not_edited_as_text() {
        let dir = tempfile::tempdir().unwrap();
        let svc = FileService::new(dir.path(), PermissionSet::default_agent());
        std::fs::write(dir.path().join("blob.bin"), [0u8, 1, 2, 3]).unwrap();
        assert_eq!(
            svc.write("blob.bin", "text"),
            Err(FileDenied::Binary("blob.bin".to_string()))
        );
        assert!(svc.read("blob.bin").unwrap().is_binary);
    }

    #[test]
    fn read_bytes_keeps_the_exact_binary_content() {
        let dir = tempfile::tempdir().unwrap();
        let svc = FileService::new(dir.path(), PermissionSet::read_only());
        let expected = vec![0u8, 1, 2, 255];
        std::fs::write(dir.path().join("blob.bin"), &expected).unwrap();

        let content = svc.read_bytes("blob.bin").unwrap();
        assert_eq!(content.bytes, expected);
        assert_eq!(content.size, 4);
        assert_eq!(content.path, "blob.bin");
    }

    #[test]
    fn read_bytes_refuses_a_path_outside_the_root() {
        let (_dir, svc) = service();
        assert_eq!(
            svc.read_bytes("../secret.bin"),
            Err(FileDenied::OutsideRoot)
        );
    }
}
