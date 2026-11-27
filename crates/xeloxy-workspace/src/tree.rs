//! Project file tree and search.
//!
//! The tree is built from the real filesystem, skipping the directories that
//! are never useful to show (`.git`, `target`, `node_modules`, ...). Every
//! path in the tree is relative to the project root and uses forward slashes,
//! so the UI can render it without worrying about Windows separators.

use std::collections::BTreeSet;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};
use xeloxy_core::{Result, XeloxyError};

/// Directories that are skipped by default.
///
/// The list keeps the tree a view of the source. A folder that holds
/// regenerable data, a browser cache or a local working area is never
/// part of what the person is working on.
pub const DEFAULT_IGNORED_DIRS: [&str; 14] = [
    ".git",
    ".hg",
    ".svn",
    "target",
    "node_modules",
    ".xeloxy",
    ".xeloxy-cache",
    ".local",
    "dist",
    "build",
    ".next",
    ".venv",
    "__pycache__",
    ".gradle",
];

/// What a tree node represents.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum NodeKind {
    File,
    Directory,
}

/// One entry in the file tree.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct FileNode {
    /// File or folder name.
    pub name: String,
    /// Path relative to the project root, using `/` separators.
    pub path: String,
    pub kind: NodeKind,
    /// Size in bytes; `0` for directories.
    #[serde(default)]
    pub size: u64,
    /// Last modification time in epoch milliseconds.
    #[serde(default)]
    pub modified_ms: i64,
    /// Child nodes, for directories.
    #[serde(default)]
    pub children: Vec<FileNode>,
}

impl FileNode {
    /// Whether this node is a directory.
    pub fn is_dir(&self) -> bool {
        self.kind == NodeKind::Directory
    }
}

/// Limits applied while walking the tree.
#[derive(Debug, Clone)]
pub struct TreeOptions {
    /// How deep to descend. `0` means only the root's direct children.
    pub max_depth: usize,
    /// Stop after this many entries.
    pub max_entries: usize,
    /// Include dot-files and dot-folders.
    pub include_hidden: bool,
    /// Directory names to skip.
    pub ignored_dirs: BTreeSet<String>,
}

impl Default for TreeOptions {
    fn default() -> Self {
        Self {
            max_depth: 8,
            max_entries: 20_000,
            include_hidden: false,
            ignored_dirs: DEFAULT_IGNORED_DIRS.iter().map(|s| s.to_string()).collect(),
        }
    }
}

/// A search match.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct SearchHit {
    /// Path relative to the project root.
    pub path: String,
    pub kind: NodeKind,
    /// 1-based line number for content matches.
    #[serde(default)]
    pub line: Option<u32>,
    /// The matching line, trimmed.
    #[serde(default)]
    pub preview: Option<String>,
}

/// Build a file tree for a project root.
pub fn build_tree(root: &Path, options: &TreeOptions) -> Result<FileNode> {
    if !root.is_dir() {
        return Err(XeloxyError::config(format!(
            "{} is not a folder",
            root.display()
        )));
    }
    let mut budget = options.max_entries;
    let children = walk(root, root, options, 1, &mut budget)?;
    Ok(FileNode {
        name: root
            .file_name()
            .map(|n| n.to_string_lossy().to_string())
            .unwrap_or_else(|| root.to_string_lossy().to_string()),
        path: String::new(),
        kind: NodeKind::Directory,
        size: 0,
        modified_ms: modified_ms(root),
        children,
    })
}

fn walk(
    root: &Path,
    dir: &Path,
    options: &TreeOptions,
    depth: usize,
    budget: &mut usize,
) -> Result<Vec<FileNode>> {
    if depth > options.max_depth || *budget == 0 {
        return Ok(Vec::new());
    }

    let entries = std::fs::read_dir(dir).map_err(|e| XeloxyError::io(dir, e))?;
    let mut nodes: Vec<FileNode> = Vec::new();

    for entry in entries {
        let entry = match entry {
            Ok(e) => e,
            Err(_) => continue,
        };
        if *budget == 0 {
            break;
        }
        let path = entry.path();
        let name = entry.file_name().to_string_lossy().to_string();

        if !options.include_hidden && name.starts_with('.') {
            continue;
        }

        let file_type = match entry.file_type() {
            Ok(ft) => ft,
            Err(_) => continue,
        };

        if file_type.is_dir() {
            if options.ignored_dirs.contains(&name) {
                continue;
            }
            let children = walk(root, &path, options, depth + 1, budget)?;
            *budget = budget.saturating_sub(1);
            nodes.push(FileNode {
                name,
                path: relative(root, &path),
                kind: NodeKind::Directory,
                size: 0,
                modified_ms: modified_ms(&path),
                children,
            });
        } else if file_type.is_file() {
            let size = entry.metadata().map(|m| m.len()).unwrap_or(0);
            *budget = budget.saturating_sub(1);
            nodes.push(FileNode {
                name,
                path: relative(root, &path),
                kind: NodeKind::File,
                size,
                modified_ms: modified_ms(&path),
                children: Vec::new(),
            });
        }
    }

    // Directories first, then files, each alphabetically.
    nodes.sort_by(|a, b| {
        b.is_dir()
            .cmp(&a.is_dir())
            .then_with(|| a.name.to_lowercase().cmp(&b.name.to_lowercase()))
    });
    Ok(nodes)
}

/// Search the project for a name or content match.
///
/// The query is matched case-insensitively against file names first; when
/// `search_content` is set the file's text is searched too.
pub fn search(
    root: &Path,
    query: &str,
    search_content: bool,
    limit: usize,
) -> Result<Vec<SearchHit>> {
    let needle = query.trim().to_lowercase();
    if needle.is_empty() {
        return Ok(Vec::new());
    }
    let options = TreeOptions::default();
    let tree = build_tree(root, &options)?;
    let mut hits = Vec::new();
    collect_hits(root, &tree, &needle, search_content, limit, &mut hits);
    Ok(hits)
}

fn collect_hits(
    root: &Path,
    node: &FileNode,
    needle: &str,
    search_content: bool,
    limit: usize,
    hits: &mut Vec<SearchHit>,
) {
    if hits.len() >= limit {
        return;
    }
    for child in &node.children {
        if hits.len() >= limit {
            return;
        }
        if child.name.to_lowercase().contains(needle) {
            hits.push(SearchHit {
                path: child.path.clone(),
                kind: child.kind,
                line: None,
                preview: None,
            });
        }
        if search_content && child.kind == NodeKind::File {
            let full = root.join(&child.path);
            if let Ok(text) = std::fs::read_to_string(&full) {
                for (index, line) in text.lines().enumerate() {
                    if line.to_lowercase().contains(needle) {
                        hits.push(SearchHit {
                            path: child.path.clone(),
                            kind: child.kind,
                            line: Some(index as u32 + 1),
                            preview: Some(line.trim().to_string()),
                        });
                        if hits.len() >= limit {
                            return;
                        }
                    }
                }
            }
        }
        if child.is_dir() {
            collect_hits(root, child, needle, search_content, limit, hits);
        }
    }
}

/// Render a path relative to the root with `/` separators.
fn relative(root: &Path, path: &Path) -> String {
    path.strip_prefix(root)
        .unwrap_or(path)
        .to_string_lossy()
        .replace('\\', "/")
}

fn modified_ms(path: &Path) -> i64 {
    std::fs::metadata(path)
        .and_then(|m| m.modified())
        .ok()
        .and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok())
        .map(|d| d.as_millis() as i64)
        .unwrap_or(0)
}

/// Count the files and folders in a tree.
pub fn count(node: &FileNode) -> (usize, usize) {
    let mut files = 0;
    let mut dirs = 0;
    for child in &node.children {
        if child.is_dir() {
            dirs += 1;
            let (f, d) = count(child);
            files += f;
            dirs += d;
        } else {
            files += 1;
        }
    }
    (files, dirs)
}

/// Flatten a tree into a list of paths.
pub fn flatten(node: &FileNode) -> Vec<PathBuf> {
    let mut out = Vec::new();
    for child in &node.children {
        out.push(PathBuf::from(&child.path));
        if child.is_dir() {
            out.extend(flatten(child));
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample() -> tempfile::TempDir {
        let dir = tempfile::tempdir().unwrap();
        std::fs::create_dir_all(dir.path().join("src")).unwrap();
        std::fs::create_dir_all(dir.path().join("target")).unwrap();
        std::fs::write(dir.path().join("src/main.rs"), "fn main() {}\n").unwrap();
        std::fs::write(dir.path().join("README.md"), "# Demo\n").unwrap();
        std::fs::write(dir.path().join("target/junk.bin"), "x").unwrap();
        dir
    }

    #[test]
    fn tree_lists_files_and_skips_ignored_dirs() {
        let dir = sample();
        let tree = build_tree(dir.path(), &TreeOptions::default()).unwrap();
        let names: Vec<&str> = tree.children.iter().map(|n| n.name.as_str()).collect();
        assert!(names.contains(&"src"));
        assert!(names.contains(&"README.md"));
        assert!(!names.contains(&"target"));
    }

    #[test]
    fn tree_paths_are_relative_and_posix() {
        let dir = sample();
        let tree = build_tree(dir.path(), &TreeOptions::default()).unwrap();
        let src = tree
            .children
            .iter()
            .find(|n| n.name == "src")
            .expect("src node");
        assert_eq!(src.path, "src");
        let main = &src.children[0];
        assert_eq!(main.path, "src/main.rs");
    }

    #[test]
    fn hidden_files_are_skipped_by_default() {
        let dir = sample();
        std::fs::write(dir.path().join(".env"), "SECRET=1").unwrap();
        let tree = build_tree(dir.path(), &TreeOptions::default()).unwrap();
        assert!(!tree.children.iter().any(|n| n.name == ".env"));

        let options = TreeOptions {
            include_hidden: true,
            ..TreeOptions::default()
        };
        let tree = build_tree(dir.path(), &options).unwrap();
        assert!(tree.children.iter().any(|n| n.name == ".env"));
    }

    #[test]
    fn search_finds_by_name() {
        let dir = sample();
        let hits = search(dir.path(), "readme", false, 10).unwrap();
        assert_eq!(hits.len(), 1);
        assert_eq!(hits[0].path, "README.md");
    }

    #[test]
    fn search_finds_by_content_with_line_number() {
        let dir = sample();
        let hits = search(dir.path(), "fn main", true, 10).unwrap();
        assert_eq!(hits.len(), 1);
        assert_eq!(hits[0].line, Some(1));
        assert!(hits[0].preview.as_ref().unwrap().contains("fn main"));
    }

    #[test]
    fn search_respects_the_limit() {
        let dir = sample();
        for i in 0..10 {
            std::fs::write(dir.path().join(format!("f{i}.txt")), "x").unwrap();
        }
        let hits = search(dir.path(), ".txt", false, 3).unwrap();
        assert_eq!(hits.len(), 3);
    }

    #[test]
    fn count_reports_files_and_directories() {
        let dir = sample();
        let tree = build_tree(dir.path(), &TreeOptions::default()).unwrap();
        let (files, dirs) = count(&tree);
        assert_eq!(files, 2);
        assert_eq!(dirs, 1);
    }

    #[test]
    fn max_depth_limits_descent() {
        let dir = sample();
        let options = TreeOptions {
            max_depth: 1,
            ..TreeOptions::default()
        };
        let tree = build_tree(dir.path(), &options).unwrap();
        let src = tree
            .children
            .iter()
            .find(|n| n.name == "src")
            .expect("src node");
        assert!(src.children.is_empty());
    }
}
