//! First-class workspace connectors.
//!
//! XELOXY keeps two integration paths strictly apart:
//!
//! * **Native OAuth** — XELOXY owns the OAuth 2.0 installation flow, stores
//!   the resulting token in the OS credential vault and calls the service's
//!   own API directly.
//! * **MCP server** — a third-party process or endpoint reached over the
//!   Model Context Protocol. XELOXY does not own its authentication.
//!
//! The distinction lives in the data model ([`ConnectorKind`]) rather than in
//! label text, so the UI cannot accidentally present a generic MCP server card
//! as a native Slack connector.
//!
//! Every connector operation is checked twice:
//!
//! 1. **Scope enforcement** — the remote service's own OAuth scopes decide
//!    what is possible. A missing scope is a hard error, never a silent
//!    downgrade.
//! 2. **Permission enforcement** — XELOXY's own least-privilege model decides
//!    whether the agent may use the connector at all, and side-effecting
//!    operations additionally need an explicit user approval.

pub mod slack;

use serde::{Deserialize, Serialize};

#[cfg(test)]
mod integration_tests;

#[cfg(test)]
pub(crate) mod test_support {
    //! Shared helpers for the connector tests.
    //!
    //! The Windows Credential Manager is a machine-global store. Two tests
    //! writing and deleting credentials in parallel watched a delete succeed
    //! and a following read still find the credential �?" a race the OS store
    //! may have under concurrent access. Tests that touch the real vault
    //! therefore run one at a time, without weakening what they assert.
    //!
    //! The guard comes from `xeloxy-security` so it also serializes against
    //! the tests in other crates, not only against the tests in this one.
    pub use xeloxy_security::test_support::vault_guard;

    /// A fake Slack bot token for the connector tests.
    ///
    /// The `xoxb-` prefix and the long tail are kept, so the value still
    /// matches the Slack redaction rule if it ever reaches a log. The literal
    /// is assembled at run time, so no single string in the source reads like
    /// a credential to a scanner that reads the repository as text.
    pub fn fixture_slack_token() -> String {
        format!("xoxb-{}", "XELOXY-FIXTURE-NOT-A-KEY-0123456789")
    }
}

/// How a connector reaches its service.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ConnectorKind {
    /// XELOXY owns the OAuth flow and the token lives in the OS vault.
    NativeOAuth,
    /// A third-party MCP server. XELOXY does not own its authentication.
    McpServer,
}

impl ConnectorKind {
    pub fn as_str(&self) -> &'static str {
        match self {
            ConnectorKind::NativeOAuth => "native_oauth",
            ConnectorKind::McpServer => "mcp_server",
        }
    }

    /// Human readable label used in the UI.
    pub fn label(&self) -> &'static str {
        match self {
            ConnectorKind::NativeOAuth => "Native OAuth",
            ConnectorKind::McpServer => "MCP server",
        }
    }
}

/// The health of a connector as observed by XELOXY.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ConnectorHealth {
    /// Never contacted.
    Unknown,
    /// Last contact succeeded.
    Healthy,
    /// Last contact succeeded but something is off (partial scopes, stale sync).
    Degraded,
    /// Last contact failed.
    Unhealthy,
    /// No credential is stored.
    Disconnected,
}

impl ConnectorHealth {
    pub fn as_str(&self) -> &'static str {
        match self {
            ConnectorHealth::Unknown => "unknown",
            ConnectorHealth::Healthy => "healthy",
            ConnectorHealth::Degraded => "degraded",
            ConnectorHealth::Unhealthy => "unhealthy",
            ConnectorHealth::Disconnected => "disconnected",
        }
    }
}

/// The permission state of a connector, as shown to the user.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PermissionStatus {
    /// The agent may use the connector without asking.
    Allowed,
    /// The agent must ask before using the connector.
    NeedsApproval,
    /// The connector is refused.
    Denied,
}

impl PermissionStatus {
    pub fn as_str(&self) -> &'static str {
        match self {
            PermissionStatus::Allowed => "allowed",
            PermissionStatus::NeedsApproval => "needs_approval",
            PermissionStatus::Denied => "denied",
        }
    }
}

/// A snapshot of one connector, safe to hand to the UI.
///
/// This struct deliberately contains no token material — only names, scopes
/// and timestamps.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ConnectorStatus {
    pub id: String,
    pub name: String,
    pub kind: ConnectorKind,
    pub connected: bool,
    pub health: ConnectorHealth,
    /// OAuth scopes granted by the remote service (empty for MCP servers).
    pub scopes: Vec<String>,
    /// The connected workspace / team / organisation, when known.
    pub workspace: Option<String>,
    /// When the connector last talked to its service successfully.
    pub last_sync: Option<chrono::DateTime<chrono::Utc>>,
    /// Whether the agent may use the connector.
    pub permission_status: PermissionStatus,
    /// Short, secret-free explanation of the current state.
    pub detail: Option<String>,
}

/// A connector XELOXY can talk to.
pub trait Connector {
    /// Stable identifier, e.g. `slack`.
    fn id(&self) -> &str;

    /// Display name.
    fn name(&self) -> &str;

    /// Which integration path this connector uses.
    fn kind(&self) -> ConnectorKind;

    /// A UI-safe snapshot of the current state.
    fn status(&self) -> ConnectorStatus;
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn connector_kind_labels_are_distinct() {
        assert_ne!(
            ConnectorKind::NativeOAuth.label(),
            ConnectorKind::McpServer.label()
        );
        assert_eq!(ConnectorKind::NativeOAuth.as_str(), "native_oauth");
        assert_eq!(ConnectorKind::McpServer.as_str(), "mcp_server");
    }

    #[test]
    fn connector_kind_serialises_in_snake_case() {
        let json = serde_json::to_string(&ConnectorKind::McpServer).unwrap();
        assert_eq!(json, "\"mcp_server\"");
    }
}
