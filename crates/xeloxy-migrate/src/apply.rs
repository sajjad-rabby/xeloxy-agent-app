//! Building and applying migration plans.
//!
//! An import has to land somewhere the runtime actually reads. Skills go to
//! the skills directory, memories and rules become wiki pages that the search
//! index picks up, MCP servers are merged into the registry the supervisor
//! loads, and provider keys are recorded in a manifest while their values go
//! to the OS credential vault. Nothing is written to a place the application
//! ignores.

use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};
use xeloxy_core::{Result, XeloxyError, XeloxyPaths};
use xeloxy_memory::MemoryStore;
use xeloxy_security::{CredentialKind, CredentialVault};

use crate::jsonc::strip_jsonc;
use crate::plan::{ItemKind, MigrationItem, MigrationPayload, MigrationPlan, ProviderKeyImport};
use crate::profiles::{expand_rule_pattern, profile, ConfigFormat};
use crate::sources::{MigrationSource, SourceDetector};

/// The outcome of applying a plan.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct MigrationReport {
    pub source: MigrationSource,
    pub imported: usize,
    pub skipped: usize,
    pub written: Vec<String>,
    pub warnings: Vec<String>,
    /// Provider keys whose value was stored in the OS credential vault.
    pub keys_imported: usize,
    /// Whether the memory index was rebuilt after the import.
    pub reindexed: bool,
}

impl MigrationReport {
    fn new(source: MigrationSource, warnings: Vec<String>) -> Self {
        Self {
            source,
            imported: 0,
            skipped: 0,
            written: Vec::new(),
            warnings,
            keys_imported: 0,
            reindexed: false,
        }
    }
}

/// Files written during an apply, so a failure can undo them.
#[derive(Debug, Default)]
struct Rollback {
    /// Files that did not exist before and can simply be removed.
    created: Vec<PathBuf>,
    /// Files that existed before, with the content they held.
    replaced: Vec<(PathBuf, Option<Vec<u8>>)>,
}

impl Rollback {
    /// Remember a file before it is written.
    fn record(&mut self, path: &Path) {
        if path.exists() {
            let previous = std::fs::read(path).ok();
            self.replaced.push((path.to_path_buf(), previous));
        } else {
            self.created.push(path.to_path_buf());
        }
    }

    /// Undo every write.
    fn undo(self) {
        for path in self.created {
            let _ = std::fs::remove_file(&path);
        }
        for (path, previous) in self.replaced {
            match previous {
                Some(bytes) => {
                    let _ = std::fs::write(&path, bytes);
                }
                None => {
                    let _ = std::fs::remove_file(&path);
                }
            }
        }
    }
}

/// Rewrite an imported skill so it cannot grant permissions on arrival.
///
/// The permission declarations are preserved, but under a key the runtime
/// does not read, and the skill is marked `review: pending`. A human has to
/// approve the manifest before the skill can hold any access, so importing a
/// skill from another platform never silently widens what XELOXY can reach.
///
/// Returns the rewritten document and the permissions it asked for.
fn rewrite_imported_skill(content: &str) -> (String, Vec<String>) {
    let all: Vec<&str> = content.lines().collect();
    let (frontmatter, body): (Vec<String>, Vec<&str>) = if all
        .first()
        .map(|line| line.trim() == "---")
        .unwrap_or(false)
    {
        let mut frontmatter: Vec<String> = Vec::new();
        let mut index = 1usize;
        while index < all.len() {
            if all[index].trim() == "---" {
                index += 1;
                break;
            }
            frontmatter.push(all[index].to_string());
            index += 1;
        }
        (frontmatter, all[index..].to_vec())
    } else {
        (Vec::new(), all.clone())
    };

    let mut requested: Vec<String> = Vec::new();
    let mut out_frontmatter: Vec<String> = Vec::new();
    let mut has_version = false;
    let mut has_review = false;

    let mut cursor = 0usize;
    while cursor < frontmatter.len() {
        let line = frontmatter[cursor].clone();
        let trimmed = line.trim();

        let renamed = if trimmed.starts_with("permissions:") {
            Some("permissions")
        } else if trimmed.starts_with("network_origins:") {
            Some("network_origins")
        } else {
            None
        };

        if let Some(key) = renamed {
            let rest = trimmed
                .split_once(':')
                .map(|(_, value)| value.trim())
                .unwrap_or("");
            let new_key = format!("requested_{key}");

            if rest.starts_with('[') && rest.ends_with(']') {
                for item in rest.trim_matches(['[', ']']).split(',') {
                    let item = item.trim().trim_matches(['"', '\'']).to_string();
                    if !item.is_empty() {
                        requested.push(item);
                    }
                }
                out_frontmatter.push(format!("{new_key}: {rest}"));
            } else if !rest.is_empty() {
                requested.push(rest.trim_matches(['"', '\'']).to_string());
                out_frontmatter.push(format!("{new_key}: {rest}"));
            } else {
                // Block list: collect the indented entries that follow.
                let mut items: Vec<String> = Vec::new();
                let mut next = cursor + 1;
                while next < frontmatter.len() {
                    let candidate = &frontmatter[next];
                    let candidate_trimmed = candidate.trim();
                    if candidate_trimmed.is_empty() {
                        next += 1;
                        continue;
                    }
                    if !candidate.starts_with(' ') && !candidate.starts_with('\t') {
                        break;
                    }
                    let Some(item) = candidate_trimmed.strip_prefix("- ") else {
                        break;
                    };
                    items.push(item.trim().trim_matches(['"', '\'']).to_string());
                    next += 1;
                }
                requested.extend(items.iter().cloned());
                out_frontmatter.push(format!("{new_key}:"));
                for item in items {
                    out_frontmatter.push(format!("  - {item}"));
                }
                cursor = next - 1;
            }
        } else if trimmed.starts_with("version:") {
            has_version = true;
            out_frontmatter.push(line);
        } else if trimmed.starts_with("review:") || trimmed.starts_with("reviewed:") {
            has_review = true;
            out_frontmatter.push("review: pending".to_string());
        } else {
            out_frontmatter.push(line);
        }
        cursor += 1;
    }

    if !has_version {
        out_frontmatter.push("version: 1".to_string());
    }
    if !has_review {
        out_frontmatter.push("review: pending".to_string());
    }

    let mut out = String::new();
    out.push_str("---\n");
    for line in out_frontmatter {
        out.push_str(&line);
        out.push('\n');
    }
    out.push_str("---\n\n");
    for line in body {
        out.push_str(line);
        out.push('\n');
    }
    (out, requested)
}

/// Wrap imported text as a wiki page so it is searchable and attributed.
fn as_wiki_page(title: &str, body: &str, source: MigrationSource, kind: &str) -> String {
    let now = xeloxy_core::now_ms();
    let mut out = String::new();
    out.push_str("---\n");
    out.push_str(&format!("title: {title}\n"));
    out.push_str("confidence: 0.700\n");
    out.push_str(&format!("created_at_ms: {now}\n"));
    out.push_str(&format!("updated_at_ms: {now}\n"));
    out.push_str(&format!("source: migration:{}\n", source.as_str()));
    out.push_str("workspace_id: default\n");
    out.push_str("schema_version: 1\n");
    out.push_str(&format!("tags: migration, {kind}\n"));
    out.push_str("---\n\n");
    out.push_str(body.trim());
    out.push('\n');
    out
}

/// A slug that is safe to use as a file name.
fn slugify(value: &str) -> String {
    let mut slug = String::new();
    let mut last_dash = true;
    for ch in value.chars() {
        if ch.is_ascii_alphanumeric() {
            slug.push(ch.to_ascii_lowercase());
            last_dash = false;
        } else if !last_dash {
            slug.push('-');
            last_dash = true;
        }
    }
    let slug = slug.trim_matches('-').to_string();
    if slug.is_empty() {
        "imported".to_string()
    } else {
        slug
    }
}

/// Load an existing JSON document that a merge will add entries to.
///
/// A missing or empty file starts from `{ "<field>": [] }`. Anything else
/// must be a JSON object whose `field`, when present, is an array: merging
/// into an array, a string, or an object-valued field would either panic
/// on indexing or silently discard what is already there, so it is a clean
/// error and the file is left unchanged. Returns the document and the
/// entries already in `field`.
fn load_merge_target(
    path: &Path,
    field: &str,
    description: &str,
) -> Result<(serde_json::Value, Vec<serde_json::Value>)> {
    let document: serde_json::Value = if path.exists() {
        let raw = std::fs::read_to_string(path).map_err(|e| XeloxyError::io(path, e))?;
        if raw.trim().is_empty() {
            serde_json::json!({ field: [] })
        } else {
            serde_json::from_str(&raw).map_err(|e| {
                XeloxyError::Migration(format!(
                    "existing {description} at {} is not valid JSON: {e}",
                    path.display()
                ))
            })?
        }
    } else {
        serde_json::json!({ field: [] })
    };

    let Some(object) = document.as_object() else {
        return Err(XeloxyError::Migration(format!(
            "existing {description} at {} is not a JSON object; it was left unchanged",
            path.display()
        )));
    };
    let existing = match object.get(field) {
        None => Vec::new(),
        Some(serde_json::Value::Array(entries)) => entries.clone(),
        Some(_) => {
            return Err(XeloxyError::Migration(format!(
                "existing {description} at {} has a `{field}` field that is not an array; it was left unchanged",
                path.display()
            )));
        }
    };
    Ok((document, existing))
}

/// Store the merged entries back into a document validated by
/// [`load_merge_target`].
fn set_merge_field(document: &mut serde_json::Value, field: &str, entries: Vec<serde_json::Value>) {
    if let Some(object) = document.as_object_mut() {
        object.insert(field.to_string(), serde_json::Value::Array(entries));
    }
}

/// Builds and applies migration plans.
pub struct MigrationEngine {
    paths: XeloxyPaths,
    detector: SourceDetector,
    /// Vault used for imported provider keys.
    ///
    /// `None` means the real profile vault. Tests inject an isolated vault
    /// so an import never writes into the user's profile.
    vault: Option<CredentialVault>,
}

impl MigrationEngine {
    pub fn new(paths: XeloxyPaths, detector: SourceDetector) -> Self {
        Self {
            paths,
            detector,
            vault: None,
        }
    }

    /// Engine rooted at the current user's home and working directory.
    pub fn discover(paths: XeloxyPaths) -> Self {
        Self::new(paths, SourceDetector::discover())
    }

    /// Use a specific vault for imported provider keys.
    ///
    /// The vault decides where the name-only index is written, so an
    /// isolated vault keeps an import out of the real profile.
    pub fn with_vault(mut self, vault: CredentialVault) -> Self {
        self.vault = Some(vault);
        self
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
    ///
    /// A failure part way through undoes the writes this run made, so the
    /// workspace is never left with half an import.
    pub fn apply(&self, plan: &MigrationPlan, dry_run: bool) -> Result<MigrationReport> {
        let mut report = MigrationReport::new(plan.source, plan.warnings.clone());
        let mut rollback = Rollback::default();

        for item in &plan.items {
            if !item.merges() && item.target_path.exists() {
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
            match self.write_item(item, &mut rollback, &mut report) {
                Ok(()) => {
                    report.imported += 1;
                    report
                        .written
                        .push(item.target_path.to_string_lossy().to_string());
                }
                Err(err) => {
                    rollback.undo();
                    return Err(XeloxyError::Migration(format!(
                        "import failed at {}: {err}; every file this run wrote was removed",
                        item.label
                    )));
                }
            }
        }

        if !dry_run {
            // Imported pages only become searchable once the index is rebuilt.
            let store = MemoryStore::new(&self.paths);
            match store.reindex() {
                Ok(_) => report.reindexed = true,
                Err(err) => report
                    .warnings
                    .push(format!("memory index was not rebuilt: {err}")),
            }
        }

        Ok(report)
    }

    fn write_item(
        &self,
        item: &MigrationItem,
        rollback: &mut Rollback,
        report: &mut MigrationReport,
    ) -> Result<()> {
        match &item.payload {
            MigrationPayload::McpServers { servers } => {
                self.merge_mcp_servers(item, servers, rollback)
            }
            MigrationPayload::ProviderKeys { keys } => {
                self.merge_provider_keys(item, keys, rollback, report)
            }
            _ => {
                if let Some(parent) = item.target_path.parent() {
                    std::fs::create_dir_all(parent).map_err(|e| XeloxyError::io(parent, e))?;
                }
                let content = match &item.payload {
                    MigrationPayload::Text { content } => content.clone(),
                    MigrationPayload::Json { value } => {
                        serde_json::to_string_pretty(value).unwrap_or_else(|_| "{}".to_string())
                    }
                    MigrationPayload::KeyValue { key, value } => format!("{key}={value}\n"),
                    MigrationPayload::McpServers { .. } | MigrationPayload::ProviderKeys { .. } => {
                        unreachable!("handled above")
                    }
                };
                rollback.record(&item.target_path);
                std::fs::write(&item.target_path, content)
                    .map_err(|e| XeloxyError::io(&item.target_path, e))
            }
        }
    }

    /// Merge imported MCP servers into the registry the supervisor loads.
    fn merge_mcp_servers(
        &self,
        item: &MigrationItem,
        servers: &[serde_json::Value],
        rollback: &mut Rollback,
    ) -> Result<()> {
        let path = &item.target_path;
        let (mut registry, mut existing) = load_merge_target(path, "servers", "MCP registry")?;

        for server in servers {
            let id = server
                .get("id")
                .and_then(|id| id.as_str())
                .unwrap_or_default()
                .to_string();
            if id.is_empty() {
                continue;
            }
            if existing
                .iter()
                .any(|entry| entry.get("id").and_then(|id| id.as_str()) == Some(id.as_str()))
            {
                continue;
            }
            existing.push(server.clone());
        }

        set_merge_field(&mut registry, "servers", existing);
        let content = serde_json::to_string_pretty(&registry)
            .map_err(|e| XeloxyError::Migration(format!("could not encode MCP registry: {e}")))?;

        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent).map_err(|e| XeloxyError::io(parent, e))?;
        }
        rollback.record(path);
        std::fs::write(path, content).map_err(|e| XeloxyError::io(path, e))
    }

    /// Record imported provider keys and store their values in the vault.
    fn merge_provider_keys(
        &self,
        item: &MigrationItem,
        keys: &[ProviderKeyImport],
        rollback: &mut Rollback,
        report: &mut MigrationReport,
    ) -> Result<()> {
        let path = &item.target_path;
        // Validate before any key reaches the vault, so a malformed
        // manifest cannot leave half-imported credentials behind.
        let (mut manifest, mut existing) =
            load_merge_target(path, "providers", "provider key manifest")?;

        let vault = self.vault.clone().unwrap_or_default();
        for key in keys {
            let already = existing.iter().any(|entry| {
                entry.get("env_key").and_then(|value| value.as_str()) == Some(key.env_key.as_str())
            });
            if already {
                continue;
            }

            let mut value_imported = false;
            if let Some(value) = key.value.as_deref() {
                if !value.trim().is_empty() {
                    let vault_name = format!("provider/{}", key.env_key);
                    match vault.store(&vault_name, value, CredentialKind::ProviderApiKey) {
                        Ok(_) => {
                            vault.remember_name(&vault_name);
                            value_imported = true;
                            report.keys_imported += 1;
                        }
                        Err(err) => report.warnings.push(format!(
                            "provider key `{}` was found but could not be stored in the OS vault: {err}",
                            key.env_key
                        )),
                    }
                }
            }

            existing.push(serde_json::json!({
                "provider": key.provider,
                "env_key": key.env_key,
                "value_imported": value_imported,
                "vault_name": format!("provider/{}", key.env_key),
            }));
        }

        set_merge_field(&mut manifest, "providers", existing);
        let content = serde_json::to_string_pretty(&manifest)
            .map_err(|e| XeloxyError::Migration(format!("could not encode key manifest: {e}")))?;

        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent).map_err(|e| XeloxyError::io(parent, e))?;
        }
        rollback.record(path);
        std::fs::write(path, content).map_err(|e| XeloxyError::io(path, e))
    }

    fn collect_skills(&self, source: MigrationSource, root: &Path, plan: &mut MigrationPlan) {
        let profile = profile(source);
        for relative in profile.skill_dirs {
            let skills_dir = root.join(relative);
            let Ok(entries) = std::fs::read_dir(&skills_dir) else {
                continue;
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
                let (content, requested) = rewrite_imported_skill(&content);
                if !requested.is_empty() {
                    plan.warnings.push(format!(
                        "skill `{name}` requests permissions ({}) and needs review before it can use them",
                        requested.join(", ")
                    ));
                }
                plan.items.push(MigrationItem {
                    kind: ItemKind::Skill,
                    source_path: skill_file,
                    target_path: self.paths.skills_dir().join(&name).join("SKILL.md"),
                    payload: MigrationPayload::Text { content },
                    label: format!("{} skill `{name}`", source.label()),
                });
            }
        }
    }

    fn collect_memories(&self, source: MigrationSource, root: &Path, plan: &mut MigrationPlan) {
        let profile = profile(source);
        for relative in profile.memory_dirs {
            let dir = root.join(relative);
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
                let title = name.replace(['-', '_'], " ");
                let page = as_wiki_page(&title, &content, source, "memory");
                plan.items.push(MigrationItem {
                    kind: ItemKind::Memory,
                    source_path: path,
                    target_path: self.paths.wiki_dir().join(format!(
                        "{}-{}.md",
                        source.as_str(),
                        slugify(&name)
                    )),
                    payload: MigrationPayload::Text { content: page },
                    label: format!("{} memory `{name}`", source.label()),
                });
            }
        }
    }

    fn collect_rules(&self, source: MigrationSource, root: &Path, plan: &mut MigrationPlan) {
        let profile = profile(source);
        for pattern in profile.rule_files {
            for path in expand_rule_pattern(root, pattern) {
                let Ok(content) = std::fs::read_to_string(&path) else {
                    continue;
                };
                let name = path
                    .file_name()
                    .unwrap_or_default()
                    .to_string_lossy()
                    .to_string();
                let title = format!("{} rule {name}", source.label());
                let page = as_wiki_page(&title, &content, source, "rule");
                plan.items.push(MigrationItem {
                    kind: ItemKind::Rule,
                    source_path: path,
                    target_path: self.paths.wiki_dir().join(format!(
                        "{}-rule-{}.md",
                        source.as_str(),
                        slugify(&name)
                    )),
                    payload: MigrationPayload::Text { content: page },
                    label: format!("{} rule `{name}`", source.label()),
                });
            }
        }
    }

    fn collect_config(&self, source: MigrationSource, root: &Path, plan: &mut MigrationPlan) {
        let profile = profile(source);
        let mut servers: Vec<serde_json::Value> = Vec::new();
        let mut keys: Vec<ProviderKeyImport> = Vec::new();
        let mut server_sources: Vec<PathBuf> = Vec::new();

        for spec in profile.config_files {
            let path = root.join(spec.name);
            if !path.is_file() {
                continue;
            }
            let Ok(raw) = std::fs::read_to_string(&path) else {
                continue;
            };
            let value = match spec.format {
                ConfigFormat::Json => match serde_json::from_str::<serde_json::Value>(&raw) {
                    Ok(value) => value,
                    Err(err) => {
                        plan.warnings.push(format!(
                            "{} config `{}` is not valid JSON and was skipped: {err}",
                            source.label(),
                            spec.name
                        ));
                        continue;
                    }
                },
                ConfigFormat::Jsonc => {
                    match serde_json::from_str::<serde_json::Value>(&strip_jsonc(&raw)) {
                        Ok(value) => value,
                        Err(err) => {
                            plan.warnings.push(format!(
                                "{} config `{}` is not valid JSONC and was skipped: {err}",
                                source.label(),
                                spec.name
                            ));
                            continue;
                        }
                    }
                }
            };

            if let Some(map) = value.get("mcpServers").and_then(|s| s.as_object()) {
                for (server_name, server) in map {
                    servers.push(mcp_server_entry(server_name, server));
                }
                server_sources.push(path.clone());
            }

            collect_provider_keys(&value, &mut keys);
        }

        if !servers.is_empty() {
            plan.items.push(MigrationItem {
                kind: ItemKind::McpServer,
                source_path: server_sources
                    .first()
                    .cloned()
                    .unwrap_or_else(|| root.to_path_buf()),
                target_path: self.paths.mcp_servers_file(),
                payload: MigrationPayload::McpServers { servers },
                label: format!("{} MCP servers", source.label()),
            });
        }

        if !keys.is_empty() {
            plan.items.push(MigrationItem {
                kind: ItemKind::ProviderKey,
                source_path: root.to_path_buf(),
                target_path: self.paths.config_dir().join("provider-keys.json"),
                payload: MigrationPayload::ProviderKeys { keys },
                label: format!("{} provider keys", source.label()),
            });
        }
    }

    /// Target directory for imported skills.
    pub fn skills_target(&self) -> PathBuf {
        self.paths.skills_dir()
    }
}

/// Build an MCP registry entry from a source definition.
///
/// The entry is marked as unreviewed and without permissions, so an imported
/// server cannot reach the network or the filesystem until a human approves
/// it.
fn mcp_server_entry(name: &str, server: &serde_json::Value) -> serde_json::Value {
    let transport = if let Some(url) = server.get("url").and_then(|u| u.as_str()) {
        if url.contains("/sse") {
            serde_json::json!({ "type": "sse", "url": url })
        } else {
            serde_json::json!({ "type": "http", "url": url })
        }
    } else {
        let command = server
            .get("command")
            .and_then(|c| c.as_str())
            .unwrap_or_default()
            .to_string();
        let args: Vec<String> = server
            .get("args")
            .and_then(|a| a.as_array())
            .map(|items| {
                items
                    .iter()
                    .filter_map(|item| item.as_str().map(str::to_string))
                    .collect()
            })
            .unwrap_or_default();
        let env: Vec<(String, String)> = server
            .get("env")
            .and_then(|e| e.as_object())
            .map(|map| {
                map.iter()
                    .filter_map(|(key, value)| {
                        value.as_str().map(|value| (key.clone(), value.to_string()))
                    })
                    .collect()
            })
            .unwrap_or_default();
        serde_json::json!({ "type": "stdio", "command": command, "args": args, "env": env })
    };

    serde_json::json!({
        "id": name,
        "name": name,
        "transport": transport,
        "enabled": true,
        "permissions": [],
        "network": { "type": "disabled" },
        "origin": "user_configured",
        "reviewed": false,
    })
}

/// Read provider keys out of a source config.
///
/// Both the OpenCode shape (`provider.<name>.env` listing variable names)
/// and configs that carry the value inline are understood.
fn collect_provider_keys(value: &serde_json::Value, keys: &mut Vec<ProviderKeyImport>) {
    let Some(provider) = value.get("provider").and_then(|p| p.as_object()) else {
        return;
    };
    for (provider_name, settings) in provider {
        let Some(settings) = settings.as_object() else {
            continue;
        };
        let env_names: Vec<String> = settings
            .get("env")
            .and_then(|e| e.as_array())
            .map(|items| {
                items
                    .iter()
                    .filter_map(|item| item.as_str().map(str::to_string))
                    .collect()
            })
            .unwrap_or_default();

        for env_name in env_names {
            let inline = settings
                .get("apiKey")
                .or_else(|| settings.get("api_key"))
                .or_else(|| settings.get("key"))
                .and_then(|value| value.as_str())
                .map(str::to_string);
            keys.push(ProviderKeyImport {
                provider: provider_name.clone(),
                env_key: env_name,
                value: inline,
            });
        }
    }
}
