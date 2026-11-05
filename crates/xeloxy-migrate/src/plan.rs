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

/// A provider key found in a source config.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ProviderKeyImport {
    /// The provider the key belongs to, as the source named it.
    pub provider: String,
    /// The environment variable the source expected the key in.
    pub env_key: String,
    /// The key value, when the source config carried it inline.
    ///
    /// A value is never written to disk. It is handed to the OS credential
    /// vault and the manifest records only that it was imported.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub value: Option<String>,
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
    /// MCP server definitions, merged into the registry on apply.
    McpServers { servers: Vec<serde_json::Value> },
    /// Provider keys, merged into the key manifest on apply.
    ProviderKeys { keys: Vec<ProviderKeyImport> },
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

impl MigrationItem {
    /// Whether the item merges into a file that may already exist.
    ///
    /// Merging items are applied even when their target is present, because
    /// the point is to add to what is there rather than replace it.
    pub fn merges(&self) -> bool {
        matches!(
            self.payload,
            MigrationPayload::McpServers { .. } | MigrationPayload::ProviderKeys { .. }
        )
    }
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

    /// A fingerprint of the plan's contents.
    ///
    /// The preview shows the user exactly what will be written. When the
    /// apply step arrives, the plan is rebuilt and its fingerprint compared
    /// with the one the user reviewed. If the source changed in between, the
    /// fingerprint differs and the apply is refused rather than importing
    /// something the user never saw.
    pub fn fingerprint(&self) -> String {
        let mut hash: u64 = 0xcbf2_9ce4_8422_2325;
        let mut feed = |bytes: &[u8]| {
            for byte in bytes {
                hash ^= u64::from(*byte);
                hash = hash.wrapping_mul(0x0000_0100_0000_01b3);
            }
        };
        feed(self.source.as_str().as_bytes());
        for item in &self.items {
            feed(item.kind.as_str().as_bytes());
            feed(item.source_path.to_string_lossy().as_bytes());
            feed(item.target_path.to_string_lossy().as_bytes());
            feed(item.label.as_bytes());
            match &item.payload {
                MigrationPayload::Text { content } => feed(content.as_bytes()),
                MigrationPayload::Json { value } => {
                    feed(value.to_string().as_bytes());
                }
                MigrationPayload::KeyValue { key, value } => {
                    feed(key.as_bytes());
                    feed(value.as_bytes());
                }
                MigrationPayload::McpServers { servers } => {
                    for server in servers {
                        feed(server.to_string().as_bytes());
                    }
                }
                MigrationPayload::ProviderKeys { keys } => {
                    for key in keys {
                        feed(key.provider.as_bytes());
                        feed(key.env_key.as_bytes());
                        feed(key.value.as_deref().unwrap_or("").as_bytes());
                    }
                }
            }
        }
        format!("{hash:016x}")
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample() -> MigrationPlan {
        let mut plan = MigrationPlan::new(MigrationSource::OpenCode);
        plan.items.push(MigrationItem {
            kind: ItemKind::Skill,
            source_path: PathBuf::from("/tmp/a/SKILL.md"),
            target_path: PathBuf::from("/out/a/SKILL.md"),
            payload: MigrationPayload::Text {
                content: "hello".to_string(),
            },
            label: "skill `a`".to_string(),
        });
        plan
    }

    #[test]
    fn the_fingerprint_is_stable() {
        assert_eq!(sample().fingerprint(), sample().fingerprint());
    }

    #[test]
    fn the_fingerprint_changes_with_the_content() {
        let first = sample().fingerprint();
        let mut second = sample();
        second.items[0].payload = MigrationPayload::Text {
            content: "changed".to_string(),
        };
        assert_ne!(first, second.fingerprint());
    }

    #[test]
    fn the_fingerprint_changes_with_the_target() {
        let first = sample().fingerprint();
        let mut second = sample();
        second.items[0].target_path = PathBuf::from("/out/b/SKILL.md");
        assert_ne!(first, second.fingerprint());
    }

    #[test]
    fn merge_items_are_marked_as_merging() {
        let mut plan = MigrationPlan::new(MigrationSource::OpenCode);
        plan.items.push(MigrationItem {
            kind: ItemKind::McpServer,
            source_path: PathBuf::from("/tmp/opencode.json"),
            target_path: PathBuf::from("/out/mcp/servers.json"),
            payload: MigrationPayload::McpServers { servers: vec![] },
            label: "MCP servers".to_string(),
        });
        assert!(plan.items[0].merges());
    }
}
