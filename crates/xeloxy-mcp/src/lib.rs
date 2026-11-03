//! Fault tolerant MCP client/server hub.
//!
//! Supports `stdio`, `streamable HTTP` and `SSE` MCP servers, supervises each
//! one with heartbeats and exponential backoff restarts, and exposes the four
//! OpenWork-style core capability tools natively.

pub mod capabilities;
pub mod protocol;
pub mod registry;
pub mod supervisor;
pub mod transport;

pub use capabilities::{CapabilityHub, CapabilityMatch, SkillDescriptor};
pub use protocol::{InitializeResult, JsonRpcError, JsonRpcRequest, JsonRpcResponse, McpTool};
pub use registry::{McpRegistry, McpServerConfig};
pub use supervisor::{heartbeat_interval_ms, restart_backoff, McpSupervisor};
pub use transport::{HttpTransport, McpTransport, StdioTransport, TransportKind};

#[cfg(test)]
mod tests;
