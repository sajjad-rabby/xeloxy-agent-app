//! Data governance for the memory store.
//!
//! The wiki files are the authoritative record. The BM25 index and the
//! knowledge graph are derived artifacts that can always be rebuilt from
//! them. This module makes that rule explicit and provides the pieces the
//! directive asks for: atomic writes, backup and restore, export, forget,
//! retention, and a schema version that tells a reader when an artifact was
//! written by an older build.

use std::path::{Path, PathBuf};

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
/// The content goes to a temporary file in the same directory, the previous
/// version is moved aside, and only then is the new name put in place. If
/// the rename fails the previous version is put back.
pub fn write_atomic(path: &Path, contents: &str) -> Result<()> {
    let parent = path.parent().unwrap_or_else(|| Path::new("."));
    std::fs::create_dir_all(parent).map_err(|e| XeloxyError::io(parent, e))?;

    let file_name = path
        .file_name()
        .map(|name| name.to_string_lossy().to_string())
        .unwrap_or_else(|| "memory".to_string());
    let temp = parent.join(format!(".{file_name}.tmp"));
    let backup = parent.join(format!(".{file_name}.bak"));

    std::fs::write(&temp, contents).map_err(|e| XeloxyError::io(&temp, e))?;

    let had_previous = path.exists();
    if had_previous {
        let _ = std::fs::remove_file(&backup);
        std::fs::rename(path, &backup).map_err(|e| XeloxyError::io(path, e))?;
    }

    match std::fs::rename(&temp, path) {
        Ok(()) => {
            let _ = std::fs::remove_file(&backup);
            Ok(())
        }
        Err(error) => {
            // Put the previous version back rather than leaving a gap.
            if had_previous && backup.exists() {
                let _ = std::fs::rename(&backup, path);
            }
            let _ = std::fs::remove_file(&temp);
            Err(XeloxyError::io(path, error))
        }
    }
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

impl BackupManifest {
    /// Check every file against its recorded checksum.
    pub fn verify(&self, dir: &Path) -> Vec<String> {
        let mut problems = Vec::new();
        for file in &self.files {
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
