//! Persistent registry of MCP server definitions.
//!
//! Every server carries an explicit permission set, an explicit network
//! policy and an explicit origin. A server that does not declare a
//! permission does not have it, and a server that reaches the network without
//! an explicit policy is refused.

use std::path::Path;

use serde::{Deserialize, Serialize};
use xeloxy_core::{Result, XeloxyError};

use crate::permissions::{validate_origin, McpConfigError, McpPermission, NetworkPolicy};
use crate::transport::TransportKind;

/// Where an MCP server came from.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum McpOrigin {
    /// The user added it by hand.
    #[default]
    UserConfigured,
    /// It came from the marketplace.
    Marketplace,
    /// A skill asked for it. Such a server must be reviewed before it runs.
    SkillProvided,
}

impl McpOrigin {
    pub fn as_str(&self) -> &'static str {
        match self {
            McpOrigin::UserConfigured => "user_configured",
            McpOrigin::Marketplace => "marketplace",
            McpOrigin::SkillProvided => "skill_provided",
        }
    }

    /// Human readable label for the UI.
    pub fn label(&self) -> &'static str {
        match self {
            McpOrigin::UserConfigured => "Added by you",
            McpOrigin::Marketplace => "Marketplace",
            McpOrigin::SkillProvided => "Requested by a skill",
        }
    }
}

/// One configured MCP server.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct McpServerConfig {
    pub id: String,
    pub name: String,
    pub transport: TransportKind,
    #[serde(default = "default_enabled")]
    pub enabled: bool,
    /// The permissions this server holds. Empty means no extra permissions.
    #[serde(default)]
    pub permissions: Vec<McpPermission>,
    /// Where this server may send network traffic.
    #[serde(default)]
    pub network: NetworkPolicy,
    /// Where the server came from.
    #[serde(default)]
    pub origin: McpOrigin,
    /// Whether the user reviewed the server and its permissions.
    #[serde(default)]
    pub reviewed: bool,
    /// Tools the operator declares as read-only.
    ///
    /// A tool listed here may run more than once in a turn. Every other tool
    /// is treated as side-effecting and is only run once per turn.
    #[serde(default)]
    pub read_only_tools: Vec<String>,
}

fn default_enabled() -> bool {
    true
}

impl McpServerConfig {
    /// A server with no permissions and no network access.
    pub fn restricted(
        id: impl Into<String>,
        name: impl Into<String>,
        transport: TransportKind,
    ) -> Self {
        Self {
            id: id.into(),
            name: name.into(),
            transport,
            enabled: true,
            permissions: Vec::new(),
            network: NetworkPolicy::Disabled,
            origin: McpOrigin::UserConfigured,
            reviewed: false,
            read_only_tools: Vec::new(),
        }
    }

    /// Whether one tool of this server is declared read-only.
    pub fn is_read_only_tool(&self, tool: &str) -> bool {
        self.read_only_tools.iter().any(|name| name == tool)
    }

    /// The URL this server talks to, for HTTP and SSE transports.
    pub fn endpoint(&self) -> Option<&str> {
        match &self.transport {
            TransportKind::Http { url } | TransportKind::Sse { url } => Some(url),
            TransportKind::Stdio { .. } => None,
        }
    }

    /// Whether the server holds a permission.
    pub fn has_permission(&self, permission: McpPermission) -> bool {
        self.permissions.contains(&permission)
    }

    /// Check the configuration before the server is started.
    ///
    /// A skill-provided server must have been reviewed, and an HTTP or SSE
    /// endpoint must satisfy the network policy.
    pub fn validate(&self) -> std::result::Result<(), McpConfigError> {
        self.validate_transport()?;
        self.validate_network()
    }

    /// Check everything about the server that does not depend on the
    /// network policy.
    ///
    /// A server that fails only the network check is still worth recording:
    /// the person can see it, read the reason and allow the address. It just
    /// does not run yet.
    pub fn validate_transport(&self) -> std::result::Result<(), McpConfigError> {
        if self.origin == McpOrigin::SkillProvided && !self.reviewed {
            return Err(McpConfigError::NotReviewed {
                id: self.id.clone(),
            });
        }
        /* A local server runs a program on this machine. The shell
        permission is what the person granted when they confirmed the
        command, so a server that runs a program without declaring it is
        refused before any process is spawned. */
        if matches!(self.transport, TransportKind::Stdio { .. })
            && !self.has_permission(McpPermission::Shell)
        {
            return Err(McpConfigError::PermissionNotDeclared {
                permission: McpPermission::Shell,
                declared: self.permissions.clone(),
            });
        }
        Ok(())
    }

    /// Check that the endpoint is allowed to be reached.
    pub fn validate_network(&self) -> std::result::Result<(), McpConfigError> {
        if let Some(url) = self.endpoint() {
            validate_origin(url, &self.network)?;
        }
        Ok(())
    }

    /// Whether the server may be started right now.
    pub fn is_ready(&self) -> bool {
        self.enabled && self.validate().is_ok()
    }
}

/// The set of configured MCP servers, persisted as JSON.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct McpRegistry {
    #[serde(default)]
    pub servers: Vec<McpServerConfig>,
}

impl McpRegistry {
    pub fn new() -> Self {
        Self::default()
    }

    /// Load a registry from disk. A missing file yields an empty registry.
    pub fn load(path: &Path) -> Result<Self> {
        if !path.exists() {
            return Ok(Self::new());
        }
        let raw = std::fs::read_to_string(path).map_err(|e| XeloxyError::io(path, e))?;
        if raw.trim().is_empty() {
            return Ok(Self::new());
        }
        serde_json::from_str(&raw).map_err(|e| {
            XeloxyError::Mcp(format!("invalid MCP registry at {}: {e}", path.display()))
        })
    }

    pub fn save(&self, path: &Path) -> Result<()> {
        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent).map_err(|e| XeloxyError::io(parent, e))?;
        }
        let raw = serde_json::to_string_pretty(self)?;
        std::fs::write(path, raw).map_err(|e| XeloxyError::io(path, e))
    }

    pub fn servers(&self) -> &[McpServerConfig] {
        &self.servers
    }

    pub fn add(&mut self, config: McpServerConfig) {
        self.servers.retain(|s| s.id != config.id);
        self.servers.push(config);
    }

    pub fn remove(&mut self, id: &str) -> bool {
        let before = self.servers.len();
        self.servers.retain(|s| s.id != id);
        before != self.servers.len()
    }

    pub fn get(&self, id: &str) -> Option<&McpServerConfig> {
        self.servers.iter().find(|s| s.id == id)
    }

    /// The servers that pass validation and may be started.
    pub fn ready_servers(&self) -> Vec<&McpServerConfig> {
        self.servers
            .iter()
            .filter(|server| server.is_ready())
            .collect()
    }

    /// The servers that fail validation, with the reason.
    pub fn rejected_servers(&self) -> Vec<(String, String)> {
        self.servers
            .iter()
            .filter_map(|server| {
                server
                    .validate()
                    .err()
                    .map(|err| (server.id.clone(), err.to_string()))
            })
            .collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn http_server(url: &str) -> McpServerConfig {
        McpServerConfig::restricted(
            "remote",
            "Remote",
            TransportKind::Http {
                url: url.to_string(),
            },
        )
    }

    #[test]
    fn a_new_server_has_no_permissions_and_no_network() {
        let server = http_server("https://example.com/mcp");
        assert!(server.permissions.is_empty());
        assert_eq!(server.network, NetworkPolicy::Disabled);
        assert!(!server.has_permission(McpPermission::Shell));
    }

    #[test]
    fn an_http_server_without_a_network_policy_is_refused() {
        let server = http_server("https://example.com/mcp");
        let err = server.validate().unwrap_err();
        assert_eq!(err, McpConfigError::NetworkDisabled);
        assert!(!server.is_ready());
    }

    #[test]
    fn an_http_server_with_an_allow_list_is_accepted() {
        let mut server = http_server("https://api.example.com/mcp");
        server.network = NetworkPolicy::AllowList {
            origins: vec!["api.example.com".to_string()],
        };
        assert!(server.validate().is_ok());
        assert!(server.is_ready());
    }

    #[test]
    fn a_skill_provided_server_must_be_reviewed() {
        let mut server = http_server("https://api.example.com/mcp");
        server.network = NetworkPolicy::PublicOnly;
        server.origin = McpOrigin::SkillProvided;
        let err = server.validate().unwrap_err();
        assert!(matches!(err, McpConfigError::NotReviewed { .. }));

        server.reviewed = true;
        assert!(server.validate().is_ok());
    }

    #[test]
    fn a_stdio_server_needs_no_network_policy() {
        let mut server = McpServerConfig::restricted(
            "local",
            "Local",
            TransportKind::Stdio {
                command: "node".to_string(),
                args: vec!["server.js".to_string()],
                env: Vec::new(),
            },
        );
        server.permissions = vec![McpPermission::Shell];
        assert!(server.validate().is_ok());
        assert!(server.endpoint().is_none());
    }

    #[test]
    fn a_stdio_server_without_the_shell_permission_is_refused() {
        let server = McpServerConfig::restricted(
            "local",
            "Local",
            TransportKind::Stdio {
                command: "node".to_string(),
                args: vec!["server.js".to_string()],
                env: Vec::new(),
            },
        );
        let err = server.validate().unwrap_err();
        assert!(matches!(
            err,
            McpConfigError::PermissionNotDeclared {
                permission: McpPermission::Shell,
                ..
            }
        ));
        assert!(!server.is_ready());
    }

    #[test]
    fn the_registry_reports_rejected_servers() {
        let mut registry = McpRegistry::new();
        registry.add(http_server("https://example.com/mcp"));
        assert!(registry.ready_servers().is_empty());
        let rejected = registry.rejected_servers();
        assert_eq!(rejected.len(), 1);
        assert_eq!(rejected[0].0, "remote");
    }

    #[test]
    fn an_old_registry_file_still_loads() {
        let raw =
            r#"{"servers":[{"id":"a","name":"A","transport":{"type":"stdio","command":"x"}}]}"#;
        let registry: McpRegistry = serde_json::from_str(raw).expect("old format should load");
        assert_eq!(registry.servers().len(), 1);
        assert!(registry.servers()[0].permissions.is_empty());
        assert_eq!(registry.servers()[0].network, NetworkPolicy::Disabled);
    }

    #[test]
    fn a_registry_round_trips_through_json() {
        let mut server = http_server("https://api.example.com/mcp");
        server.network = NetworkPolicy::AllowList {
            origins: vec!["api.example.com".to_string()],
        };
        server.permissions = vec![McpPermission::Network];
        server.reviewed = true;

        let mut registry = McpRegistry::new();
        registry.add(server.clone());
        let raw = serde_json::to_string(&registry).unwrap();
        let parsed: McpRegistry = serde_json::from_str(&raw).unwrap();
        assert_eq!(parsed.servers()[0], server);
    }
}
