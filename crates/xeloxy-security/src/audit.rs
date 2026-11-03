//! Secret-free audit log.
//!
//! Every sensitive action — a tool call, an approval, a file modification, a
//! connector action, a credential change — is appended to a JSON Lines file.
//! Values pass through the [`Redactor`] first, so the log is safe to attach to
//! a support bundle.

use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

use crate::redact::Redactor;

/// The kind of event that was recorded.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum AuditKind {
    ToolCall,
    Approval,
    FileModified,
    Connector,
    Credential,
    Command,
    Permission,
    Session,
    Error,
}

impl AuditKind {
    pub fn as_str(&self) -> &'static str {
        match self {
            AuditKind::ToolCall => "tool_call",
            AuditKind::Approval => "approval",
            AuditKind::FileModified => "file_modified",
            AuditKind::Connector => "connector",
            AuditKind::Credential => "credential",
            AuditKind::Command => "command",
            AuditKind::Permission => "permission",
            AuditKind::Session => "session",
            AuditKind::Error => "error",
        }
    }
}

/// One audit record.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AuditEntry {
    pub time: chrono::DateTime<chrono::Utc>,
    pub kind: AuditKind,
    /// What happened, in plain language.
    pub action: String,
    /// Which agent/task performed it.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub actor: Option<String>,
    /// The capability involved, when relevant.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub capability: Option<String>,
    /// Whether the action was allowed, denied or needed approval.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub outcome: Option<String>,
    /// Extra context. Always redacted before it is written.
    #[serde(default, skip_serializing_if = "serde_json::Map::is_empty")]
    pub detail: serde_json::Map<String, serde_json::Value>,
}

/// Append-only audit log.
#[derive(Debug, Clone)]
pub struct AuditLog {
    path: PathBuf,
    redactor: Redactor,
}

impl AuditLog {
    /// Create a log writing to `path`.
    pub fn new(path: impl AsRef<Path>, redactor: Redactor) -> Self {
        Self {
            path: path.as_ref().to_path_buf(),
            redactor,
        }
    }

    /// Where the log is written.
    pub fn path(&self) -> &Path {
        &self.path
    }

    /// Record an event.
    pub fn record(
        &self,
        kind: AuditKind,
        action: impl Into<String>,
        actor: Option<&str>,
        capability: Option<&str>,
        outcome: Option<&str>,
        detail: serde_json::Value,
    ) {
        let detail = match detail {
            serde_json::Value::Object(map) => map,
            other => {
                let mut map = serde_json::Map::new();
                map.insert("value".to_string(), other);
                map
            }
        };

        let entry = AuditEntry {
            time: chrono::Utc::now(),
            kind,
            action: action.into(),
            actor: actor.map(str::to_string),
            capability: capability.map(str::to_string),
            outcome: outcome.map(str::to_string),
            detail,
        };

        let redacted = self
            .redactor
            .redact_json(&serde_json::to_value(&entry).unwrap_or_default());
        let line = match serde_json::to_string(&redacted) {
            Ok(line) => line,
            Err(err) => {
                tracing::warn!(target: "xeloxy::security", "audit serialisation failed: {err}");
                return;
            }
        };

        if let Some(parent) = self.path.parent() {
            let _ = std::fs::create_dir_all(parent);
        }

        // Append-only, one JSON object per line.
        let result = std::fs::OpenOptions::new()
            .create(true)
            .append(true)
            .open(&self.path)
            .and_then(|mut file| {
                use std::io::Write;
                file.write_all(line.as_bytes())?;
                file.write_all(b"\n")
            });

        if let Err(err) = result {
            tracing::warn!(target: "xeloxy::security", "audit write failed: {err}");
        }
    }

    /// Read the log back, newest last.
    pub fn read_all(&self) -> Vec<AuditEntry> {
        let Ok(text) = std::fs::read_to_string(&self.path) else {
            return Vec::new();
        };
        text.lines()
            .filter(|line| !line.trim().is_empty())
            .filter_map(|line| serde_json::from_str::<AuditEntry>(line).ok())
            .collect()
    }

    /// Read the last `limit` entries.
    pub fn tail(&self, limit: usize) -> Vec<AuditEntry> {
        let all = self.read_all();
        let start = all.len().saturating_sub(limit);
        all[start..].to_vec()
    }

    /// Delete the log (used by the "clear audit log" control).
    pub fn clear(&self) -> std::io::Result<()> {
        if self.path.exists() {
            std::fs::remove_file(&self.path)?;
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn writes_and_reads_entries() {
        let dir = tempfile::tempdir().unwrap();
        let log = AuditLog::new(dir.path().join("audit.jsonl"), Redactor::new());
        log.record(
            AuditKind::ToolCall,
            "read file",
            Some("agent-1"),
            Some("fs_read"),
            Some("allow"),
            serde_json::json!({"path": "src/main.rs"}),
        );
        let entries = log.read_all();
        assert_eq!(entries.len(), 1);
        assert_eq!(entries[0].kind, AuditKind::ToolCall);
        assert_eq!(entries[0].capability.as_deref(), Some("fs_read"));
    }

    #[test]
    fn secrets_never_reach_the_log() {
        // Assembled at run time, so that no credential-shaped literal sits
        // in the tree for a secret scanner to find.
        let key = format!("nvapi-{}", "XELOXY-FIXTURE-NOT-A-KEY-0123456789");
        let dir = tempfile::tempdir().unwrap();
        let redactor = Redactor::new();
        redactor.register_labeled("nvidia", &key);
        let log = AuditLog::new(dir.path().join("audit.jsonl"), redactor);
        log.record(
            AuditKind::Credential,
            "set provider key",
            None,
            Some("cloud_model"),
            Some("allow"),
            serde_json::json!({"value": key}),
        );
        let raw = std::fs::read_to_string(log.path()).unwrap();
        assert!(!raw.contains("XELOXY-FIXTURE-NOT-A-KEY-0123456789"));
        assert!(raw.contains("REDACTED"));
    }

    #[test]
    fn tail_returns_the_newest_entries() {
        let dir = tempfile::tempdir().unwrap();
        let log = AuditLog::new(dir.path().join("audit.jsonl"), Redactor::new());
        for i in 0..10 {
            log.record(
                AuditKind::Session,
                format!("event {i}"),
                None,
                None,
                None,
                serde_json::json!({}),
            );
        }
        let tail = log.tail(3);
        assert_eq!(tail.len(), 3);
        assert_eq!(tail[2].action, "event 9");
    }
}
