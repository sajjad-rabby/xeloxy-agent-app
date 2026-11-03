//! Filesystem boundary enforcement.
//!
//! Every path that XELOXY touches on behalf of an agent is resolved against an
//! explicit workspace root. The guard rejects traversal (`..`), absolute paths
//! outside the root, and symlink/junction escapes.

use std::path::{Component, Path, PathBuf};

/// Why a path was rejected.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PathViolation {
    /// The path contained a `..` component.
    Traversal,
    /// The path was absolute and outside the root.
    OutsideRoot,
    /// The resolved path escaped the root through a symlink or junction.
    SymlinkEscape,
    /// The path was empty or otherwise unusable.
    Invalid,
}

impl std::fmt::Display for PathViolation {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            PathViolation::Traversal => write!(f, "path contains a parent-directory component"),
            PathViolation::OutsideRoot => write!(f, "path resolves outside the workspace root"),
            PathViolation::SymlinkEscape => write!(f, "path escapes the workspace root via a link"),
            PathViolation::Invalid => write!(f, "path is empty or invalid"),
        }
    }
}

/// A workspace root that paths are checked against.
#[derive(Debug, Clone)]
pub struct WorkspaceGuard {
    root: PathBuf,
}

impl WorkspaceGuard {
    /// Create a guard for a root directory.
    ///
    /// The root is canonicalised when possible so later comparisons are
    /// reliable even when the caller passes a path with symlinks in it.
    pub fn new(root: impl AsRef<Path>) -> Self {
        let raw = root.as_ref();
        let root = raw.canonicalize().unwrap_or_else(|_| raw.to_path_buf());
        Self { root }
    }

    /// The canonical root.
    pub fn root(&self) -> &Path {
        &self.root
    }

    /// Resolve a user- or model-supplied relative path against the root.
    ///
    /// Returns the absolute path only when it stays inside the root.
    pub fn resolve(&self, relative: &str) -> Result<PathBuf, PathViolation> {
        let trimmed = relative.trim();
        if trimmed.is_empty() {
            return Err(PathViolation::Invalid);
        }

        let candidate = Path::new(trimmed);
        if candidate.is_absolute() {
            return Err(PathViolation::OutsideRoot);
        }

        // Reject traversal syntactically before touching the filesystem.
        for component in candidate.components() {
            match component {
                Component::ParentDir => return Err(PathViolation::Traversal),
                Component::Prefix(_) | Component::RootDir => {
                    return Err(PathViolation::OutsideRoot)
                }
                _ => {}
            }
        }

        let joined = self.root.join(candidate);

        // Canonicalise the deepest existing ancestor so a symlinked directory
        // cannot be used to escape, while still allowing not-yet-created files.
        let mut probe = joined.clone();
        let mut trailing: Vec<std::ffi::OsString> = Vec::new();
        loop {
            if probe.exists() {
                break;
            }
            let Some(name) = probe.file_name().map(|n| n.to_os_string()) else {
                return Err(PathViolation::Invalid);
            };
            trailing.push(name);
            let Some(parent) = probe.parent().map(Path::to_path_buf) else {
                return Err(PathViolation::Invalid);
            };
            if parent == probe {
                return Err(PathViolation::Invalid);
            }
            probe = parent;
        }

        let real_base = probe.canonicalize().map_err(|_| PathViolation::Invalid)?;
        let mut resolved = real_base;
        for name in trailing.iter().rev() {
            resolved.push(name);
        }

        if !resolved.starts_with(&self.root) {
            return Err(PathViolation::SymlinkEscape);
        }

        Ok(resolved)
    }

    /// Whether a path stays inside the root.
    pub fn contains(&self, path: &Path) -> bool {
        let canonical = path.canonicalize().unwrap_or_else(|_| path.to_path_buf());
        canonical.starts_with(&self.root)
    }

    /// Render a path relative to the root for display.
    pub fn display(&self, path: &Path) -> String {
        path.strip_prefix(&self.root)
            .unwrap_or(path)
            .to_string_lossy()
            .replace('\\', "/")
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn temp_guard() -> (tempfile::TempDir, WorkspaceGuard) {
        let dir = tempfile::tempdir().expect("tempdir");
        let guard = WorkspaceGuard::new(dir.path());
        (dir, guard)
    }

    #[test]
    fn resolves_inside_the_root() {
        let (dir, guard) = temp_guard();
        std::fs::create_dir_all(dir.path().join("src")).unwrap();
        let resolved = guard.resolve("src/main.rs").unwrap();
        assert!(resolved.starts_with(guard.root()));
        assert!(resolved.ends_with("main.rs"));
    }

    #[test]
    fn rejects_parent_traversal() {
        let (_dir, guard) = temp_guard();
        assert_eq!(
            guard.resolve("../secret.txt"),
            Err(PathViolation::Traversal)
        );
        assert_eq!(
            guard.resolve("src/../../secret.txt"),
            Err(PathViolation::Traversal)
        );
    }

    #[test]
    fn rejects_absolute_paths() {
        let (_dir, guard) = temp_guard();
        assert_eq!(
            guard.resolve("C:\\Windows\\System32\\config"),
            Err(PathViolation::OutsideRoot)
        );
    }

    #[test]
    fn rejects_empty_paths() {
        let (_dir, guard) = temp_guard();
        assert_eq!(guard.resolve("   "), Err(PathViolation::Invalid));
    }

    #[cfg(windows)]
    #[test]
    fn rejects_symlink_escape() {
        let (dir, guard) = temp_guard();
        let outside = tempfile::tempdir().unwrap();
        let link = dir.path().join("escape");
        let result = std::os::windows::fs::symlink_dir(outside.path(), &link);
        if result.is_err() {
            // Creating symlinks needs Developer Mode or admin; skip when the
            // environment does not allow it.
            return;
        }
        assert_eq!(
            guard.resolve("escape/file.txt"),
            Err(PathViolation::SymlinkEscape)
        );
    }

    #[test]
    fn display_is_relative_and_posix() {
        let (dir, guard) = temp_guard();
        std::fs::create_dir_all(dir.path().join("a/b")).unwrap();
        let resolved = guard.resolve("a/b/c.txt").unwrap();
        assert_eq!(guard.display(&resolved), "a/b/c.txt");
    }
}
