//! JSON-RPC 2.0 / MCP protocol types.

use serde::{Deserialize, Serialize};
use serde_json::Value;

/// A JSON-RPC request sent to an MCP server.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct JsonRpcRequest {
    pub jsonrpc: String,
    pub id: u64,
    pub method: String,
    pub params: Value,
}

impl JsonRpcRequest {
    pub fn new(id: u64, method: &str, params: Value) -> Self {
        Self {
            jsonrpc: "2.0".to_string(),
            id,
            method: method.to_string(),
            params,
        }
    }

    /// Serialise as a single line (the stdio MCP framing).
    pub fn to_line(&self) -> String {
        serde_json::to_string(self).unwrap_or_else(|_| "{}".to_string())
    }
}

/// A JSON-RPC error object.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct JsonRpcError {
    pub code: i64,
    pub message: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub data: Option<Value>,
}

/// A JSON-RPC response.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct JsonRpcResponse {
    pub jsonrpc: String,
    #[serde(default)]
    pub id: Option<u64>,
    #[serde(default)]
    pub result: Option<Value>,
    #[serde(default)]
    pub error: Option<JsonRpcError>,
}

impl JsonRpcResponse {
    /// Convert a response into its result, mapping protocol errors.
    pub fn into_result(self) -> xeloxy_core::Result<Value> {
        if let Some(error) = self.error {
            return Err(xeloxy_core::XeloxyError::Mcp(format!(
                "JSON-RPC error {}: {}",
                error.code, error.message
            )));
        }
        Ok(self.result.unwrap_or(Value::Null))
    }
}

/// What a server says about a tool's behaviour.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
pub struct ToolAnnotations {
    /// The server states that the tool only reads. A tool without this hint
    /// is treated as side-effecting.
    #[serde(default, rename = "readOnlyHint", alias = "read_only_hint")]
    pub read_only_hint: Option<bool>,
    /// The server states that the tool may destroy data.
    #[serde(default, rename = "destructiveHint", alias = "destructive_hint")]
    pub destructive_hint: Option<bool>,
}

impl ToolAnnotations {
    /// Whether the tool only reads.
    pub fn is_read_only(&self) -> bool {
        self.read_only_hint == Some(true)
    }
}

/// A tool advertised by an MCP server.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct McpTool {
    pub name: String,
    #[serde(default)]
    pub description: String,
    #[serde(default, alias = "inputSchema")]
    pub input_schema: Value,
    /// What the server says about the tool's behaviour.
    #[serde(default)]
    pub annotations: ToolAnnotations,
}

/// The result of the MCP `initialize` handshake.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct InitializeResult {
    #[serde(default, alias = "protocolVersion")]
    pub protocol_version: String,
    #[serde(default, alias = "serverInfo")]
    pub server_info: Value,
    #[serde(default)]
    pub capabilities: Value,
}
