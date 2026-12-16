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

        // Resolve every symlink component, including dangling ones. The
        // old probe used `exists()`, which is false for a broken symlink,
        // so `root/link -> /outside/missing` was approved lexically and a
        // later write through `link` would have created the outside file.
        // `resolve_links` uses `symlink_metadata`/`read_link` instead, so
        // a link is followed whether or not its target exists yet, and a
        // link that cannot be proven to stay inside the root is rejected.
        let resolved = resolve_links(&joined).ok_or(PathViolation::SymlinkEscape)?;

        if !starts_with_normalized(&resolved, &self.root) {
            return Err(PathViolation::SymlinkEscape);
        }

        Ok(resolved)
    }

    /// Whether a path stays inside the root.
    pub fn contains(&self, path: &Path) -> bool {
        if let Ok(canonical) = path.canonicalize() {
            return starts_with_normalized(&canonical, &self.root);
        }
        // Canonicalisation failed (the path, or a symlink target along it,
        // does not exist). Never approve such a path lexically when it
        // contains `..`: `root/../nope` starts with the root as a string
        // of components but points outside it.
        if path
            .components()
            .any(|component| matches!(component, Component::ParentDir))
        {
            return false;
        }
        // Otherwise follow any symlink components (dangling included) and
        // only approve when the fully resolved path is inside the root.
        match resolve_links(path) {
            Some(resolved) => starts_with_normalized(&resolved, &self.root),
            None => false,
        }
    }

    /// Render a path relative to the root for display.
    pub fn display(&self, path: &Path) -> String {
        path.strip_prefix(&self.root)
            .unwrap_or(path)
            .to_string_lossy()
            .replace('\\', "/")
    }
}

/// `Path::starts_with` that treats a Windows verbatim prefix (`\\?\C:\`)
/// and the plain prefix (`C:\`) as the same root.
///
/// The guard root is canonicalised, which on Windows yields a verbatim
/// path, while a symlink target stored on disk is usually a plain path.
/// Without this, a dangling link to a not-yet-created file *inside* the
/// root would be misreported as an escape on Windows. (Existing targets
/// canonicalise to the verbatim form, so only the dangling case differs.)
fn starts_with_normalized(path: &Path, root: &Path) -> bool {
    fn normalized(path: &Path) -> Vec<std::ffi::OsString> {
        path.components()
            .filter_map(|component| match component {
                Component::Prefix(prefix) => {
                    let raw = prefix.as_os_str().to_string_lossy();
                    let plain = if let Some(rest) = raw.strip_prefix(r"\\?\UNC\") {
                        format!(r"\\{rest}")
                    } else if let Some(rest) = raw.strip_prefix(r"\\?\") {
                        rest.to_string()
                    } else {
                        raw.into_owned()
                    };
                    Some(std::ffi::OsString::from(plain))
                }
                Component::CurDir => None,
                other => Some(other.as_os_str().to_os_string()),
            })
            .collect()
    }

    let path_parts = normalized(path);
    let root_parts = normalized(root);
    path_parts.len() >= root_parts.len() && path_parts[..root_parts.len()] == root_parts[..]
}

/// Resolve `.`/`..` and every symlink component in `path`, whether or not
/// the symlink targets exist.
///
/// Returns `None` when a symlink cannot be read, when links loop, or when
/// a component cannot be inspected for a reason other than non-existence —
/// in all of those cases the path cannot be proven to stay wherever the
/// caller needs it to stay, so the caller must reject it.
///
/// Non-existent ordinary components are kept as-is, so not-yet-created
/// files inside the root still resolve.
fn resolve_links(path: &Path) -> Option<PathBuf> {
    resolve_links_at_depth(path, 0)
}

fn resolve_links_at_depth(path: &Path, depth: usize) -> Option<PathBuf> {
    // Bound link chasing so a symlink loop terminates as a rejection.
    const MAX_LINK_DEPTH: usize = 40;
    if depth > MAX_LINK_DEPTH {
        return None;
    }

    let components: Vec<Component<'_>> = path.components().collect();
    let mut current = PathBuf::new();

    for (index, component) in components.iter().enumerate() {
        match component {
            Component::Prefix(prefix) => current.push(prefix.as_os_str()),
            Component::RootDir => current.push(component.as_os_str()),
            Component::CurDir => {}
            Component::ParentDir => {
                let last_is_parent =
                    matches!(current.components().next_back(), Some(Component::ParentDir));
                if last_is_parent || !current.pop() {
                    // At the filesystem root `..` stays at the root; in a
                    // relative path a leading `..` must be preserved so the
                    // caller's `starts_with` check can reject the escape.
                    if !current.is_absolute()
                        && !matches!(current.components().next(), Some(Component::Prefix(_)))
                    {
                        current.push("..");
                    }
                }
            }
            Component::Normal(name) => {
                let candidate = current.join(name);
                match std::fs::symlink_metadata(&candidate) {
                    Ok(metadata) if metadata.file_type().is_symlink() => {
                        let target = std::fs::read_link(&candidate).ok()?;
                        let mut combined = if target.is_absolute() {
                            target
                        } else {
                            // Relative targets are relative to the link's
                            // parent directory, which is `current`.
                            current.join(target)
                        };
                        for rest in &components[index + 1..] {
                            combined.push(rest.as_os_str());
                        }
                        return resolve_links_at_depth(&combined, depth + 1);
                    }
                    Ok(_) => {}
                    Err(err)
                        if matches!(
                            err.kind(),
                            std::io::ErrorKind::NotFound | std::io::ErrorKind::NotADirectory
                        ) =>
                    {
                        // Not created yet (or below a regular file, which
                        // later I/O will refuse): keep it lexically. Any
                        // symlink ancestor was already followed above.
                    }
                    Err(_) => return None,
                }
                current = candidate;
            }
        }
    }

    if current.as_os_str().is_empty() {
        Some(PathBuf::from("."))
    } else {
        Some(current)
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
    fn contains_rejects_parent_components_when_canonicalize_fails() {
        let (dir, guard) = temp_guard();
        assert!(!guard.contains(&dir.path().join("../nope")));
        assert!(!guard.contains(&guard.root().join("sub/../../nope")));
        // A not-yet-created file directly inside the root is still inside.
        assert!(guard.contains(&guard.root().join("nope.txt")));
        assert!(guard.contains(guard.root()));
    }

    #[cfg(unix)]
    #[test]
    fn rejects_dangling_symlink_escape() {
        let (dir, guard) = temp_guard();
        let outside = tempfile::tempdir().unwrap();
        // Absolute target that does not exist yet: `exists()` is false for
        // the link, which is exactly how this used to slip through.
        std::os::unix::fs::symlink(outside.path().join("missing"), dir.path().join("escape"))
            .unwrap();
        assert_eq!(guard.resolve("escape"), Err(PathViolation::SymlinkEscape));
        assert_eq!(
            guard.resolve("escape/file.txt"),
            Err(PathViolation::SymlinkEscape)
        );
        assert!(!guard.contains(&dir.path().join("escape/file.txt")));

        // Relative dangling target escaping through `..`.
        std::os::unix::fs::symlink("../outside-missing", dir.path().join("rel-escape")).unwrap();
        assert_eq!(
            guard.resolve("rel-escape/file.txt"),
            Err(PathViolation::SymlinkEscape)
        );
    }

    #[cfg(unix)]
    #[test]
    fn allows_dangling_symlink_that_stays_inside() {
        let (dir, guard) = temp_guard();
        std::os::unix::fs::symlink("subdir-missing", dir.path().join("inside")).unwrap();
        let resolved = guard.resolve("inside/file.txt").unwrap();
        assert!(resolved.starts_with(guard.root()));
        assert!(resolved.ends_with("subdir-missing/file.txt"));
        assert!(guard.contains(&dir.path().join("inside/file.txt")));
    }

    #[cfg(unix)]
    #[test]
    fn rejects_symlink_loop() {
        let (dir, guard) = temp_guard();
        std::os::unix::fs::symlink("loop-b", dir.path().join("loop-a")).unwrap();
        std::os::unix::fs::symlink("loop-a", dir.path().join("loop-b")).unwrap();
        assert_eq!(
            guard.resolve("loop-a/file.txt"),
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
