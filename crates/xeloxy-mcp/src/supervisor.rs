//! Actor-style supervision of MCP servers.

use std::collections::HashMap;
use std::path::Path;
use std::sync::{Arc, RwLock};
use std::time::Duration;

use serde::Serialize;
use serde_json::{json, Value};
use tokio::sync::Mutex;
use xeloxy_core::{AppEvent, EventBus, Result, XeloxyError};
use xeloxy_security::audit::{AuditKind, AuditLog};

use crate::permissions::validate_origin_resolved;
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

/// What the supervisor knows about one server right now.
///
/// The interface shows a state and a short reason, so the states here are
/// the ones a person can act on. A state that is not in this list is not
/// shown as a guess.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum McpServerState {
    /// The server has not been started yet.
    Idle,
    /// The server is being started right now.
    Starting,
    /// The handshake finished and the tools are listed.
    Connected,
    /// The server refused the connection or could not be reached.
    Failed,
    /// The server wants a sign-in before it will talk.
    NeedsSignIn,
}

impl McpServerState {
    /// Stable identifier used in the API and in the interface.
    pub fn id(&self) -> &'static str {
        match self {
            McpServerState::Idle => "idle",
            McpServerState::Starting => "starting",
            McpServerState::Connected => "connected",
            McpServerState::Failed => "failed",
            McpServerState::NeedsSignIn => "needs_sign_in",
        }
    }

    /// The label the person reads.
    pub fn label(&self) -> &'static str {
        match self {
            McpServerState::Idle => "Not started",
            McpServerState::Starting => "Starting",
            McpServerState::Connected => "Connected",
            McpServerState::Failed => "Failed",
            McpServerState::NeedsSignIn => "Needs sign-in",
        }
    }
}

/// One server's state and the reason behind it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct McpServerStatus {
    /// The state itself.
    pub state: McpServerState,
    /// The short reason, the way the interface reads it.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub reason: Option<String>,
    /// The full reason, for the details.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub detail: Option<String>,
}

/// Classify a start failure.
///
/// A server that answers with an authentication challenge is not broken: it
/// wants the person to sign in. A server on a private address is not broken
/// either: it is waiting for the person to allow that address. Everything
/// else is a plain failure.
///
/// The reason is short enough to read in a table cell; the full text stays
/// in the detail.
pub fn classify_start_failure(error: &XeloxyError) -> (McpServerState, &'static str) {
    let text = error.to_string().to_ascii_lowercase();
    if text.contains("401")
        || text.contains("403")
        || text.contains("unauthorized")
        || text.contains("forbidden")
        || text.contains("sign in")
        || text.contains("sign-in")
    {
        return (McpServerState::NeedsSignIn, "the server wants a sign-in");
    }
    if text.contains("private address") || text.contains("loopback name") {
        return (
            McpServerState::Failed,
            "this address is on a private network",
        );
    }
    if text.contains("not in the allow list") {
        return (
            McpServerState::Failed,
            "the address is not the allowed host",
        );
    }
    if text.contains("outbound network access is disabled") {
        return (
            McpServerState::Failed,
            "the server may not reach the network",
        );
    }
    if text.contains("request failed")
        || text.contains("failed to spawn")
        || text.contains("write failed")
        || text.contains("read failed")
        || text.contains("body failed")
        || text.contains("refused")
    {
        return (McpServerState::Failed, "unable to connect");
    }
    (McpServerState::Failed, "the server did not answer")
}

/// A way to get the credential a server needs.
///
/// The MCP crate does not know where credentials live. The application that
/// owns the supervisor passes a resolver, and the secret is handed over only
/// when a request is about to be made.
pub type CredentialResolver = Arc<dyn Fn(&McpServerConfig) -> Option<String> + Send + Sync>;

/// Supervises every configured MCP server.
#[derive(Clone)]
pub struct McpSupervisor {
    /// The live registry. It is shared so the UI can add or remove a server
    /// while the app is running, without restarting the process.
    registry: Arc<RwLock<McpRegistry>>,
    bus: EventBus,
    actors: Arc<Mutex<HashMap<String, ServerActor>>>,
    /// What each server is doing right now, and why.
    statuses: Arc<RwLock<HashMap<String, McpServerStatus>>>,
    /// Where the access token of a server comes from.
    credentials: Option<CredentialResolver>,
    /// Where the lifecycle of a server is recorded.
    ///
    /// The log is optional so the crate can be used without one. When it is
    /// there, every server that starts or stops is written down with its id
    /// and its transport.
    audit: Option<AuditLog>,
}

impl McpSupervisor {
    pub fn new(registry: McpRegistry, bus: EventBus) -> Self {
        Self {
            registry: Arc::new(RwLock::new(registry)),
            bus,
            actors: Arc::new(Mutex::new(HashMap::new())),
            statuses: Arc::new(RwLock::new(HashMap::new())),
            credentials: None,
            audit: None,
        }
    }

    /// A supervisor that records the lifecycle of every server.
    pub fn with_audit(mut self, audit: AuditLog) -> Self {
        self.audit = Some(audit);
        self
    }

    /// Write one line about a server that started or stopped.
    fn audit_lifecycle(&self, action: &str, config: &McpServerConfig) {
        let Some(audit) = &self.audit else {
            return;
        };
        audit.record(
            AuditKind::Connector,
            format!("MCP server `{}` {action}", config.id),
            None,
            None,
            Some(action),
            json!({
                "server": config.id,
                "transport": config.transport.label(),
                "endpoint": config.endpoint(),
            }),
        );
    }

    /// A supervisor that can ask for the access token of a server.
    pub fn with_credentials(
        registry: McpRegistry,
        bus: EventBus,
        credentials: CredentialResolver,
    ) -> Self {
        let mut supervisor = Self::new(registry, bus);
        supervisor.credentials = Some(credentials);
        supervisor
    }

    /// The access token of a server, when it has one.
    fn access_token(&self, config: &McpServerConfig) -> Option<String> {
        let resolver = self.credentials.as_ref()?;
        resolver(config)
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
                        self.audit_lifecycle("stopped", &actor.config);
                    }
                    /* A server that was stopped is not connected any more. */
                    self.set_status(&id, McpServerState::Idle, None, None);
                }
            }
        }

        let running = self.running_servers();
        for config in registry.servers().iter().filter(|s| s.enabled) {
            if running.contains(&config.id) {
                continue;
            }
            self.set_status(&config.id, McpServerState::Starting, None, None);
            if let Err(err) = self.start_server(config).await {
                let (state, reason) = classify_start_failure(&err);
                self.set_status(
                    &config.id,
                    state,
                    Some(reason.to_string()),
                    Some(err.to_string()),
                );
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
            /* A refused configuration is a failure the person has to see,
            so the reason is recorded rather than only returned. */
            let message = format!("MCP server `{}` was refused: {err}", config.id);
            self.set_status(
                &config.id,
                McpServerState::Failed,
                Some("the configuration was refused".to_string()),
                Some(message.clone()),
            );
            return Err(XeloxyError::Mcp(message));
        }

        let token = self.access_token(config);
        let transport = match &config.transport {
            TransportKind::Stdio { command, args, env } => McpTransport::Stdio(
                StdioTransport::new(command.clone(), args.clone(), env.clone())?,
            ),
            TransportKind::Http { url } => {
                /* The address is checked with the name resolved, so a host
                that points at a private address is refused before a
                request goes out. */
                if let Err(err) = validate_origin_resolved(url, &config.network).await {
                    let message = format!("MCP server `{}` was refused: {err}", config.id);
                    self.set_status(
                        &config.id,
                        McpServerState::Failed,
                        Some("the address was refused".to_string()),
                        Some(message.clone()),
                    );
                    return Err(XeloxyError::Mcp(message));
                }
                McpTransport::Http(
                    HttpTransport::with_token(url.clone(), token.clone())
                        .with_policy(config.network.clone()),
                )
            }
            TransportKind::Sse { url } => {
                if let Err(err) = validate_origin_resolved(url, &config.network).await {
                    let message = format!("MCP server `{}` was refused: {err}", config.id);
                    self.set_status(
                        &config.id,
                        McpServerState::Failed,
                        Some("the address was refused".to_string()),
                        Some(message.clone()),
                    );
                    return Err(XeloxyError::Mcp(message));
                }
                McpTransport::Http(
                    HttpTransport::with_token(url.clone(), token.clone())
                        .with_policy(config.network.clone()),
                )
            }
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

        self.set_status(&config.id, McpServerState::Starting, None, None);
        if let Err(err) = self.initialize(&config.id).await {
            let (state, reason) = classify_start_failure(&err);
            self.set_status(
                &config.id,
                state,
                Some(reason.to_string()),
                Some(err.to_string()),
            );
            return Err(err);
        }
        if let Err(err) = self.refresh_tools(&config.id).await {
            let (state, reason) = classify_start_failure(&err);
            self.set_status(
                &config.id,
                state,
                Some(reason.to_string()),
                Some(err.to_string()),
            );
            return Err(err);
        }
        self.set_status(&config.id, McpServerState::Connected, None, None);
        self.audit_lifecycle("started", config);
        self.bus.publish(AppEvent::Status {
            message: format!("MCP server `{}` connected", config.id),
        });
        Ok(())
    }

    /// Try to reach a server without adding it to the registry.
    ///
    /// This is what the "Test connection" action uses: the configuration is
    /// validated and the handshake is performed against a throwaway actor, so
    /// nothing is started, registered or left behind.
    pub async fn probe(&self, config: &McpServerConfig) -> std::result::Result<(), XeloxyError> {
        config.validate().map_err(|err| {
            XeloxyError::Mcp(format!("MCP server `{}` was refused: {err}", config.id))
        })?;

        let token = self.access_token(config);
        let transport = match &config.transport {
            TransportKind::Stdio { command, args, env } => McpTransport::Stdio(
                StdioTransport::new(command.clone(), args.clone(), env.clone())?,
            ),
            TransportKind::Http { url } => {
                if let Err(err) = validate_origin_resolved(url, &config.network).await {
                    return Err(XeloxyError::Mcp(format!(
                        "MCP server `{}` was refused: {err}",
                        config.id
                    )));
                }
                McpTransport::Http(
                    HttpTransport::with_token(url.clone(), token.clone())
                        .with_policy(config.network.clone()),
                )
            }
            TransportKind::Sse { url } => {
                if let Err(err) = validate_origin_resolved(url, &config.network).await {
                    return Err(XeloxyError::Mcp(format!(
                        "MCP server `{}` was refused: {err}",
                        config.id
                    )));
                }
                McpTransport::Http(
                    HttpTransport::with_token(url.clone(), token.clone())
                        .with_policy(config.network.clone()),
                )
            }
        };

        let probe_id = format!("{}-probe", config.id);
        {
            let mut actors = self.actors.lock().await;
            actors.insert(
                probe_id.clone(),
                ServerActor {
                    config: config.clone(),
                    transport,
                    tools: Vec::new(),
                },
            );
        }

        let result = async {
            self.initialize(&probe_id).await?;
            self.refresh_tools(&probe_id).await?;
            Ok::<(), XeloxyError>(())
        }
        .await;

        /* The throwaway actor is closed either way: a failed test must not
        leave a process running. */
        if let Some(actor) = self.actors.lock().await.remove(&probe_id) {
            let _ = actor.transport.close().await;
        }

        result
    }

    /// Record what a server is doing.
    fn set_status(
        &self,
        id: &str,
        state: McpServerState,
        reason: Option<String>,
        detail: Option<String>,
    ) {
        let mut statuses = self
            .statuses
            .write()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        statuses.insert(
            id.to_string(),
            McpServerStatus {
                state,
                reason: reason
                    .map(|text| text.trim().to_string())
                    .filter(|text| !text.is_empty()),
                detail: detail
                    .map(|text| {
                        /* The error kind prefix is the app's own wording; the
                        reason itself is what the person needs. */
                        text.trim()
                            .strip_prefix("mcp error: ")
                            .unwrap_or(text.trim())
                            .to_string()
                    })
                    .filter(|text| !text.is_empty()),
            },
        );
    }

    /// What every known server is doing right now.
    pub fn server_statuses(&self) -> HashMap<String, McpServerStatus> {
        self.statuses
            .read()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
            .clone()
    }

    /// What one server is doing right now.
    pub fn server_status(&self, id: &str) -> Option<McpServerStatus> {
        self.statuses
            .read()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
            .get(id)
            .cloned()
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
            self.audit_lifecycle("stopped", &actor.config);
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
        self.restart_now(server_id).await
    }

    /// Start one server again, right now, with the credentials it has now.
    ///
    /// A server that was started before a sign-in is running without a
    /// token, so it has to be replaced rather than left alone. The token is
    /// read from the vault when the new transport is built.
    pub async fn restart_now(&self, server_id: &str) -> Result<()> {
        let config = self
            .registry()
            .get(server_id)
            .cloned()
            .ok_or_else(|| XeloxyError::NotFound(format!("MCP server `{server_id}`")))?;

        {
            let mut actors = self.actors.lock().await;
            if let Some(actor) = actors.remove(server_id) {
                let _ = actor.transport.close().await;
                self.audit_lifecycle("stopped", &actor.config);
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
