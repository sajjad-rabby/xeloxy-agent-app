//! Building and applying migration plans.

use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};
use xeloxy_core::{Result, XeloxyError, XeloxyPaths};

use crate::plan::{ItemKind, MigrationItem, MigrationPayload, MigrationPlan};
use crate::sources::{MigrationSource, SourceDetector};

/// The outcome of applying a plan.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct MigrationReport {
    pub source: MigrationSource,
    pub imported: usize,
    pub skipped: usize,
    pub written: Vec<String>,
    pub warnings: Vec<String>,
}

/// Builds and applies migration plans.
pub struct MigrationEngine {
    paths: XeloxyPaths,
    detector: SourceDetector,
}

impl MigrationEngine {
    pub fn new(paths: XeloxyPaths, detector: SourceDetector) -> Self {
        Self { paths, detector }
    }

    /// Engine rooted at the current user's home and working directory.
    pub fn discover(paths: XeloxyPaths) -> Self {
        Self::new(paths, SourceDetector::discover())
    }

    pub fn detector(&self) -> &SourceDetector {
        &self.detector
    }

    /// Sources available on this machine.
    pub fn detect_sources(&self) -> Vec<MigrationSource> {
        self.detector.detect()
    }

    /// Build a plan for one source. `path` overrides the detected location.
    pub fn plan(&self, source: MigrationSource, path: Option<&Path>) -> Result<MigrationPlan> {
        let mut plan = MigrationPlan::new(source);

        let root = match path {
            Some(path) => path.to_path_buf(),
            None => self
                .detector
                .existing_dir(source)
                .or_else(|| {
                    self.detector
                        .existing_file(source)
                        .map(|f| f.parent().unwrap().to_path_buf())
                })
                .ok_or_else(|| {
                    XeloxyError::Migration(format!("no {} setup found", source.label()))
                })?,
        };

        if !root.exists() {
            return Err(XeloxyError::Migration(format!(
                "{} path does not exist: {}",
                source.label(),
                root.display()
            )));
        }

        self.collect_skills(source, &root, &mut plan);
        self.collect_memories(source, &root, &mut plan);
        self.collect_rules(source, &root, &mut plan);
        self.collect_config(source, &root, &mut plan);

        if plan.items.is_empty() {
            plan.warnings.push(format!(
                "no importable artefacts found under {}",
                root.display()
            ));
        }

        Ok(plan)
    }

    /// Apply a plan. With `dry_run` nothing is written.
    pub fn apply(&self, plan: &MigrationPlan, dry_run: bool) -> Result<MigrationReport> {
        let mut report = MigrationReport {
            source: plan.source,
            imported: 0,
            skipped: 0,
            written: Vec::new(),
            warnings: plan.warnings.clone(),
        };

        for item in &plan.items {
            if item.target_path.exists() {
                report.skipped += 1;
                report
                    .warnings
                    .push(format!("skipped existing {}", item.target_path.display()));
                continue;
            }
            if dry_run {
                report.imported += 1;
                report
                    .written
                    .push(item.target_path.to_string_lossy().to_string());
                continue;
            }
            match self.write_item(item) {
                Ok(()) => {
                    report.imported += 1;
                    report
                        .written
                        .push(item.target_path.to_string_lossy().to_string());
                }
                Err(err) => {
                    report.skipped += 1;
                    report.warnings.push(format!("{}: {err}", item.label));
                }
            }
        }

        Ok(report)
    }

    fn write_item(&self, item: &MigrationItem) -> Result<()> {
        if let Some(parent) = item.target_path.parent() {
            std::fs::create_dir_all(parent).map_err(|e| XeloxyError::io(parent, e))?;
        }
        let content = match &item.payload {
            MigrationPayload::Text { content } => content.clone(),
            MigrationPayload::Json { value } => {
                serde_json::to_string_pretty(value).unwrap_or_else(|_| "{}".to_string())
            }
            MigrationPayload::KeyValue { key, value } => {
                format!("{key}={value}\n")
            }
        };
        std::fs::write(&item.target_path, content)
            .map_err(|e| XeloxyError::io(&item.target_path, e))
    }

    fn collect_skills(&self, source: MigrationSource, root: &Path, plan: &mut MigrationPlan) {
        let skills_dir = root.join("skills");
        let Ok(entries) = std::fs::read_dir(&skills_dir) else {
            return;
        };
        for entry in entries.flatten() {
            let path = entry.path();
            if !path.is_dir() {
                continue;
            }
            let skill_file = path.join("SKILL.md");
            if !skill_file.is_file() {
                continue;
            }
            let Ok(content) = std::fs::read_to_string(&skill_file) else {
                continue;
            };
            let name = path
                .file_name()
                .unwrap_or_default()
                .to_string_lossy()
                .to_string();
            plan.items.push(MigrationItem {
                kind: ItemKind::Skill,
                source_path: skill_file,
                target_path: self.paths.skills_dir().join(&name).join("SKILL.md"),
                payload: MigrationPayload::Text { content },
                label: format!("{} skill `{name}`", source.label()),
            });
        }
    }

    fn collect_memories(&self, source: MigrationSource, root: &Path, plan: &mut MigrationPlan) {
        for candidate in ["memory", "memories", "wiki"] {
            let dir = root.join(candidate);
            let Ok(entries) = std::fs::read_dir(&dir) else {
                continue;
            };
            for entry in entries.flatten() {
                let path = entry.path();
                if path.extension().and_then(|e| e.to_str()) != Some("md") {
                    continue;
                }
                let Ok(content) = std::fs::read_to_string(&path) else {
                    continue;
                };
                let name = path
                    .file_stem()
                    .unwrap_or_default()
                    .to_string_lossy()
                    .to_string();
                plan.items.push(MigrationItem {
                    kind: ItemKind::Memory,
                    source_path: path,
                    target_path: self.paths.wiki_dir().join(format!("{name}.md")),
                    payload: MigrationPayload::Text { content },
                    label: format!("{} memory `{name}`", source.label()),
                });
            }
        }
    }

    fn collect_rules(&self, source: MigrationSource, root: &Path, plan: &mut MigrationPlan) {
        let rule_files = [
            "AGENTS.md",
            "CLAUDE.md",
            "RULES.md",
            ".cursorrules",
            ".windsurfrules",
        ];
        for name in rule_files {
            let path = root.join(name);
            if !path.is_file() {
                continue;
            }
            let Ok(content) = std::fs::read_to_string(&path) else {
                continue;
            };
            plan.items.push(MigrationItem {
                kind: ItemKind::Rule,
                source_path: path,
                target_path: self.paths.memory_dir().join("rules").join(name),
                payload: MigrationPayload::Text { content },
                label: format!("{} rule `{name}`", source.label()),
            });
        }
    }

    fn collect_config(&self, source: MigrationSource, root: &Path, plan: &mut MigrationPlan) {
        let config_names = [
            "opencode.json",
            "opencode.jsonc",
            "claude_desktop_config.json",
            "openclaw.json",
            "config.json",
            ".mcp.json",
        ];
        for name in config_names {
            let path = root.join(name);
            if !path.is_file() {
                continue;
            }
            let Ok(raw) = std::fs::read_to_string(&path) else {
                continue;
            };
            let Ok(value) = serde_json::from_str::<serde_json::Value>(&raw) else {
                continue;
            };

            // MCP server definitions.
            if let Some(servers) = value.get("mcpServers").and_then(|s| s.as_object()) {
                for (server_name, server) in servers {
                    plan.items.push(MigrationItem {
                        kind: ItemKind::McpServer,
                        source_path: path.clone(),
                        target_path: self.paths.mcp_dir().join(format!("{server_name}.json")),
                        payload: MigrationPayload::Json {
                            value: serde_json::json!({ "name": server_name, "server": server }),
                        },
                        label: format!("{} MCP server `{server_name}`", source.label()),
                    });
                }
            }

            // Provider keys.
            if let Some(provider) = value.get("provider").and_then(|p| p.as_object()) {
                for (provider_name, settings) in provider {
                    let Some(env_key) = settings.get("env").and_then(|e| e.as_array()) else {
                        continue;
                    };
                    for key in env_key {
                        let Some(key) = key.as_str() else { continue };
                        plan.items.push(MigrationItem {
                            kind: ItemKind::ProviderKey,
                            source_path: path.clone(),
                            target_path: self
                                .paths
                                .config_dir()
                                .join("provider-keys")
                                .join(format!("{provider_name}.env")),
                            payload: MigrationPayload::KeyValue {
                                key: key.to_string(),
                                value: String::new(),
                            },
                            label: format!("{} provider key `{key}`", source.label()),
                        });
                    }
                }
            }
        }
    }

    /// Target directory for imported skills.
    pub fn skills_target(&self) -> PathBuf {
        self.paths.skills_dir()
    }
}
