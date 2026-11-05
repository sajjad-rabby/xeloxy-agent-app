//! Per-source descriptions of where each platform keeps its data.
//!
//! Every platform lays its setup out differently. Rather than guessing in
//! the importer, each source has a profile that names the directories and
//! files XELOXY reads, and the format each config file is written in.

use std::path::{Path, PathBuf};

use crate::sources::MigrationSource;

/// The format a config file is written in.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ConfigFormat {
    /// Strict JSON.
    Json,
    /// JSON with comments and trailing commas.
    Jsonc,
    /// The YAML subset XELOXY reads.
    Yaml,
}

/// One config file the importer looks for.
#[derive(Debug, Clone, Copy)]
pub struct ConfigSpec {
    /// File name, relative to the source root.
    pub name: &'static str,
    pub format: ConfigFormat,
}

impl ConfigSpec {
    const fn new(name: &'static str, format: ConfigFormat) -> Self {
        Self { name, format }
    }
}

/// Where a source keeps each kind of artefact.
#[derive(Debug, Clone, Copy)]
pub struct SourceProfile {
    pub source: MigrationSource,
    /// Directories that hold skills, relative to the source root.
    pub skill_dirs: &'static [&'static str],
    /// Directories that hold memories, relative to the source root.
    pub memory_dirs: &'static [&'static str],
    /// Rule files, relative to the source root. A `*` matches one path segment.
    pub rule_files: &'static [&'static str],
    /// Config files, relative to the source root.
    pub config_files: &'static [ConfigSpec],
}

const OPENCODE_CONFIG: &[ConfigSpec] = &[
    ConfigSpec::new("opencode.json", ConfigFormat::Json),
    ConfigSpec::new("opencode.jsonc", ConfigFormat::Jsonc),
];
const CLAUDE_CONFIG: &[ConfigSpec] = &[
    ConfigSpec::new("claude_desktop_config.json", ConfigFormat::Json),
    ConfigSpec::new(".claude/settings.json", ConfigFormat::Json),
];
const OPENCLAW_CONFIG: &[ConfigSpec] = &[ConfigSpec::new("openclaw.json", ConfigFormat::Json)];
const HERMES_CONFIG: &[ConfigSpec] = &[
    ConfigSpec::new("config.yaml", ConfigFormat::Yaml),
    ConfigSpec::new("hermes.yaml", ConfigFormat::Yaml),
];
const CURSOR_CONFIG: &[ConfigSpec] = &[ConfigSpec::new("mcp.json", ConfigFormat::Json)];
const WINDSURF_CONFIG: &[ConfigSpec] = &[ConfigSpec::new("mcp.json", ConfigFormat::Json)];
const CLINE_CONFIG: &[ConfigSpec] = &[
    ConfigSpec::new("mcp.json", ConfigFormat::Json),
    ConfigSpec::new(".mcp.json", ConfigFormat::Json),
];
const DOT_CONFIG: &[ConfigSpec] = &[
    ConfigSpec::new("mcp.json", ConfigFormat::Json),
    ConfigSpec::new(".mcp.json", ConfigFormat::Json),
];
const OPENWORK_CONFIG: &[ConfigSpec] = &[ConfigSpec::new("config.json", ConfigFormat::Json)];
const LAYA_CONFIG: &[ConfigSpec] = &[ConfigSpec::new("config.json", ConfigFormat::Json)];

/// The profile for one source.
pub fn profile(source: MigrationSource) -> SourceProfile {
    match source {
        MigrationSource::OpenCode => SourceProfile {
            source,
            skill_dirs: &["skills", ".opencode/skills"],
            memory_dirs: &["memory", "memories", "wiki"],
            rule_files: &["AGENTS.md", "CLAUDE.md", "RULES.md"],
            config_files: OPENCODE_CONFIG,
        },
        MigrationSource::ClaudeCode => SourceProfile {
            source,
            skill_dirs: &["skills", ".claude/skills"],
            memory_dirs: &["memory", "memories", "projects"],
            rule_files: &["CLAUDE.md", "AGENTS.md", "RULES.md"],
            config_files: CLAUDE_CONFIG,
        },
        MigrationSource::OpenClaw => SourceProfile {
            source,
            skill_dirs: &["skills", ".openclaw/skills"],
            memory_dirs: &["memory", "memories"],
            rule_files: &["AGENTS.md", "RULES.md", "OPENCLAW.md"],
            config_files: OPENCLAW_CONFIG,
        },
        MigrationSource::Hermes => SourceProfile {
            source,
            skill_dirs: &["skills", ".hermes/skills"],
            memory_dirs: &["memory", "memories"],
            rule_files: &["AGENTS.md", "HERMES.md", "RULES.md"],
            config_files: HERMES_CONFIG,
        },
        MigrationSource::Cursor => SourceProfile {
            source,
            skill_dirs: &["skills", ".cursor/skills"],
            memory_dirs: &["memory", "memories"],
            rule_files: &[
                ".cursorrules",
                ".cursor/rules/*.mdc",
                ".cursor/rules/*.md",
                "rules/*.mdc",
                "rules/*.md",
                "AGENTS.md",
            ],
            config_files: CURSOR_CONFIG,
        },
        MigrationSource::Windsurf => SourceProfile {
            source,
            skill_dirs: &["skills", ".windsurf/skills"],
            memory_dirs: &["memory", "memories"],
            rule_files: &[
                ".windsurfrules",
                ".windsurf/rules/*.md",
                "rules/*.md",
                "AGENTS.md",
            ],
            config_files: WINDSURF_CONFIG,
        },
        MigrationSource::Cline => SourceProfile {
            source,
            skill_dirs: &["skills", ".cline/skills"],
            memory_dirs: &["memory", "memories"],
            rule_files: &[".clinerules", "AGENTS.md", "RULES.md"],
            config_files: CLINE_CONFIG,
        },
        MigrationSource::Dot => SourceProfile {
            source,
            skill_dirs: &["skills", ".dotfiles/skills"],
            memory_dirs: &["memory", "memories"],
            rule_files: &["AGENTS.md", "RULES.md", "DOT.md"],
            config_files: DOT_CONFIG,
        },
        MigrationSource::OpenWork => SourceProfile {
            source,
            skill_dirs: &["skills", ".openwork/skills"],
            memory_dirs: &["memory", "memories"],
            rule_files: &["AGENTS.md", "OPENWORK.md"],
            config_files: OPENWORK_CONFIG,
        },
        MigrationSource::Laya => SourceProfile {
            source,
            skill_dirs: &["skills", ".laya/skills", ".lai/skills"],
            memory_dirs: &["memory", "memories"],
            rule_files: &["AGENTS.md", "LAI.md", "RULES.md"],
            config_files: LAYA_CONFIG,
        },
    }
}

/// Expand a rule pattern into the files that match it.
///
/// A pattern is a path relative to the source root. A `*` matches any run of
/// characters inside one path segment, so `.cursor/rules/*.mdc` finds every
/// `.mdc` file in that directory.
pub fn expand_rule_pattern(root: &Path, pattern: &str) -> Vec<PathBuf> {
    if !pattern.contains('*') {
        let path = root.join(pattern);
        return if path.is_file() {
            vec![path]
        } else {
            Vec::new()
        };
    }

    let Some(parent) = pattern.rfind('/').map(|index| &pattern[..index]) else {
        return Vec::new();
    };
    let file_pattern = &pattern[parent.len() + 1..];
    let dir = root.join(parent);
    let Ok(entries) = std::fs::read_dir(&dir) else {
        return Vec::new();
    };

    let mut matches: Vec<PathBuf> = entries
        .flatten()
        .map(|entry| entry.path())
        .filter(|path| path.is_file())
        .filter(|path| {
            let Some(name) = path.file_name().and_then(|name| name.to_str()) else {
                return false;
            };
            matches_pattern(file_pattern, name)
        })
        .collect();
    matches.sort();
    matches
}

/// Match a file name against a pattern with one `*` wildcard.
fn matches_pattern(pattern: &str, name: &str) -> bool {
    match pattern.split_once('*') {
        Some((prefix, suffix)) => {
            name.len() >= prefix.len() + suffix.len()
                && name.starts_with(prefix)
                && name.ends_with(suffix)
        }
        None => pattern == name,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_source_has_a_profile() {
        for source in MigrationSource::all() {
            let profile = profile(source);
            assert_eq!(profile.source, source);
            assert!(!profile.config_files.is_empty());
        }
    }

    #[test]
    fn a_wildcard_matches_one_segment() {
        assert!(matches_pattern("*.mdc", "style.mdc"));
        assert!(!matches_pattern("*.mdc", "style.md"));
        assert!(matches_pattern("a*c", "abc"));
        assert!(!matches_pattern("a*c", "ab"));
    }

    #[test]
    fn a_plain_pattern_needs_an_exact_name() {
        assert!(matches_pattern("AGENTS.md", "AGENTS.md"));
        assert!(!matches_pattern("AGENTS.md", "AGENTS.mdx"));
    }
}
