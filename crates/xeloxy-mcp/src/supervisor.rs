//! Actor-style supervision of MCP servers.

use std::collections::HashMap;
use std::path::Path;
use std::sync::{Arc, RwLock};
use std::time::Duration;

use serde_json::{json, Value};
use tokio::sync::Mutex;
use xeloxy_core::{AppEvent, EventBus, Result, XeloxyError};

use crate::protocol::{JsonRpcRequest, McpTool};
use crate::registry::{McpRegistry, McpServerConfig};
use crate::transport::{parse_tools, HttpTransport, McpTransport, StdioTransport, TransportKind};

/// Heartbeat period for supervised MCP servers.
pub fn heartbeat_interval_ms() -> u64 {
    10_000
}

/// Exponential restart backoff, capped at 60 seconds.
pub fn restart_backoff(attempt: u32) -> Duration {
    let base = 1_000u64.saturating_mul(1u64 << attempt.min(6));
    Duration::from_millis(base.min(60_000))
}

struct ServerActor {
    config: McpServerConfig,
    transport: McpTransport,
    tools: Vec<McpTool>,
}

/// Supervises every configured MCP server.
#[derive(Clone)]
pub struct McpSupervisor {
    /// The live registry. It is shared so the UI can add or remove a server
    /// while the app is running, without restarting the process.
    registry: Arc<RwLock<McpRegistry>>,
    bus: EventBus,
    actors: Arc<Mutex<HashMap<String, ServerActor>>>,
}

impl McpSupervisor {
    pub fn new(registry: McpRegistry, bus: EventBus) -> Self {
        Self {
            registry: Arc::new(RwLock::new(registry)),
            bus,
            actors: Arc::new(Mutex::new(HashMap::new())),
        }
    }

    /// A snapshot of the registry.
    ///
    /// This returns an owned copy rather than a borrow so a caller can hold
    /// it across an `await` without keeping a lock guard alive.
    pub fn registry(&self) -> McpRegistry {
        self.registry
            .read()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
            .clone()
    }

    /// Replace the live registry.
    pub fn set_registry(&self, registry: McpRegistry) {
        let mut guard = self
            .registry
            .write()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        *guard = registry;
    }

    /// Bring the running servers in line with the registry.
    ///
    /// A server that was removed or disabled is stopped; a server that was
    /// added or re-enabled is started. Servers that are already running are
    /// left alone, so this is safe to call after any registry change.
    pub async fn reconcile(&self) -> Result<()> {
        let registry = self.registry();

        {
            let mut actors = self.actors.lock().await;
            let ids: Vec<String> = actors.keys().cloned().collect();
            for id in ids {
                let keep = registry
                    .get(&id)
                    .map(|config| config.enabled)
                    .unwrap_or(false);
                if !keep {
                    if let Some(actor) = actors.remove(&id) {
                        let _ = actor.transport.close().await;
                    }
                }
            }
        }

        let running = self.running_servers();
        for config in registry.servers().iter().filter(|s| s.enabled) {
            if running.contains(&config.id) {
                continue;
            }
            if let Err(err) = self.start_server(config).await {
                self.bus.publish(AppEvent::Status {
                    message: format!("MCP server `{}` failed to start: {err}", config.id),
                });
            }
        }
        Ok(())
    }

    /// Load the registry from disk, adopt it and reconcile the running servers.
    pub async fn reload(&self, path: &Path) -> Result<()> {
        let registry = McpRegistry::load(path)?;
        self.set_registry(registry);
        self.reconcile().await
    }

    /// Start every enabled server and perform the MCP handshake.
    pub async fn start_all(&self) -> Result<()> {
        let mut errors = Vec::new();
        let registry = self.registry();
        for config in registry.servers().iter().filter(|s| s.enabled) {
            match self.start_server(config).await {
                Ok(()) => {}
                Err(err) => {
                    errors.push(format!("{}: {err}", config.id));
                    self.bus.publish(AppEvent::Status {
                        message: format!("MCP server `{}` failed to start: {err}", config.id),
                    });
                }
            }
        }
        if errors.is_empty() {
            Ok(())
        } else {
            Err(XeloxyError::Mcp(errors.join("; ")))
        }
    }

    /// Start one server: spawn the transport, initialize, list tools.
    ///
    /// The configuration is validated first. A server that reaches the
    /// network without an explicit policy, or that a skill asked for without
    /// the user reviewing it, is refused before any process is spawned.
    pub async fn start_server(&self, config: &McpServerConfig) -> Result<()> {
        if let Err(err) = config.validate() {
            return Err(XeloxyError::Mcp(format!(
                "MCP server `{}` was refused: {err}",
                config.id
            )));
        }

        let transport = match &config.transport {
            TransportKind::Stdio { command, args, env } => McpTransport::Stdio(
                StdioTransport::new(command.clone(), args.clone(), env.clone())?,
            ),
            TransportKind::Http { url } => McpTransport::Http(HttpTransport::new(url.clone())),
            TransportKind::Sse { url } => McpTransport::Http(HttpTransport::new(url.clone())),
        };

        let mut actors = self.actors.lock().await;
        actors.insert(
            config.id.clone(),
            ServerActor {
                config: config.clone(),
                transport,
                tools: Vec::new(),
            },
        );
        drop(actors);

        self.initialize(&config.id).await?;
        self.refresh_tools(&config.id).await?;
        self.bus.publish(AppEvent::Status {
            message: format!("MCP server `{}` connected", config.id),
        });
        Ok(())
    }

    /// Run the MCP `initialize` handshake for one server.
    pub async fn initialize(&self, server_id: &str) -> Result<Value> {
        let request = JsonRpcRequest::new(
            1,
            "initialize",
            json!({
                "protocolVersion": "2024-11-05",
                "capabilities": {},
                "clientInfo": { "name": "xeloxy", "version": env!("CARGO_PKG_VERSION") }
            }),
        );
        let response = self.send(server_id, &request).await?;
        response.into_result()
    }

    /// Refresh the cached tool list for one server.
    pub async fn refresh_tools(&self, server_id: &str) -> Result<Vec<McpTool>> {
        let request = JsonRpcRequest::new(2, "tools/list", json!({}));
        let response = self.send(server_id, &request).await?;
        let result = response.into_result()?;
        let tools = parse_tools(&result);
        let mut actors = self.actors.lock().await;
        if let Some(actor) = actors.get_mut(server_id) {
            actor.tools = tools.clone();
        }
        Ok(tools)
    }

    /// List the tools of one server.
    pub async fn list_tools(&self, server_id: &str) -> Result<Vec<McpTool>> {
        let cached = {
            let actors = self.actors.lock().await;
            actors.get(server_id).map(|a| a.tools.clone())
        };
        match cached {
            Some(tools) if !tools.is_empty() => Ok(tools),
            _ => self.refresh_tools(server_id).await,
        }
    }

    /// Call a tool on one server.
    pub async fn call_tool(&self, server_id: &str, tool: &str, args: Value) -> Result<Value> {
        let request =
            JsonRpcRequest::new(3, "tools/call", json!({ "name": tool, "arguments": args }));
        let response = self.send(server_id, &request).await?;
        response.into_result()
    }

    /// Ids of the servers that are currently running.
    pub fn running_servers(&self) -> Vec<String> {
        match self.actors.try_lock() {
            Ok(actors) => actors.keys().cloned().collect(),
            Err(_) => Vec::new(),
        }
    }

    /// Display names of the running servers.
    pub fn running_server_names(&self) -> Vec<String> {
        match self.actors.try_lock() {
            Ok(actors) => actors.values().map(|a| a.config.name.clone()).collect(),
            Err(_) => Vec::new(),
        }
    }

    /// Stop every server and reap the child processes.
    pub async fn stop_all(&self) -> Result<()> {
        let mut actors = self.actors.lock().await;
        for (id, actor) in actors.iter() {
            if let Err(err) = actor.transport.close().await {
                tracing::warn!(target: "xeloxy::mcp", "closing `{id}` failed: {err}");
            }
        }
        actors.clear();
        Ok(())
    }

    /// Restart one server after a failure, using exponential backoff.
    pub async fn restart_server(&self, server_id: &str, attempt: u32) -> Result<()> {
        let delay = restart_backoff(attempt);
        self.bus.publish(AppEvent::Status {
            message: format!(
                "Restarting MCP server `{server_id}` in {} ms",
                delay.as_millis()
            ),
        });
        tokio::time::sleep(delay).await;

        let config = self
            .registry()
            .get(server_id)
            .cloned()
            .ok_or_else(|| XeloxyError::NotFound(format!("MCP server `{server_id}`")))?;

        {
            let mut actors = self.actors.lock().await;
            if let Some(actor) = actors.remove(server_id) {
                let _ = actor.transport.close().await;
            }
        }
        self.start_server(&config).await
    }

    async fn send(
        &self,
        server_id: &str,
        request: &JsonRpcRequest,
    ) -> Result<crate::protocol::JsonRpcResponse> {
        let actors = self.actors.lock().await;
        let actor = actors.get(server_id).ok_or_else(|| {
            XeloxyError::NotFound(format!("MCP server `{server_id}` is not running"))
        })?;
        actor.transport.send(request).await
    }
}
