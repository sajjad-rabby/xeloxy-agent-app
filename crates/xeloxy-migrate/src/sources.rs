//! Detection of importable setups from other agent platforms.

use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

/// A platform XELOXY can import from.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum MigrationSource {
    OpenCode,
    ClaudeCode,
    OpenClaw,
    Hermes,
    Cursor,
    Windsurf,
    Cline,
    Dot,
    OpenWork,
    Laya,
}

impl MigrationSource {
    pub fn as_str(&self) -> &'static str {
        match self {
            MigrationSource::OpenCode => "opencode",
            MigrationSource::ClaudeCode => "claude-code",
            MigrationSource::OpenClaw => "openclaw",
            MigrationSource::Hermes => "hermes",
            MigrationSource::Cursor => "cursor",
            MigrationSource::Windsurf => "windsurf",
            MigrationSource::Cline => "cline",
            MigrationSource::Dot => "dot",
            MigrationSource::OpenWork => "openwork",
            MigrationSource::Laya => "laya",
        }
    }

    pub fn label(&self) -> &'static str {
        match self {
            MigrationSource::OpenCode => "OpenCode",
            MigrationSource::ClaudeCode => "Claude Code",
            MigrationSource::OpenClaw => "OpenClaw",
            MigrationSource::Hermes => "Hermes Agent",
            MigrationSource::Cursor => "Cursor",
            MigrationSource::Windsurf => "Windsurf",
            MigrationSource::Cline => "Cline",
            MigrationSource::Dot => "Dot",
            MigrationSource::OpenWork => "OpenWork",
            MigrationSource::Laya => "Laya / LAI",
        }
    }

    pub fn all() -> [MigrationSource; 10] {
        [
            MigrationSource::OpenCode,
            MigrationSource::ClaudeCode,
            MigrationSource::OpenClaw,
            MigrationSource::Hermes,
            MigrationSource::Cursor,
            MigrationSource::Windsurf,
            MigrationSource::Cline,
            MigrationSource::Dot,
            MigrationSource::OpenWork,
            MigrationSource::Laya,
        ]
    }

    /// Parse a source name from the CLI.
    /// The name serde writes for this source in the JSON API.
    pub fn serde_name(&self) -> &'static str {
        match self {
            MigrationSource::OpenCode => "open-code",
            MigrationSource::ClaudeCode => "claude-code",
            MigrationSource::OpenClaw => "open-claw",
            MigrationSource::Hermes => "hermes",
            MigrationSource::Cursor => "cursor",
            MigrationSource::Windsurf => "windsurf",
            MigrationSource::Cline => "cline",
            MigrationSource::Dot => "dot",
            MigrationSource::OpenWork => "open-work",
            MigrationSource::Laya => "laya",
        }
    }

    pub fn parse(value: &str) -> Option<Self> {
        let needle = value.trim().to_ascii_lowercase().replace('_', "-");
        Self::all().into_iter().find(|source| {
            source.as_str() == needle
                || source.serde_name() == needle
                || source.label().to_ascii_lowercase() == needle
        })
    }
}

/// The current user's home directory, without pulling in a crate dependency.
pub fn home_dir() -> Option<PathBuf> {
    for key in ["USERPROFILE", "HOME"] {
        if let Ok(value) = std::env::var(key) {
            if !value.trim().is_empty() {
                return Some(PathBuf::from(value));
            }
        }
    }
    None
}

/// Finds candidate directories and files for each source.
pub struct SourceDetector {
    home: PathBuf,
    workspace: PathBuf,
}

impl SourceDetector {
    pub fn new(home: impl Into<PathBuf>, workspace: impl Into<PathBuf>) -> Self {
        Self {
            home: home.into(),
            workspace: workspace.into(),
        }
    }

    /// Detector rooted at the current user's home and working directory.
    pub fn discover() -> Self {
        let home = home_dir().unwrap_or_else(|| PathBuf::from("."));
        let workspace = std::env::current_dir().unwrap_or_else(|_| PathBuf::from("."));
        Self::new(home, workspace)
    }

    /// Directories that may hold a setup for the given source.
    pub fn candidate_dirs(&self, source: MigrationSource) -> Vec<PathBuf> {
        let home = &self.home;
        let workspace = &self.workspace;
        match source {
            MigrationSource::OpenCode => vec![
                home.join(".config").join("opencode"),
                home.join(".opencode"),
                workspace.join(".opencode"),
            ],
            MigrationSource::ClaudeCode => vec![home.join(".claude"), workspace.join(".claude")],
            MigrationSource::OpenClaw => vec![home.join(".openclaw"), workspace.join(".openclaw")],
            MigrationSource::Hermes => vec![home.join(".hermes"), workspace.join(".hermes")],
            MigrationSource::Cursor => vec![home.join(".cursor"), workspace.join(".cursor")],
            MigrationSource::Windsurf => vec![home.join(".windsurf"), workspace.join(".windsurf")],
            MigrationSource::Cline => vec![home.join(".cline"), workspace.join(".cline")],
            MigrationSource::Dot => vec![home.join(".dotfiles"), workspace.join(".dotfiles")],
            MigrationSource::OpenWork => vec![home.join(".openwork"), workspace.join(".openwork")],
            MigrationSource::Laya => vec![
                home.join(".laya"),
                home.join(".lai"),
                workspace.join(".laya"),
            ],
        }
    }

    /// Individual files that may hold rules, keys or MCP definitions.
    pub fn candidate_files(&self, source: MigrationSource) -> Vec<PathBuf> {
        let home = &self.home;
        let workspace = &self.workspace;
        match source {
            MigrationSource::OpenCode => vec![
                home.join(".config").join("opencode").join("opencode.json"),
                home.join(".opencode.json"),
                workspace.join("opencode.json"),
                workspace.join("opencode.jsonc"),
            ],
            MigrationSource::ClaudeCode => vec![
                home.join(".claude").join("CLAUDE.md"),
                workspace.join("CLAUDE.md"),
                home.join(".claude").join("claude_desktop_config.json"),
                workspace.join(".claude_desktop_config.json"),
            ],
            MigrationSource::OpenClaw => vec![
                home.join(".openclaw").join("openclaw.json"),
                workspace.join("openclaw.json"),
            ],
            MigrationSource::Hermes => vec![
                home.join(".hermes").join("config.yaml"),
                home.join(".hermes").join("hermes.yaml"),
                workspace.join("hermes.yaml"),
            ],
            MigrationSource::Cursor => {
                vec![workspace.join(".cursorrules"), home.join(".cursorrules")]
            }
            MigrationSource::Windsurf => vec![
                workspace.join(".windsurfrules"),
                home.join(".windsurfrules"),
            ],
            MigrationSource::Cline => vec![
                workspace.join(".clinerules"),
                home.join(".clinerules"),
                workspace.join(".mcp.json"),
            ],
            MigrationSource::Dot => vec![workspace.join(".mcp.json"), home.join(".mcp.json")],
            MigrationSource::OpenWork => vec![
                home.join(".openwork").join("config.json"),
                workspace.join(".openwork").join("config.json"),
            ],
            MigrationSource::Laya => vec![
                home.join(".laya").join("config.json"),
                home.join(".lai").join("config.json"),
            ],
        }
    }

    /// Sources that actually exist on this machine.
    pub fn detect(&self) -> Vec<MigrationSource> {
        MigrationSource::all()
            .into_iter()
            .filter(|source| {
                self.candidate_dirs(*source).iter().any(|d| d.is_dir())
                    || self.candidate_files(*source).iter().any(|f| f.is_file())
            })
            .collect()
    }

    /// The first existing directory for a source.
    pub fn existing_dir(&self, source: MigrationSource) -> Option<PathBuf> {
        self.candidate_dirs(source).into_iter().find(|d| d.is_dir())
    }

    /// The first existing file for a source.
    pub fn existing_file(&self, source: MigrationSource) -> Option<PathBuf> {
        self.candidate_files(source)
            .into_iter()
            .find(|f| f.is_file())
    }

    pub fn home(&self) -> &Path {
        &self.home
    }

    pub fn workspace(&self) -> &Path {
        &self.workspace
    }
}
