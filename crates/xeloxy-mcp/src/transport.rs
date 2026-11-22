//! MCP transports: stdio child processes and HTTP endpoints.

use std::process::Stdio;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::Arc;

use serde::{Deserialize, Serialize};
use serde_json::Value;
use tokio::io::{AsyncBufReadExt, AsyncWriteExt, BufReader};
use tokio::process::{Child, Command};
use tokio::sync::Mutex;
use xeloxy_core::{HideConsole, Result, XeloxyError};

use crate::permissions::{validate_origin_resolved, NetworkPolicy};
use crate::protocol::{JsonRpcRequest, JsonRpcResponse};

/// How to reach an MCP server.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum TransportKind {
    Stdio {
        command: String,
        #[serde(default)]
        args: Vec<String>,
        #[serde(default)]
        env: Vec<(String, String)>,
    },
    Http {
        url: String,
    },
    Sse {
        url: String,
    },
}

impl TransportKind {
    pub fn label(&self) -> &'static str {
        match self {
            TransportKind::Stdio { .. } => "stdio",
            TransportKind::Http { .. } => "http",
            TransportKind::Sse { .. } => "sse",
        }
    }
}

/// A transport that can carry JSON-RPC messages to an MCP server.
pub enum McpTransport {
    Stdio(StdioTransport),
    Http(HttpTransport),
}

impl McpTransport {
    pub fn kind(&self) -> &TransportKind {
        match self {
            McpTransport::Stdio(t) => &t.kind,
            McpTransport::Http(t) => &t.kind,
        }
    }

    pub async fn send(&self, request: &JsonRpcRequest) -> Result<JsonRpcResponse> {
        match self {
            McpTransport::Stdio(t) => t.send(request).await,
            McpTransport::Http(t) => t.send(request).await,
        }
    }

    pub async fn close(&self) -> Result<()> {
        match self {
            McpTransport::Stdio(t) => t.close().await,
            McpTransport::Http(t) => t.close().await,
        }
    }
}

/// MCP server over a child process speaking newline delimited JSON.
pub struct StdioTransport {
    kind: TransportKind,
    child: Arc<Mutex<Option<Child>>>,
    stdin: Arc<Mutex<Option<tokio::process::ChildStdin>>>,
    stdout: Arc<Mutex<Option<BufReader<tokio::process::ChildStdout>>>>,
    next_id: AtomicU64,
}

impl StdioTransport {
    pub fn new(command: String, args: Vec<String>, env: Vec<(String, String)>) -> Result<Self> {
        let mut cmd = Command::new(&command);
        cmd.args(&args)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::null())
            .kill_on_drop(true)
            // A desktop application must not open a console window every
            // time it starts a server.
            .hide_console();
        for (key, value) in &env {
            cmd.env(key, value);
        }
        let mut child = cmd.spawn().map_err(|e| {
            XeloxyError::Mcp(format!("failed to spawn MCP server `{command}`: {e}"))
        })?;
        let stdin = child.stdin.take();
        let stdout = child.stdout.take().map(BufReader::new);
        Ok(Self {
            kind: TransportKind::Stdio { command, args, env },
            child: Arc::new(Mutex::new(Some(child))),
            stdin: Arc::new(Mutex::new(stdin)),
            stdout: Arc::new(Mutex::new(stdout)),
            next_id: AtomicU64::new(1),
        })
    }

    /// Allocate the next JSON-RPC request id.
    pub fn next_id(&self) -> u64 {
        self.next_id.fetch_add(1, Ordering::SeqCst)
    }
}

impl StdioTransport {
    async fn send(&self, request: &JsonRpcRequest) -> Result<JsonRpcResponse> {
        {
            let mut stdin = self.stdin.lock().await;
            let writer = stdin
                .as_mut()
                .ok_or_else(|| XeloxyError::Mcp("MCP stdin is closed".into()))?;
            writer
                .write_all(request.to_line().as_bytes())
                .await
                .map_err(|e| XeloxyError::Mcp(format!("MCP write failed: {e}")))?;
            writer
                .write_all(b"\n")
                .await
                .map_err(|e| XeloxyError::Mcp(format!("MCP write failed: {e}")))?;
            writer
                .flush()
                .await
                .map_err(|e| XeloxyError::Mcp(format!("MCP flush failed: {e}")))?;
        }

        let mut stdout = self.stdout.lock().await;
        let reader = stdout
            .as_mut()
            .ok_or_else(|| XeloxyError::Mcp("MCP stdout is closed".into()))?;
        loop {
            let mut line = String::new();
            let read = reader
                .read_line(&mut line)
                .await
                .map_err(|e| XeloxyError::Mcp(format!("MCP read failed: {e}")))?;
            if read == 0 {
                return Err(XeloxyError::Mcp("MCP server closed the stream".into()));
            }
            let trimmed = line.trim();
            if trimmed.is_empty() {
                continue;
            }
            match serde_json::from_str::<JsonRpcResponse>(trimmed) {
                Ok(response) => return Ok(response),
                Err(_) => continue, // ignore non JSON-RPC chatter
            }
        }
    }

    async fn close(&self) -> Result<()> {
        {
            let mut stdin = self.stdin.lock().await;
            stdin.take();
        }
        {
            let mut stdout = self.stdout.lock().await;
            stdout.take();
        }
        let mut child = self.child.lock().await;
        if let Some(mut process) = child.take() {
            let _ = process.kill().await;
            let _ = process.wait().await;
        }
        Ok(())
    }
}

/// MCP server over a streamable HTTP endpoint.
pub struct HttpTransport {
    kind: TransportKind,
    http: reqwest::Client,
    /// The access token sent with every request, when the server needs one.
    ///
    /// The token is never written to the registry, never printed and never
    /// part of an error message.
    token: Option<String>,
    /// The network policy the address is checked against.
    ///
    /// The address is checked again before every request, so a server that
    /// starts pointing somewhere else after it was allowed is refused.
    policy: NetworkPolicy,
}

impl HttpTransport {
    pub fn new(url: String) -> Self {
        Self::with_token(url, None)
    }

    /// A transport that sends an access token with every request.
    pub fn with_token(url: String, token: Option<String>) -> Self {
        let http = reqwest::Client::builder()
            .timeout(std::time::Duration::from_secs(60))
            .build()
            .unwrap_or_default();
        Self {
            kind: TransportKind::Http { url },
            http,
            token,
            policy: NetworkPolicy::PublicOnly,
        }
    }

    /// The policy the address is checked against before every request.
    pub fn with_policy(mut self, policy: NetworkPolicy) -> Self {
        self.policy = policy;
        self
    }
}

impl HttpTransport {
    async fn send(&self, request: &JsonRpcRequest) -> Result<JsonRpcResponse> {
        let TransportKind::Http { url } = &self.kind else {
            return Err(XeloxyError::Mcp("not an HTTP transport".into()));
        };
        /* The address is checked again here, with the name resolved. The
        check when the server was added only covers that moment. */
        if let Err(err) = validate_origin_resolved(url, &self.policy).await {
            return Err(XeloxyError::Mcp(format!(
                "MCP request to {url} was refused: {err}"
            )));
        }
        let mut builder = self
            .http
            .post(url)
            .json(request)
            .header("Accept", "application/json, text/event-stream");
        if let Some(token) = &self.token {
            builder = builder.bearer_auth(token);
        }
        let response = builder
            .send()
            .await
            .map_err(|e| XeloxyError::Mcp(format!("MCP HTTP request failed: {e}")))?;

        if !response.status().is_success() {
            return Err(XeloxyError::Mcp(format!(
                "MCP HTTP returned {}",
                response.status().as_u16()
            )));
        }

        let content_type = response
            .headers()
            .get(reqwest::header::CONTENT_TYPE)
            .and_then(|v| v.to_str().ok())
            .unwrap_or("")
            .to_string();

        let body = response
            .text()
            .await
            .map_err(|e| XeloxyError::Mcp(format!("MCP HTTP body failed: {e}")))?;

        if content_type.contains("text/event-stream") {
            for line in body.lines() {
                if let Some(data) = line.strip_prefix("data:") {
                    let data = data.trim();
                    if data.is_empty() || data == "[DONE]" {
                        continue;
                    }
                    if let Ok(parsed) = serde_json::from_str::<JsonRpcResponse>(data) {
                        return Ok(parsed);
                    }
                }
            }
            return Err(XeloxyError::Mcp(
                "MCP SSE response had no JSON-RPC frame".into(),
            ));
        }

        serde_json::from_str::<JsonRpcResponse>(&body)
            .map_err(|e| XeloxyError::Mcp(format!("MCP HTTP returned invalid JSON: {e}")))
    }

    async fn close(&self) -> Result<()> {
        Ok(())
    }
}

/// Parse an MCP `tools/list` result into tool descriptors.
pub fn parse_tools(result: &Value) -> Vec<crate::protocol::McpTool> {
    result
        .get("tools")
        .and_then(|t| t.as_array())
        .map(|items| {
            items
                .iter()
                .filter_map(|item| {
                    let name = item.get("name")?.as_str()?.to_string();
                    let description = item
                        .get("description")
                        .and_then(|d| d.as_str())
                        .unwrap_or_default()
                        .to_string();
                    let input_schema = item
                        .get("inputSchema")
                        .or_else(|| item.get("input_schema"))
                        .cloned()
                        .unwrap_or(Value::Null);
                    let annotations = item
                        .get("annotations")
                        .cloned()
                        .and_then(|value| serde_json::from_value(value).ok())
                        .unwrap_or_default();
                    Some(crate::protocol::McpTool {
                        name,
                        description,
                        input_schema,
                        annotations,
                    })
                })
                .collect()
        })
        .unwrap_or_default()
}
