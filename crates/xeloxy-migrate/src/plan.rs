//! Migration planning: what would be imported from a source.

use std::path::PathBuf;

use serde::{Deserialize, Serialize};

use crate::sources::MigrationSource;

/// The kind of artefact being imported.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum ItemKind {
    Skill,
    Memory,
    Rule,
    ProviderKey,
    McpServer,
    Agent,
}

impl ItemKind {
    pub fn as_str(&self) -> &'static str {
        match self {
            ItemKind::Skill => "skill",
            ItemKind::Memory => "memory",
            ItemKind::Rule => "rule",
            ItemKind::ProviderKey => "provider-key",
            ItemKind::McpServer => "mcp-server",
            ItemKind::Agent => "agent",
        }
    }
}

/// The payload carried by a migration item.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "kebab-case")]
pub enum MigrationPayload {
    /// Raw file contents.
    Text { content: String },
    /// A JSON document.
    Json { value: serde_json::Value },
    /// A key/value pair (provider keys).
    KeyValue { key: String, value: String },
}

/// One importable artefact.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct MigrationItem {
    pub kind: ItemKind,
    /// Where the artefact came from.
    pub source_path: PathBuf,
    /// Where it will land inside XELOXY.
    pub target_path: PathBuf,
    pub payload: MigrationPayload,
    /// Short description shown in the migration preview.
    pub label: String,
}

/// A complete migration preview.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct MigrationPlan {
    pub source: MigrationSource,
    pub items: Vec<MigrationItem>,
    pub warnings: Vec<String>,
}

impl MigrationPlan {
    pub fn new(source: MigrationSource) -> Self {
        Self {
            source,
            items: Vec::new(),
            warnings: Vec::new(),
        }
    }

    pub fn is_empty(&self) -> bool {
        self.items.is_empty()
    }

    /// Counts per artefact kind.
    pub fn counts(&self) -> Vec<(ItemKind, usize)> {
        let mut counts: Vec<(ItemKind, usize)> = Vec::new();
        for item in &self.items {
            match counts.iter_mut().find(|(kind, _)| *kind == item.kind) {
                Some((_, count)) => *count += 1,
                None => counts.push((item.kind, 1)),
            }
        }
        counts
    }
}
