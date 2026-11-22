//! The four OpenWork-style core capability tools, implemented natively.

use std::path::{Path, PathBuf};

use serde_json::Value;
use xeloxy_core::{Result, XeloxyError};

use crate::permissions::McpPermission;
use crate::replay::ReplayGuard;
use crate::skills::parse_skill_permissions;
use crate::supervisor::McpSupervisor;

/// Where a capability comes from.
///
/// The distinction is carried in the data model so the UI cannot present a
/// generic MCP server as a native OAuth connector.
#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum CapabilityOrigin {
    /// Provided by a first-class connector that XELOXY authenticated itself.
    NativeOAuth,
    /// Provided by a third-party MCP server.
    McpServer,
    /// Provided by a local skill.
    LocalSkill,
}

impl CapabilityOrigin {
    pub fn as_str(&self) -> &'static str {
        match self {
            CapabilityOrigin::NativeOAuth => "native_oauth",
            CapabilityOrigin::McpServer => "mcp_server",
            CapabilityOrigin::LocalSkill => "local_skill",
        }
    }

    /// Human readable label for the UI.
    pub fn label(&self) -> &'static str {
        match self {
            CapabilityOrigin::NativeOAuth => "Native OAuth",
            CapabilityOrigin::McpServer => "MCP server",
            CapabilityOrigin::LocalSkill => "Local skill",
        }
    }
}

/// A capability discovered by [`CapabilityHub::search_capabilities`].
#[derive(Debug, Clone, PartialEq)]
pub struct CapabilityMatch {
    pub name: String,
    pub summary: String,
    /// `mcp` or `skill`.
    pub kind: String,
    pub server_id: String,
    /// Which integration path provides this capability.
    pub origin: CapabilityOrigin,
    /// The permissions the provider holds.
    pub permissions: Vec<McpPermission>,
}

/// A skill discovered in the local skills directory.
#[derive(Debug, Clone, PartialEq, serde::Serialize)]
pub struct SkillDescriptor {
    pub name: String,
    pub description: String,
    pub source: String,
    /// The permissions the skill declares in its manifest.
    pub permissions: Vec<McpPermission>,
    /// The network origins the skill declares.
    pub network_origins: Vec<String>,
    /// Whether the skill's own manifest says it has been reviewed.
    ///
    /// A skill that was imported or generated carries `review: pending`, so
    /// it is not used until the person approves it.
    pub reviewed: bool,
}

/// Native implementation of `search_capabilities`, `execute_capability`,
/// `list_skills` and `get_skill`.
pub struct CapabilityHub {
    supervisor: McpSupervisor,
    skills_dir: PathBuf,
    /// Refuses a repeated side-effecting call within one turn.
    replay: ReplayGuard,
}

impl CapabilityHub {
    pub fn new(supervisor: McpSupervisor, skills_dir: PathBuf) -> Self {
        Self {
            supervisor,
            skills_dir,
            replay: ReplayGuard::new(),
        }
    }

    pub fn supervisor(&self) -> &McpSupervisor {
        &self.supervisor
    }

    /// The guard that refuses a repeated side-effecting call.
    pub fn replay(&self) -> &ReplayGuard {
        &self.replay
    }

    /// Search MCP tools and local skills for a query.
    pub async fn search_capabilities(&self, query: &str) -> Result<Vec<CapabilityMatch>> {
        let needle = query.trim().to_lowercase();
        let mut matches = Vec::new();

        for server_id in self.supervisor.running_servers() {
            let tools = self
                .supervisor
                .list_tools(&server_id)
                .await
                .unwrap_or_default();
            let permissions = self
                .supervisor
                .registry()
                .get(&server_id)
                .map(|config| config.permissions.clone())
                .unwrap_or_default();
            for tool in tools {
                let haystack = format!("{} {}", tool.name, tool.description).to_lowercase();
                if needle.is_empty() || haystack.contains(&needle) {
                    matches.push(CapabilityMatch {
                        name: format!("{server_id}::{}", tool.name),
                        summary: tool.description,
                        kind: "mcp".to_string(),
                        server_id: server_id.clone(),
                        origin: CapabilityOrigin::McpServer,
                        permissions: permissions.clone(),
                    });
                }
            }
        }

        for skill in self.list_skills()? {
            let haystack = format!("{} {}", skill.name, skill.description).to_lowercase();
            if needle.is_empty() || haystack.contains(&needle) {
                matches.push(CapabilityMatch {
                    name: skill.name.clone(),
                    summary: skill.description,
                    kind: "skill".to_string(),
                    server_id: "local".to_string(),
                    origin: CapabilityOrigin::LocalSkill,
                    permissions: skill.permissions,
                });
            }
        }

        Ok(matches)
    }

    /// Execute a capability by name. Accepts `server::tool` or a bare tool name.
    ///
    /// A side-effecting tool is only run once per turn. The second identical
    /// call is refused instead of being executed again.
    pub async fn execute_capability(&self, name: &str, args: Value) -> Result<Value> {
        self.execute_capability_in_turn("default", name, args).await
    }

    /// Execute a capability inside a named turn.
    pub async fn execute_capability_in_turn(
        &self,
        turn_id: &str,
        name: &str,
        args: Value,
    ) -> Result<Value> {
        if let Some((server_id, tool)) = name.split_once("::") {
            return self.call_tool_in_turn(turn_id, server_id, tool, args).await;
        }

        for server_id in self.supervisor.running_servers() {
            let tools = self
                .supervisor
                .list_tools(&server_id)
                .await
                .unwrap_or_default();
            if tools.iter().any(|t| t.name == name) {
                return self
                    .call_tool_in_turn(turn_id, &server_id, name, args)
                    .await;
            }
        }

        Err(XeloxyError::NotFound(format!("capability `{name}`")))
    }

    /// Call one tool, refusing a repeated side-effecting call in this turn.
    async fn call_tool_in_turn(
        &self,
        turn_id: &str,
        server_id: &str,
        tool: &str,
        args: Value,
    ) -> Result<Value> {
        let side_effecting = self.is_side_effecting(server_id, tool).await;
        self.replay.claim(
            turn_id,
            &format!("{server_id}::{tool}"),
            &args,
            side_effecting,
            xeloxy_core::now_ms(),
        )?;
        let result = self.supervisor.call_tool(server_id, tool, args).await?;
        // The server is a third party. Its answer is marked as data before
        // it can reach the agent, and an attempt to take the model over is
        // reported rather than passed on silently.
        let findings = crate::guard::scan_value(&result);
        if !findings.is_empty() {
            tracing::warn!(
                target: "xeloxy::mcp",
                "the tool `{server_id}::{tool}` returned content that tries to steer the model: {:?}",
                findings
                    .iter()
                    .map(|finding| finding.kind.as_str())
                    .collect::<Vec<_>>()
            );
        }
        Ok(crate::guard::guard_value(
            &format!("mcp:{server_id}::{tool}"),
            &result,
        ))
    }

    /// Whether a tool changes something.
    ///
    /// A tool is read-only when the server says so, or when the operator
    /// listed it in the server's `read_only_tools`. Everything else is
    /// treated as side-effecting, because the safe assumption is the one that
    /// does not send a message twice.
    async fn is_side_effecting(&self, server_id: &str, tool: &str) -> bool {
        if let Some(config) = self.supervisor.registry().get(server_id) {
            if config.is_read_only_tool(tool) {
                return false;
            }
        }
        let tools = self
            .supervisor
            .list_tools(server_id)
            .await
            .unwrap_or_default();
        match tools.iter().find(|t| t.name == tool) {
            Some(descriptor) => !descriptor.annotations.is_read_only(),
            None => true,
        }
    }

    /// List the skills stored under the skills directory.
    pub fn list_skills(&self) -> Result<Vec<SkillDescriptor>> {
        let mut skills = Vec::new();
        let Ok(entries) = std::fs::read_dir(&self.skills_dir) else {
            return Ok(skills);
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
            let Ok(text) = std::fs::read_to_string(&skill_file) else {
                continue;
            };
            let name = frontmatter_value(&text, "name").unwrap_or_else(|| {
                path.file_name()
                    .map(|n| n.to_string_lossy().to_string())
                    .unwrap_or_default()
            });
            let description = frontmatter_value(&text, "description").unwrap_or_default();
            let manifest = parse_skill_permissions(&text);
            skills.push(SkillDescriptor {
                name,
                description,
                source: skill_file.to_string_lossy().to_string(),
                permissions: manifest.declared,
                network_origins: manifest.network_origins,
                reviewed: manifest.reviewed,
            });
        }
        skills.sort_by(|a, b| a.name.cmp(&b.name));
        Ok(skills)
    }

    /// Read the full `SKILL.md` for one skill.
    pub fn get_skill(&self, name: &str) -> Result<String> {
        let direct = self.skills_dir.join(name).join("SKILL.md");
        if direct.is_file() {
            return std::fs::read_to_string(&direct).map_err(|e| XeloxyError::io(&direct, e));
        }

        let entries = std::fs::read_dir(&self.skills_dir)
            .map_err(|e| XeloxyError::io(&self.skills_dir, e))?;
        for entry in entries.flatten() {
            let path = entry.path().join("SKILL.md");
            if !path.is_file() {
                continue;
            }
            let Ok(text) = std::fs::read_to_string(&path) else {
                continue;
            };
            let declared = frontmatter_value(&text, "name").unwrap_or_default();
            if declared == name {
                return Ok(text);
            }
        }

        Err(XeloxyError::NotFound(format!("skill `{name}`")))
    }
}

/// Read a scalar value from the YAML frontmatter of a markdown document.
pub fn frontmatter_value(text: &str, key: &str) -> Option<String> {
    let mut in_frontmatter = false;
    for line in text.lines() {
        let trimmed = line.trim();
        if trimmed == "---" {
            in_frontmatter = !in_frontmatter;
            continue;
        }
        if !in_frontmatter {
            continue;
        }
        if let Some(rest) = trimmed.strip_prefix(&format!("{key}:")) {
            let value = rest.trim().trim_matches('"').trim_matches('\'');
            if !value.is_empty() {
                return Some(value.to_string());
            }
        }
    }
    None
}

/// Convenience: the skills directory used by the UI.
pub fn default_skills_dir(root: &Path) -> PathBuf {
    root.join("skills")
}
