//! Data governance for the memory store.
//!
//! The wiki files are the authoritative record. The BM25 index and the
//! knowledge graph are derived artifacts that can always be rebuilt from
//! them. This module makes that rule explicit and provides the pieces the
//! directive asks for: atomic writes, backup and restore, export, forget,
//! retention, and a schema version that tells a reader when an artifact was
//! written by an older build.

use std::collections::HashSet;
use std::io::Write;
use std::path::{Component, Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};

use serde::{Deserialize, Serialize};
use xeloxy_core::{Result, XeloxyError};

/// The version of the on-disk memory format.
///
/// Bump this whenever the meaning of a stored field changes. A reader that
/// sees a different version rebuilds the derived artifacts instead of
/// trusting them.
pub const MEMORY_SCHEMA_VERSION: u32 = 1;

/// Write a file so that a crash never leaves a half-written artifact.
///
/// The content goes to a uniquely named temporary file in the same
/// directory, is flushed to disk, and is then renamed over the destination
/// in a single operation. The destination therefore always holds either the
/// complete previous version or the complete new one, and concurrent
/// writers never share a temporary name.
pub fn write_atomic(path: &Path, contents: &str) -> Result<()> {
    write_atomic_bytes(path, contents.as_bytes())
}

/// Byte-oriented form of [`write_atomic`], for content that is not
/// guaranteed to be valid UTF-8 (for example a restored backup file).
pub fn write_atomic_bytes(path: &Path, contents: &[u8]) -> Result<()> {
    static COUNTER: AtomicU64 = AtomicU64::new(0);

    let parent = match path.parent() {
        Some(parent) if !parent.as_os_str().is_empty() => parent.to_path_buf(),
        _ => PathBuf::from("."),
    };
    std::fs::create_dir_all(&parent).map_err(|e| XeloxyError::io(&parent, e))?;

    let file_name = path
        .file_name()
        .map(|name| name.to_string_lossy().to_string())
        .unwrap_or_else(|| "memory".to_string());

    // Create the temporary file exclusively, retrying with a fresh suffix
    // on the (vanishingly unlikely) chance of a name collision, so two
    // writers can never truncate each other's temporary file.
    let (temp, mut file) = loop {
        let sequence = COUNTER.fetch_add(1, Ordering::Relaxed);
        let nanos = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_nanos())
            .unwrap_or(0);
        let candidate = parent.join(format!(
            ".{file_name}.tmp-{}-{sequence}-{nanos:x}",
            std::process::id()
        ));
        match std::fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(&candidate)
        {
            Ok(file) => break (candidate, file),
            Err(error) if error.kind() == std::io::ErrorKind::AlreadyExists => continue,
            Err(error) => return Err(XeloxyError::io(&candidate, error)),
        }
    };

    let write_result = file.write_all(contents).and_then(|()| file.sync_all());
    drop(file);
    if let Err(error) = write_result {
        let _ = std::fs::remove_file(&temp);
        return Err(XeloxyError::io(&temp, error));
    }

    // `rename` replaces an existing destination atomically on Unix and on
    // Windows, so there is no window in which the destination is missing.
    // A bounded retry absorbs the transient sharing violations Windows can
    // report when several writers replace the same destination at once.
    let mut attempt = 0;
    loop {
        match std::fs::rename(&temp, path) {
            Ok(()) => break,
            Err(error) => {
                attempt += 1;
                if attempt >= 5 {
                    let _ = std::fs::remove_file(&temp);
                    return Err(XeloxyError::io(path, error));
                }
                std::thread::sleep(std::time::Duration::from_millis(5 * attempt));
            }
        }
    }

    // Make the rename itself durable. Best effort: the new content is
    // already in place, so a failure here must not report the write as
    // failed.
    #[cfg(unix)]
    {
        if let Ok(dir) = std::fs::File::open(&parent) {
            let _ = dir.sync_all();
        }
    }

    Ok(())
}

/// A corruption check for a stored file.
///
/// This is FNV-1a, not a cryptographic hash. It detects truncation and
/// accidental corruption in a backup; it is not a tamper-proof seal.
pub fn checksum(bytes: &[u8]) -> String {
    let mut hash: u64 = 0xcbf2_9ce4_8422_2325;
    for byte in bytes {
        hash ^= u64::from(*byte);
        hash = hash.wrapping_mul(0x0000_0100_0000_01b3);
    }
    format!("{hash:016x}")
}

/// When stored memory should be removed.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct RetentionPolicy {
    /// Drop pages that were not touched for this many days.
    #[serde(default)]
    pub max_age_days: Option<u32>,
    /// Drop pages whose confidence fell below this value.
    #[serde(default)]
    pub min_confidence: Option<f32>,
    /// Drop pages that carry this tag.
    #[serde(default)]
    pub drop_tag: Option<String>,
}

impl RetentionPolicy {
    /// A policy that keeps everything.
    pub fn keep_all() -> Self {
        Self::default()
    }

    /// A policy that drops anything older than `days`.
    pub fn older_than(days: u32) -> Self {
        Self {
            max_age_days: Some(days),
            ..Self::default()
        }
    }

    /// Whether the policy would remove anything at all.
    pub fn is_active(&self) -> bool {
        self.max_age_days.is_some() || self.min_confidence.is_some() || self.drop_tag.is_some()
    }
}

/// One file inside a backup.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct BackupFile {
    /// The file name inside the backup directory.
    pub name: String,
    /// The size in bytes.
    pub bytes: u64,
    /// The corruption check of the contents.
    pub checksum: String,
}

/// The manifest written next to a backup.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct BackupManifest {
    /// The memory schema version at the time of the backup.
    pub schema_version: u32,
    /// When the backup was taken.
    pub created_at_ms: u64,
    /// The workspace the backup belongs to.
    pub workspace_id: String,
    /// The files in the backup.
    pub files: Vec<BackupFile>,
}

/// Whether a manifest entry names a file a backup may legitimately hold.
///
/// Only plain file names are accepted: a wiki page (`*.md`) or one of the
/// two derived artifacts. Anything carrying a path separator, a drive or
/// stream qualifier, or a parent reference (`../escape.md`, an absolute
/// path, `sub/page.md`) is rejected, so joining the name onto a directory
/// can never escape that directory on Unix or on Windows.
pub fn is_valid_backup_file_name(name: &str) -> bool {
    if name == "index.json" || name == "graph.json" {
        return true;
    }
    if !name.ends_with(".md") || name.len() <= ".md".len() {
        return false;
    }
    // Reject both separators and `:` (drive letters / NTFS streams) on
    // every platform, not just the one this build runs on.
    if name.contains(['/', '\\', ':']) || name.chars().any(char::is_control) {
        return false;
    }
    // Exactly one normal component, identical to the whole name.
    let mut components = Path::new(name).components();
    matches!(components.next(), Some(Component::Normal(part)) if part == name)
        && components.next().is_none()
}

impl BackupManifest {
    /// Problems with the file names in the manifest, without touching disk.
    ///
    /// A restore checks this before reading or writing anything, so a
    /// crafted manifest cannot point a read or a write outside the backup
    /// or workspace directory. Duplicate names are rejected too (compared
    /// case-insensitively, since they would collide on Windows).
    pub fn file_name_problems(&self) -> Vec<String> {
        let mut problems = Vec::new();
        let mut seen: HashSet<String> = HashSet::new();
        for file in &self.files {
            if !is_valid_backup_file_name(&file.name) {
                problems.push(format!("{} is not a plain backup file name", file.name));
            }
            if !seen.insert(file.name.to_lowercase()) {
                problems.push(format!("{} appears more than once", file.name));
            }
        }
        problems
    }

    /// Check every file against its recorded checksum.
    pub fn verify(&self, dir: &Path) -> Vec<String> {
        let mut problems = self.file_name_problems();
        for file in &self.files {
            if !is_valid_backup_file_name(&file.name) {
                // Never read through an unchecked name.
                continue;
            }
            let path = dir.join(&file.name);
            let Ok(bytes) = std::fs::read(&path) else {
                problems.push(format!("{} is missing", file.name));
                continue;
            };
            if bytes.len() as u64 != file.bytes {
                problems.push(format!("{} has the wrong size", file.name));
                continue;
            }
            if checksum(&bytes) != file.checksum {
                problems.push(format!("{} failed its checksum", file.name));
            }
        }
        problems
    }
}

/// One document in an export bundle.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ExportedDocument {
    pub title: String,
    pub body: String,
    pub confidence: f32,
    pub created_at_ms: u64,
    pub updated_at_ms: u64,
    pub tags: Vec<String>,
    /// Where the fact came from.
    pub source: String,
    /// The workspace the fact belongs to.
    pub workspace_id: String,
}

/// A portable export of the memory store.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ExportBundle {
    /// The memory schema version.
    pub schema_version: u32,
    /// When the export was taken.
    pub exported_at_ms: u64,
    /// The workspace the export belongs to.
    pub workspace_id: String,
    /// The documents.
    pub documents: Vec<ExportedDocument>,
}

/// The state of the derived BM25 index.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct IndexStatus {
    /// The schema version the index was written with.
    pub schema_version: u32,
    /// Whether the index matches the current schema version.
    pub schema_current: bool,
    /// How many documents the index holds.
    pub indexed: usize,
    /// How many wiki pages exist on disk.
    pub pages: usize,
    /// Whether the index is out of date with the wiki.
    pub stale: bool,
    /// Why the index is stale, when it is.
    pub reason: Option<String>,
}

/// The default workspace identifier.
///
/// A workspace is the boundary a memory belongs to. The default keeps the
/// behaviour of a single-user install.
pub const DEFAULT_WORKSPACE: &str = "default";

/// The path of the backup directory for a store.
pub fn backup_dir(root: &Path, created_at_ms: u64) -> PathBuf {
    root.join("memory")
        .join("backups")
        .join(format!("backup-{created_at_ms}"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_atomic_write_leaves_the_file_in_place() {
        let dir = std::env::temp_dir().join(format!("xeloxy-atomic-{}", xeloxy_core::now_ms()));
        std::fs::create_dir_all(&dir).expect("dir");
        let path = dir.join("page.md");

        write_atomic(&path, "first").expect("write");
        assert_eq!(std::fs::read_to_string(&path).expect("read"), "first");

        write_atomic(&path, "second").expect("rewrite");
        assert_eq!(std::fs::read_to_string(&path).expect("read"), "second");

        // No temporary or backup files are left behind.
        let leftovers: Vec<String> = std::fs::read_dir(&dir)
            .expect("read dir")
            .flatten()
            .map(|entry| entry.file_name().to_string_lossy().to_string())
            .filter(|name| name != "page.md")
            .collect();
        assert!(leftovers.is_empty(), "unexpected leftovers: {leftovers:?}");

        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn concurrent_atomic_writes_never_tear_or_leak_temp_files() {
        let dir = std::env::temp_dir().join(format!(
            "xeloxy-atomic-concurrent-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map(|d| d.as_nanos())
                .unwrap_or(0)
        ));
        std::fs::create_dir_all(&dir).expect("dir");
        let path = dir.join("page.md");
        write_atomic(&path, "seed").expect("seed");

        let payloads: Vec<String> = (0..8)
            .map(|i| format!("payload-{i}-{}", "x".repeat(4096)))
            .collect();
        let barrier = std::sync::Arc::new(std::sync::Barrier::new(payloads.len()));
        let handles: Vec<_> = payloads
            .iter()
            .map(|payload| {
                let path = path.clone();
                let payload = payload.clone();
                let barrier = std::sync::Arc::clone(&barrier);
                std::thread::spawn(move || {
                    barrier.wait();
                    for _ in 0..10 {
                        write_atomic(&path, &payload).expect("concurrent write");
                    }
                })
            })
            .collect();
        for handle in handles {
            handle.join().expect("writer thread");
        }

        let final_content = std::fs::read_to_string(&path).expect("read");
        assert!(
            payloads.contains(&final_content),
            "the final content must be exactly one complete payload"
        );
        let leftovers: Vec<String> = std::fs::read_dir(&dir)
            .expect("read dir")
            .flatten()
            .map(|entry| entry.file_name().to_string_lossy().to_string())
            .filter(|name| name != "page.md")
            .collect();
        assert!(leftovers.is_empty(), "unexpected leftovers: {leftovers:?}");

        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn only_plain_backup_file_names_are_accepted() {
        for good in ["page.md", ".hidden.md", "index.json", "graph.json"] {
            assert!(is_valid_backup_file_name(good), "{good} must be accepted");
        }
        for bad in [
            "../escape.md",
            "..\\escape.md",
            "/etc/escape.md",
            "C:\\escape.md",
            "sub/page.md",
            "page.txt",
            "manifest.json",
            ".md",
            "",
        ] {
            assert!(!is_valid_backup_file_name(bad), "{bad} must be rejected");
        }
    }

    #[test]
    fn the_checksum_notices_a_changed_file() {
        let dir = std::env::temp_dir().join(format!("xeloxy-sum-{}", xeloxy_core::now_ms()));
        std::fs::create_dir_all(&dir).expect("dir");
        let path = dir.join("page.md");
        std::fs::write(&path, "original").expect("write");

        let manifest = BackupManifest {
            schema_version: MEMORY_SCHEMA_VERSION,
            created_at_ms: xeloxy_core::now_ms(),
            workspace_id: DEFAULT_WORKSPACE.to_string(),
            files: vec![BackupFile {
                name: "page.md".to_string(),
                bytes: 8,
                checksum: checksum(b"original"),
            }],
        };
        assert!(manifest.verify(&dir).is_empty());

        std::fs::write(&path, "tampered").expect("write");
        let problems = manifest.verify(&dir);
        assert_eq!(problems.len(), 1);
        assert!(problems[0].contains("checksum"));

        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_retention_policy_knows_when_it_is_active() {
        assert!(!RetentionPolicy::keep_all().is_active());
        assert!(RetentionPolicy::older_than(30).is_active());
    }
}
