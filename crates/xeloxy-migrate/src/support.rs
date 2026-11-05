//! What each source can actually import, and what it cannot.
//!
//! The migration engine is deliberately honest about coverage. A source that
//! stores its rules in a format XELOXY cannot read is reported as
//! `unsupported` for that data type rather than being quietly skipped, and
//! every partial import lists what was left behind.

use serde::{Deserialize, Serialize};

use crate::sources::MigrationSource;

/// How completely a data type is imported from a source.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum SupportLevel {
    /// Everything of this type is imported.
    Full,
    /// Some of it is imported; the omissions are listed.
    Partial,
    /// Nothing of this type is imported.
    Unsupported,
}

impl SupportLevel {
    pub fn as_str(&self) -> &'static str {
        match self {
            SupportLevel::Full => "full",
            SupportLevel::Partial => "partial",
            SupportLevel::Unsupported => "unsupported",
        }
    }
}

/// The support matrix for one source.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct SourceSupport {
    pub source: MigrationSource,
    pub skills: SupportLevel,
    pub memories: SupportLevel,
    pub rules: SupportLevel,
    pub provider_keys: SupportLevel,
    pub mcp_servers: SupportLevel,
    /// What is not imported, and why.
    pub omissions: Vec<String>,
}

/// The support matrix for every source XELOXY can import from.
pub fn support_matrix() -> Vec<SourceSupport> {
    MigrationSource::all()
        .into_iter()
        .map(|source| {
            let (skills, memories, rules, provider_keys, mcp_servers, omissions) = match source {
                MigrationSource::OpenCode => (
                    SupportLevel::Full,
                    SupportLevel::Full,
                    SupportLevel::Full,
                    SupportLevel::Partial,
                    SupportLevel::Full,
                    vec![
                        "provider keys are imported by name; a key value is only imported when the \
                         source config carries it inline, and it is stored in the OS credential \
                         vault rather than on disk"
                            .to_string(),
                        "OpenCode plugins, agents and commands are not imported".to_string(),
                    ],
                ),
                MigrationSource::ClaudeCode => (
                    SupportLevel::Full,
                    SupportLevel::Full,
                    SupportLevel::Full,
                    SupportLevel::Unsupported,
                    SupportLevel::Full,
                    vec![
                        "Claude Code stores no provider keys, so there is nothing to import"
                            .to_string(),
                        "Claude Code conversation history and project transcripts are not imported"
                            .to_string(),
                    ],
                ),
                MigrationSource::OpenClaw => (
                    SupportLevel::Full,
                    SupportLevel::Full,
                    SupportLevel::Full,
                    SupportLevel::Partial,
                    SupportLevel::Full,
                    vec![
                        "provider keys are imported by name; a key value is only imported when the \
                         source config carries it inline"
                            .to_string(),
                    ],
                ),
                MigrationSource::Hermes => (
                    SupportLevel::Full,
                    SupportLevel::Full,
                    SupportLevel::Full,
                    SupportLevel::Partial,
                    SupportLevel::Full,
                    vec![
                        "the Hermes YAML config is read with a subset parser: nested maps, lists \
                         and scalars are understood, but anchors, multi-document streams and \
                         block scalars are not"
                            .to_string(),
                        "provider keys are imported by name; a key value is only imported when the \
                         source config carries it inline"
                            .to_string(),
                    ],
                ),
                MigrationSource::Cursor => (
                    SupportLevel::Full,
                    SupportLevel::Full,
                    SupportLevel::Full,
                    SupportLevel::Unsupported,
                    SupportLevel::Full,
                    vec![
                        "Cursor stores no provider keys, so there is nothing to import".to_string(),
                        "Cursor `.mdc` rules are imported as plain text; the frontmatter fields \
                         Cursor adds to them are not interpreted"
                            .to_string(),
                    ],
                ),
                MigrationSource::Windsurf => (
                    SupportLevel::Full,
                    SupportLevel::Full,
                    SupportLevel::Full,
                    SupportLevel::Unsupported,
                    SupportLevel::Full,
                    vec![
                        "Windsurf stores no provider keys, so there is nothing to import"
                            .to_string(),
                    ],
                ),
                MigrationSource::Cline => (
                    SupportLevel::Full,
                    SupportLevel::Full,
                    SupportLevel::Full,
                    SupportLevel::Unsupported,
                    SupportLevel::Full,
                    vec![
                        "Cline stores no provider keys, so there is nothing to import".to_string(),
                        "Cline task history and checkpoints are not imported".to_string(),
                    ],
                ),
                MigrationSource::Dot => (
                    SupportLevel::Full,
                    SupportLevel::Full,
                    SupportLevel::Full,
                    SupportLevel::Unsupported,
                    SupportLevel::Full,
                    vec!["Dot stores no provider keys, so there is nothing to import".to_string()],
                ),
                MigrationSource::OpenWork => (
                    SupportLevel::Full,
                    SupportLevel::Full,
                    SupportLevel::Full,
                    SupportLevel::Partial,
                    SupportLevel::Full,
                    vec![
                        "provider keys are imported by name; a key value is only imported when the \
                         source config carries it inline"
                            .to_string(),
                        "OpenWork Automations and remote skills are not imported".to_string(),
                    ],
                ),
                MigrationSource::Laya => (
                    SupportLevel::Full,
                    SupportLevel::Full,
                    SupportLevel::Full,
                    SupportLevel::Partial,
                    SupportLevel::Full,
                    vec![
                        "provider keys are imported by name; a key value is only imported when the \
                         source config carries it inline"
                            .to_string(),
                        "Laya agent definitions and workflow blueprints are not imported"
                            .to_string(),
                    ],
                ),
            };

            SourceSupport {
                source,
                skills,
                memories,
                rules,
                provider_keys,
                mcp_servers,
                omissions,
            }
        })
        .collect()
}

/// The support entry for one source.
pub fn support_for(source: MigrationSource) -> SourceSupport {
    support_matrix()
        .into_iter()
        .find(|entry| entry.source == source)
        .expect("every source has a support entry")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_source_has_a_support_entry() {
        let matrix = support_matrix();
        assert_eq!(matrix.len(), MigrationSource::all().len());
        for source in MigrationSource::all() {
            let entry = support_for(source);
            assert_eq!(entry.source, source);
        }
    }

    #[test]
    fn a_partial_import_lists_its_omissions() {
        let entry = support_for(MigrationSource::OpenCode);
        assert_eq!(entry.provider_keys, SupportLevel::Partial);
        assert!(!entry.omissions.is_empty());
    }

    #[test]
    fn a_source_without_keys_says_so() {
        let entry = support_for(MigrationSource::Cursor);
        assert_eq!(entry.provider_keys, SupportLevel::Unsupported);
        assert!(entry
            .omissions
            .iter()
            .any(|line| line.contains("no provider keys")));
    }
}
