//! Fault tolerant MCP client/server hub.
//!
//! Supports `stdio`, `streamable HTTP` and `SSE` MCP servers, supervises each
//! one with heartbeats and exponential backoff restarts, and exposes the four
//! OpenWork-style core capability tools natively.

pub mod capabilities;
pub mod guard;
pub mod oauth;
pub mod permissions;
pub mod protocol;
pub mod registry;
pub mod replay;
pub mod skills;
pub mod supervisor;
pub mod transport;

pub use capabilities::{CapabilityHub, CapabilityMatch, CapabilityOrigin, SkillDescriptor};
pub use guard::{guard_text, guard_value, scan_value, GuardReport};
pub use oauth::{AuthorizationServer, OAuthClient, PendingAuthorization, TokenSet};
pub use permissions::{
    capability_for_permissions, endpoint_authority, endpoint_host, ensure_declared, host_matches,
    is_private_address, reaches_outside_the_workspace, validate_origin, validate_origin_resolved,
    McpConfigError, McpPermission, NetworkPolicy,
};
pub use protocol::{InitializeResult, JsonRpcError, JsonRpcRequest, JsonRpcResponse, McpTool};
pub use registry::{McpOrigin, McpRegistry, McpServerConfig};
pub use skills::{
    ensure_skill_reviewed, ensure_within_skill, frontmatter_scalar, parse_skill_permissions,
    SkillPermissions,
};
pub use supervisor::{
    heartbeat_interval_ms, restart_backoff, McpServerState, McpServerStatus, McpSupervisor,
};
pub use transport::{HttpTransport, McpTransport, StdioTransport, TransportKind};

#[cfg(test)]
mod tests;
