//! Custom MCP server management.
//!
//! The MCP crate already knew how to describe, validate and supervise a
//! server; nothing exposed that to the person using the app. This module is
//! that missing surface: it lets a user add a **local** server (a `stdio`
//! command on this machine) or a **cloud** server (a remote `http`/`sse`
//! endpoint), edit it, enable or disable it, and remove it.
//!
//! Three rules are enforced here rather than in the browser:
//!
//! 1. A server is validated before it is stored. A remote server that
//!    reaches the network without an explicit policy is refused, and a
//!    private address is refused unless the user opted in.
//! 2. A server the user added by hand is marked as reviewed. A server that a
//!    skill asked for is not, and stays refused until the user reviews it.
//! 3. The registry file on disk is the source of truth. Every change is
//!    written before the running servers are reconciled, so a crash between
//!    the two leaves the file consistent with what the user asked for.

use axum::extract::{Path, Query, State};
use axum::http::{HeaderMap, StatusCode};
use axum::response::{IntoResponse, Response};
use axum::Json;
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use xeloxy_mcp::oauth::{OAuthClient, PendingAuthorization};
use xeloxy_mcp::permissions::{endpoint_authority, endpoint_host, McpPermission, NetworkPolicy};
use xeloxy_mcp::registry::{McpOrigin, McpRegistry, McpServerConfig};
use xeloxy_mcp::supervisor::{classify_start_failure, McpServerState, McpServerStatus};
use xeloxy_mcp::transport::TransportKind;

use crate::state::SharedState;

/// The transport the user picked in the UI.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum TransportChoice {
    /// A local process on this machine, spoken to over stdio.
    Stdio,
    /// A remote endpoint that speaks streamable HTTP.
    Http,
    /// A remote endpoint that speaks server-sent events.
    Sse,
}

impl TransportChoice {
    fn label(self) -> &'static str {
        match self {
            TransportChoice::Stdio => "Local process (stdio)",
            TransportChoice::Http => "Cloud endpoint (HTTP)",
            TransportChoice::Sse => "Cloud endpoint (SSE)",
        }
    }
}

/// The network policy the user picked.
///
/// There is no implicit option. A cloud server starts with the network
/// disabled, and the user has to say how far it may reach.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Deserialize, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum NetworkChoice {
    /// No outbound network at all. The default.
    #[default]
    Disabled,
    /// Only the origins the user listed.
    AllowList,
    /// Any public origin. Private and loopback addresses stay blocked.
    PublicOnly,
    /// Anything, including private ranges. The user has to pick this.
    AllowPrivate,
}

impl NetworkChoice {
    /// Stable identifier used in the API and in the UI.
    fn id(self) -> &'static str {
        match self {
            NetworkChoice::Disabled => "disabled",
            NetworkChoice::AllowList => "allow_list",
            NetworkChoice::PublicOnly => "public_only",
            NetworkChoice::AllowPrivate => "allow_private",
        }
    }

    fn label(self) -> &'static str {
        match self {
            NetworkChoice::Disabled => "No network access",
            NetworkChoice::AllowList => "Only the listed origins",
            NetworkChoice::PublicOnly => "Any public origin",
            NetworkChoice::AllowPrivate => "Any origin, including private networks",
        }
    }

    /// Build the policy this choice describes.
    fn build(self, origins: &[String]) -> NetworkPolicy {
        match self {
            NetworkChoice::Disabled => NetworkPolicy::Disabled,
            NetworkChoice::AllowList => NetworkPolicy::AllowList {
                origins: origins.to_vec(),
            },
            NetworkChoice::PublicOnly => NetworkPolicy::PublicOnly,
            NetworkChoice::AllowPrivate => NetworkPolicy::AllowPrivate {
                origins: origins.to_vec(),
            },
        }
    }
}

/// What the user asked for.
#[derive(Debug, Deserialize)]
pub struct AddServerRequest {
    /// A display name. The id is derived from it.
    pub name: String,
    /// Which transport to use.
    pub transport: TransportChoice,
    /// The executable to run. Only for `stdio`.
    #[serde(default)]
    pub command: String,
    /// Arguments for the executable. Only for `stdio`.
    #[serde(default)]
    pub args: Vec<String>,
    /// The endpoint URL. Only for `http` and `sse`.
    #[serde(default)]
    pub url: String,
    /// The permissions the server needs. Empty means none.
    #[serde(default)]
    pub permissions: Vec<String>,
    /// How far the server may reach the network.
    #[serde(default)]
    pub network_policy: NetworkChoice,
    /// The origins the server may reach. Only used by the list policies.
    #[serde(default)]
    pub allowed_origins: Vec<String>,
    /// Whether the server starts automatically.
    #[serde(default = "default_enabled")]
    pub enabled: bool,
}

fn default_enabled() -> bool {
    true
}

/// A change to an existing server.
#[derive(Debug, Deserialize)]
pub struct UpdateServerRequest {
    pub id: String,
    #[serde(default)]
    pub enabled: Option<bool>,
    #[serde(default)]
    pub permissions: Option<Vec<String>>,
    #[serde(default)]
    pub network_policy: Option<NetworkChoice>,
    #[serde(default)]
    pub allowed_origins: Option<Vec<String>>,
}

/// Remove a server.
#[derive(Debug, Deserialize)]
pub struct RemoveServerRequest {
    pub id: String,
}

/// Turn a name into a stable, filesystem-safe id.
fn slugify(name: &str) -> String {
    let mut out = String::new();
    for ch in name.chars() {
        if ch.is_ascii_alphanumeric() {
            out.push(ch.to_ascii_lowercase());
        } else if !out.ends_with('-') && !out.is_empty() {
            out.push('-');
        }
    }
    let trimmed = out.trim_matches('-').to_string();
    if trimmed.is_empty() {
        "mcp-server".to_string()
    } else {
        trimmed
    }
}

/// Parse the permission names the UI sends.
fn parse_permissions(values: &[String]) -> Vec<McpPermission> {
    values
        .iter()
        .filter_map(|value| McpPermission::parse(value))
        .collect()
}

/// Build the transport the user asked for.
fn build_transport(request: &AddServerRequest) -> Result<TransportKind, String> {
    match request.transport {
        TransportChoice::Stdio => {
            let command = request.command.trim();
            if command.is_empty() {
                return Err("A local MCP server needs the command to run.".to_string());
            }
            Ok(TransportKind::Stdio {
                command: command.to_string(),
                args: request.args.clone(),
                env: Vec::new(),
            })
        }
        TransportChoice::Http | TransportChoice::Sse => {
            let url = request.url.trim();
            if url.is_empty() {
                return Err("A cloud MCP server needs the endpoint URL.".to_string());
            }
            if !url.starts_with("http://") && !url.starts_with("https://") {
                return Err("The endpoint URL must start with http:// or https://.".to_string());
            }
            if request.transport == TransportChoice::Http {
                Ok(TransportKind::Http {
                    url: url.to_string(),
                })
            } else {
                Ok(TransportKind::Sse {
                    url: url.to_string(),
                })
            }
        }
    }
}

/// Describe one server for the UI.
fn describe(
    server: &McpServerConfig,
    running: &[String],
    status: Option<&McpServerStatus>,
) -> Value {
    let rejected = server.validate().err();
    let (command, url) = match &server.transport {
        TransportKind::Stdio { command, args, .. } => {
            (Some(json!({ "command": command, "args": args })), None)
        }
        TransportKind::Http { url } | TransportKind::Sse { url } => (None, Some(url.clone())),
    };
    /* The state comes from the supervisor. A server that is running but has
    no recorded status is connected, because that is the only way an actor
    exists. */
    let state = match status.map(|status| status.state.clone()) {
        Some(state) => state,
        None if running.contains(&server.id) => McpServerState::Connected,
        None if !server.enabled => McpServerState::Idle,
        None => McpServerState::Idle,
    };
    let detail = status.and_then(|status| status.detail.clone());
    let reason = status.and_then(|status| status.reason.clone());
    /* The address the server may reach, the way a person writes it. */
    let allowed_host = url.as_deref().and_then(endpoint_authority).or_else(|| {
        let origins = server.network.origins();
        if origins.is_empty() {
            None
        } else {
            Some(origins.join(", "))
        }
    });
    json!({
        "id": server.id,
        "name": server.name,
        "transport": server.transport.label(),
        "transport_label": match &server.transport {
            TransportKind::Stdio { .. } => TransportChoice::Stdio.label(),
            TransportKind::Http { .. } => TransportChoice::Http.label(),
            TransportKind::Sse { .. } => TransportChoice::Sse.label(),
        },
        "enabled": server.enabled,
        "reviewed": server.reviewed,
        "origin": server.origin.as_str(),
        "origin_label": server.origin.label(),
        "permissions": server.permissions.iter().map(|p| p.as_str()).collect::<Vec<_>>(),
        "permission_labels": server.permissions.iter().map(|p| p.label()).collect::<Vec<_>>(),
        "network_policy": network_choice_of(&server.network),
        "network_policy_label": network_choice_of(&server.network).label(),
        "allowed_origins": server.network.origins(),
        "allow_private_network": server.network.allows_private(),
        "read_only_tools": server.read_only_tools,
        "command": command,
        "url": url,
        "running": running.contains(&server.id),
        "valid": rejected.is_none(),
        "problem": rejected.map(|err| err.to_string()),
        "state": state.id(),
        "state_label": state.label(),
        "state_reason": reason,
        "state_detail": detail,
        "allowed_host": allowed_host,
        "private_network_allowed": server.network.allows_private(),
    })
}

/// Which choice a stored policy came from.
fn network_choice_of(policy: &NetworkPolicy) -> NetworkChoice {
    match policy {
        NetworkPolicy::Disabled => NetworkChoice::Disabled,
        NetworkPolicy::AllowList { .. } => NetworkChoice::AllowList,
        NetworkPolicy::PublicOnly => NetworkChoice::PublicOnly,
        NetworkPolicy::AllowPrivate { .. } => NetworkChoice::AllowPrivate,
    }
}

/// List every configured MCP server.
pub async fn list(State(state): State<SharedState>) -> Json<Value> {
    let registry = state.mcp.registry();
    let running = state.mcp.running_servers();
    let statuses = state.mcp.server_statuses();
    let servers: Vec<Value> = registry
        .servers()
        .iter()
        .map(|s| {
            let mut described = describe(s, &running, statuses.get(&s.id));
            /* The token itself never leaves the vault. The interface only
            learns that there is one, and a masked hint. */
            let hint = state
                .vault
                .load(&token_name(&s.id))
                .ok()
                .map(|secret| masked_hint(secret.expose()));
            described["has_token"] = json!(hint.is_some());
            described["token_hint"] = match hint {
                Some(hint) => json!(hint),
                None => Value::Null,
            };
            described
        })
        .collect();
    Json(json!({
        "servers": servers,
        "running": running,
        "transports": [
            { "id": "stdio", "label": TransportChoice::Stdio.label() },
            { "id": "http", "label": TransportChoice::Http.label() },
            { "id": "sse", "label": TransportChoice::Sse.label() },
        ],
    }))
}

/// What a connection test found.
///
/// The result says which of the two outcomes happened and why, so the
/// interface can show the reason next to the state.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub struct TestConnectionReport {
    /// Whether the server answered.
    pub ok: bool,
    /// The state the server ended in.
    pub state: String,
    /// The label the person reads.
    pub state_label: String,
    /// The short reason, the way the interface reads it.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub reason: Option<String>,
    /// The reason, in plain language.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub detail: Option<String>,
}

/// Test a server configuration without adding it to the registry.
///
/// The configuration is validated and the MCP handshake is performed against
/// a throwaway actor. Nothing is registered, nothing is written to disk and
/// no process is left running.
pub async fn test(
    State(state): State<SharedState>,
    Json(request): Json<AddServerRequest>,
) -> Response {
    let name = request.name.trim();
    if name.is_empty() {
        return (
            StatusCode::BAD_REQUEST,
            Json(json!({ "error": "Give the server a name." })),
        )
            .into_response();
    }

    let transport = match build_transport(&request) {
        Ok(transport) => transport,
        Err(message) => {
            return (StatusCode::BAD_REQUEST, Json(json!({ "error": message }))).into_response();
        }
    };

    /* The id is only used in the messages of a failed test. */
    let config = McpServerConfig {
        id: format!("test-{}", slugify(name)),
        name: name.to_string(),
        transport,
        enabled: request.enabled,
        permissions: parse_permissions(&request.permissions),
        network: request.network_policy.build(&request.allowed_origins),
        origin: McpOrigin::UserConfigured,
        reviewed: true,
        read_only_tools: Vec::new(),
    };

    match state.mcp.probe(&config).await {
        Ok(()) => (
            StatusCode::OK,
            Json(json!({
                "ok": true,
                "report": TestConnectionReport {
                    ok: true,
                    state: "connected".to_string(),
                    state_label: "Connected".to_string(),
                    reason: None,
                    detail: None,
                },
            })),
        )
            .into_response(),
        Err(err) => {
            let (state, reason) = classify_start_failure(&err);
            (
                StatusCode::OK,
                Json(json!({
                    "ok": false,
                    "report": TestConnectionReport {
                        ok: false,
                        state: state.id().to_string(),
                        state_label: state.label().to_string(),
                        detail: Some(err.to_string()),
                        reason: Some(reason.to_string()),
                    },
                })),
            )
                .into_response()
        }
    }
}

/// Build the safe policy for a server that was just added.
///
/// A remote server may reach the one host its own URL points at, and nothing
/// else. A local process may not reach the network at all. The private
/// address rule stays on, so a server on a private address is recorded and
/// reported, and it waits until the person allows that address.
///
/// The network and permission choices the client sent are ignored here: the
/// defaults are the app's, not the form's.
pub fn safe_policy(transport: &TransportKind) -> NetworkPolicy {
    match transport {
        TransportKind::Stdio { .. } => NetworkPolicy::Disabled,
        TransportKind::Http { url } | TransportKind::Sse { url } => match endpoint_host(url) {
            Some(host) => NetworkPolicy::AllowList {
                origins: vec![host],
            },
            None => NetworkPolicy::Disabled,
        },
    }
}

/// Add a local or cloud MCP server.
pub async fn add(
    State(state): State<SharedState>,
    Json(request): Json<AddServerRequest>,
) -> Response {
    let name = request.name.trim();
    if name.is_empty() {
        return (
            StatusCode::BAD_REQUEST,
            Json(json!({ "error": "Give the server a name." })),
        )
            .into_response();
    }

    let transport = match build_transport(&request) {
        Ok(transport) => transport,
        Err(message) => {
            return (StatusCode::BAD_REQUEST, Json(json!({ "error": message }))).into_response();
        }
    };

    let mut registry = state.mcp.registry();
    let mut id = slugify(name);
    // Two servers may share a name. The second one gets a suffix rather than
    // silently replacing the first.
    let mut suffix = 2;
    while registry.get(&id).is_some() {
        id = format!("{}-{}", slugify(name), suffix);
        suffix += 1;
    }

    let policy = safe_policy(&transport);
    let config = McpServerConfig {
        id: id.clone(),
        name: name.to_string(),
        transport,
        enabled: request.enabled,
        /* The safe defaults: no shell, no file writes, no network grants.
        Every tool call still goes through the approval gate. */
        permissions: Vec::new(),
        network: policy,
        // The user typed this in, so they have reviewed it.
        origin: McpOrigin::UserConfigured,
        reviewed: true,
        read_only_tools: Vec::new(),
    };

    /* Only the transport is checked here. A server the network policy
    refuses is still recorded: the person can see it, read the reason and
    allow that address from its details. */
    if let Err(err) = config.validate_transport() {
        return (
            StatusCode::BAD_REQUEST,
            Json(json!({ "error": format!("This server was refused: {err}") })),
        )
            .into_response();
    }

    registry.add(config);
    let path = state.paths.mcp_servers_file();
    if let Err(err) = registry.save(&path) {
        return (
            StatusCode::INTERNAL_SERVER_ERROR,
            Json(json!({ "error": format!("Could not save the server list: {err}") })),
        )
            .into_response();
    }

    state.mcp.set_registry(registry);
    if let Err(err) = state.mcp.reconcile().await {
        tracing::warn!(target: "xeloxy::ui", "MCP reconcile failed: {err}");
    }

    (
        StatusCode::CREATED,
        Json(json!({ "ok": true, "id": id, "message": format!("{name} was added.") })),
    )
        .into_response()
}

/// What the person asks for when they allow one address.
#[derive(Debug, Deserialize)]
pub struct AllowAddressRequest {
    /// The server whose address is allowed.
    pub id: String,
}

/// Allow one private address for one server.
///
/// The private address rule is on by default, and a server on a private
/// address waits for this. The change is explicit, it names the one address
/// it applies to, and it never touches another server.
pub async fn allow_address(
    State(state): State<SharedState>,
    Json(request): Json<AllowAddressRequest>,
) -> Response {
    let mut registry = state.mcp.registry();
    let Some(mut existing) = registry.get(&request.id).cloned() else {
        return (
            StatusCode::NOT_FOUND,
            Json(json!({ "error": format!("No MCP server named `{}`.", request.id) })),
        )
            .into_response();
    };

    let Some(url) = existing.endpoint().map(|url| url.to_string()) else {
        return (
            StatusCode::BAD_REQUEST,
            Json(json!({ "error": "A local server has no address to allow." })),
        )
            .into_response();
    };
    let Some(host) = endpoint_host(&url) else {
        return (
            StatusCode::BAD_REQUEST,
            Json(json!({ "error": "That server has no address to allow." })),
        )
            .into_response();
    };

    /* The one host the server's own URL points at, and nothing else. */
    existing.network = NetworkPolicy::AllowPrivate {
        origins: vec![host.clone()],
    };

    if let Err(err) = existing.validate() {
        return (
            StatusCode::BAD_REQUEST,
            Json(json!({ "error": format!("This server was refused: {err}") })),
        )
            .into_response();
    }

    registry.add(existing);
    let path = state.paths.mcp_servers_file();
    if let Err(err) = registry.save(&path) {
        return (
            StatusCode::INTERNAL_SERVER_ERROR,
            Json(json!({ "error": format!("Could not save the server list: {err}") })),
        )
            .into_response();
    }

    state.mcp.set_registry(registry);
    if let Err(err) = state.mcp.reconcile().await {
        tracing::warn!(target: "xeloxy::ui", "MCP reconcile failed: {err}");
    }

    (
        StatusCode::OK,
        Json(json!({
            "ok": true,
            "message": format!("{host} is allowed for this server."),
        })),
    )
        .into_response()
}

/// The vault entry that holds the access token of one server.
pub fn token_name(server_id: &str) -> String {
    format!("mcp/{server_id}/access_token")
}

/// A short hint of a secret, so the person can tell two apart without the
/// secret ever leaving the vault.
pub fn masked_hint(secret: &str) -> String {
    let tail: String = secret.chars().rev().take(4).collect();
    if tail.is_empty() {
        "set".to_string()
    } else {
        format!("••••{}", tail.chars().rev().collect::<String>())
    }
}

/// What the person sends to give a server a credential.
#[derive(Debug, Deserialize)]
pub struct ServerCredentialRequest {
    /// The server the credential belongs to.
    pub id: String,
    /// The access token. It is written to the vault and never to the
    /// registry file, a chat or a project file.
    pub access_token: String,
}

#[derive(Debug, Deserialize)]
pub struct OAuthClientRequest {
    pub id: String,
    #[serde(default)]
    pub client_id: String,
    #[serde(default)]
    pub client_secret: String,
}

/// Store a server's own OAuth client credentials in the vault.
///
/// XELOXY registers itself dynamically with servers that support it. A
/// server that issues its own client id and secret can have them stored
/// here; the values never reach the registry file or the interface.
pub async fn set_oauth_client(
    State(state): State<SharedState>,
    Json(request): Json<OAuthClientRequest>,
) -> Response {
    let registry = state.mcp.registry();
    if registry.get(&request.id).is_none() {
        return (
            StatusCode::NOT_FOUND,
            Json(json!({ "error": format!("No MCP server named `{}`.", request.id) })),
        )
            .into_response();
    }
    let client_id = request.client_id.trim();
    let secret = request.client_secret.trim();
    if client_id.is_empty() && secret.is_empty() {
        return (
            StatusCode::BAD_REQUEST,
            Json(json!({ "error": "Give a client id or a client secret." })),
        )
            .into_response();
    }
    if !client_id.is_empty() {
        let name = format!("mcp-oauth-client-id:{}", request.id);
        if let Err(err) = state.vault.store(
            &name,
            client_id,
            xeloxy_security::CredentialKind::OAuthToken,
        ) {
            return (
                StatusCode::INTERNAL_SERVER_ERROR,
                Json(json!({ "error": format!("The client id could not be stored: {err}") })),
            )
                .into_response();
        }
    }
    if !secret.is_empty() {
        let name = format!("mcp-oauth-client-secret:{}", request.id);
        if let Err(err) =
            state
                .vault
                .store(&name, secret, xeloxy_security::CredentialKind::OAuthToken)
        {
            return (
                StatusCode::INTERNAL_SERVER_ERROR,
                Json(json!({ "error": format!("The client secret could not be stored: {err}") })),
            )
                .into_response();
        }
    }
    (StatusCode::OK, Json(json!({ "ok": true }))).into_response()
}

/// Give one server an access token.
///
/// The token is written to the OS vault under the server's own name. The
/// registry file never holds it, and the API only ever reports a masked
/// hint.
pub async fn set_credential(
    State(state): State<SharedState>,
    Json(request): Json<ServerCredentialRequest>,
) -> Response {
    let registry = state.mcp.registry();
    if registry.get(&request.id).is_none() {
        return (
            StatusCode::NOT_FOUND,
            Json(json!({ "error": format!("No MCP server named `{}`.", request.id) })),
        )
            .into_response();
    }

    let token = request.access_token.trim().to_string();
    if token.is_empty() {
        return (
            StatusCode::BAD_REQUEST,
            Json(json!({ "error": "Paste an access token first." })),
        )
            .into_response();
    }

    let name = token_name(&request.id);
    if let Err(err) = state
        .vault
        .store(&name, &token, xeloxy_security::CredentialKind::OAuthToken)
    {
        return (
            StatusCode::INTERNAL_SERVER_ERROR,
            Json(json!({ "error": format!("The token could not be stored: {err}") })),
        )
            .into_response();
    }

    /* The server is asked again, so the new token is used right away. */
    if let Err(err) = state.mcp.reconcile().await {
        tracing::warn!(target: "xeloxy::ui", "MCP reconcile failed: {err}");
    }

    (
        StatusCode::OK,
        Json(json!({
            "ok": true,
            "message": "The token is stored in the vault.",
            "hint": masked_hint(&token),
        })),
    )
        .into_response()
}

/// Remove the access token of one server.
pub async fn clear_credential(
    State(state): State<SharedState>,
    Json(request): Json<ServerCredentialRequest>,
) -> Response {
    let name = token_name(&request.id);
    let removed = state.vault.delete(&name).unwrap_or(false);
    if let Err(err) = state.mcp.reconcile().await {
        tracing::warn!(target: "xeloxy::ui", "MCP reconcile failed: {err}");
    }
    (
        StatusCode::OK,
        Json(json!({
            "ok": true,
            "removed": removed,
            "message": if removed { "The token was removed." } else { "There was no token." },
        })),
    )
        .into_response()
}

/// Change an existing server.
pub async fn update(
    State(state): State<SharedState>,
    Json(request): Json<UpdateServerRequest>,
) -> Response {
    let mut registry = state.mcp.registry();
    let Some(mut existing) = registry.get(&request.id).cloned() else {
        return (
            StatusCode::NOT_FOUND,
            Json(json!({ "error": format!("No MCP server named `{}`.", request.id) })),
        )
            .into_response();
    };

    if let Some(enabled) = request.enabled {
        existing.enabled = enabled;
    }
    if let Some(permissions) = &request.permissions {
        existing.permissions = parse_permissions(permissions);
    }
    // The policy is rebuilt as a whole, because the choice and the origin
    // list belong to the same decision.
    if request.network_policy.is_some() || request.allowed_origins.is_some() {
        let choice = request
            .network_policy
            .unwrap_or_else(|| network_choice_of(&existing.network));
        let origins = request
            .allowed_origins
            .clone()
            .unwrap_or_else(|| existing.network.origins().to_vec());
        existing.network = choice.build(&origins);
    }

    if let Err(err) = existing.validate() {
        return (
            StatusCode::BAD_REQUEST,
            Json(json!({ "error": format!("This server was refused: {err}") })),
        )
            .into_response();
    }

    registry.add(existing);
    let path = state.paths.mcp_servers_file();
    if let Err(err) = registry.save(&path) {
        return (
            StatusCode::INTERNAL_SERVER_ERROR,
            Json(json!({ "error": format!("Could not save the server list: {err}") })),
        )
            .into_response();
    }

    state.mcp.set_registry(registry);
    if let Err(err) = state.mcp.reconcile().await {
        tracing::warn!(target: "xeloxy::ui", "MCP reconcile failed: {err}");
    }

    (
        StatusCode::OK,
        Json(json!({ "ok": true, "message": "The server was updated." })),
    )
        .into_response()
}

/// Remove a server and stop it.
pub async fn remove(
    State(state): State<SharedState>,
    Json(request): Json<RemoveServerRequest>,
) -> Response {
    let mut registry = state.mcp.registry();
    if !registry.remove(&request.id) {
        return (
            StatusCode::NOT_FOUND,
            Json(json!({ "error": format!("No MCP server named `{}`.", request.id) })),
        )
            .into_response();
    }

    let path = state.paths.mcp_servers_file();
    if let Err(err) = registry.save(&path) {
        return (
            StatusCode::INTERNAL_SERVER_ERROR,
            Json(json!({ "error": format!("Could not save the server list: {err}") })),
        )
            .into_response();
    }

    state.mcp.set_registry(registry);
    if let Err(err) = state.mcp.reconcile().await {
        tracing::warn!(target: "xeloxy::ui", "MCP reconcile failed: {err}");
    }

    (
        StatusCode::OK,
        Json(json!({ "ok": true, "message": "The server was removed." })),
    )
        .into_response()
}

/// The permissions a server may ask for, with an explanation for each.
pub async fn permissions() -> Json<Value> {
    let all = [
        McpPermission::Filesystem,
        McpPermission::Shell,
        McpPermission::Network,
        McpPermission::Connector,
    ];
    let policies = [
        NetworkChoice::Disabled,
        NetworkChoice::AllowList,
        NetworkChoice::PublicOnly,
        NetworkChoice::AllowPrivate,
    ];
    Json(json!({
        "permissions": all
            .iter()
            .map(|p| json!({ "id": p.as_str(), "label": p.label() }))
            .collect::<Vec<_>>(),
        "network_policies": policies
            .iter()
            .map(|choice| json!({ "id": choice.id(), "label": choice.label() }))
            .collect::<Vec<_>>(),
    }))
}

/// The registry as it is on disk, used by the tests and by diagnostics.
pub fn registry_from_disk(path: &std::path::Path) -> McpRegistry {
    McpRegistry::load(path).unwrap_or_default()
}

// ---------------------------------------------------------------- sign-in

/// A sign-in that is waiting for the person to finish it.
#[derive(Debug, Clone)]
pub struct PendingSignIn {
    /// The server the sign-in is for.
    pub server_id: String,
    /// The flow itself.
    pub pending: PendingAuthorization,
}

/// The vault entry that holds the refresh token of one server.
pub fn refresh_token_name(server_id: &str) -> String {
    format!("mcp/{server_id}/refresh_token")
}

/// The address the browser comes back to after the person signed in.
///
/// The host comes from the request the app itself received, and it has to be
/// a loopback address: the sign-in never leaves this machine.
fn redirect_uri(headers: &HeaderMap) -> Option<String> {
    let host = headers.get(axum::http::header::HOST)?.to_str().ok()?;
    let authority = host.split(':').next().unwrap_or(host);
    if !matches!(authority, "127.0.0.1" | "localhost" | "[::1]") {
        return None;
    }
    Some(format!("http://{host}/api/mcp/oauth/callback"))
}

/// Start a sign-in for one server.
///
/// The person opens the returned address in their own browser. The app keeps
/// the proof key in memory until the code comes back.
#[derive(Debug, Deserialize)]
pub struct StartOAuthRequest {
    /// Optional scopes to ask for. The server's own metadata is used when
    /// this is empty.
    #[serde(default)]
    pub scope: Option<String>,
}

pub async fn start_oauth(
    State(state): State<SharedState>,
    Path(id): Path<String>,
    headers: HeaderMap,
    Json(request): Json<StartOAuthRequest>,
) -> Response {
    match begin_oauth(&state, &id, &headers, request.scope.as_deref()).await {
        Ok(url) => (
            StatusCode::OK,
            Json(json!({
                "ok": true,
                "authorization_url": url,
                "message": "Open the address to sign in.",
            })),
        )
            .into_response(),
        Err(err) => err.into_response(),
    }
}

/// Why a sign-in could not be started.
///
/// The reason is kept small and turned into a response by the caller, so the
/// error path does not carry a whole response around.
struct SignInError {
    status: StatusCode,
    message: String,
}

impl SignInError {
    fn new(status: StatusCode, message: impl Into<String>) -> Self {
        Self {
            status,
            message: message.into(),
        }
    }

    fn into_response(self) -> Response {
        (self.status, Json(json!({ "error": self.message }))).into_response()
    }
}

/// Begin the sign-in and hand back the address the person has to visit.
///
/// The proof key stays in memory until the code comes back, so a sign-in that
/// is never finished leaves nothing behind.
async fn begin_oauth(
    state: &SharedState,
    id: &str,
    headers: &HeaderMap,
    scope: Option<&str>,
) -> Result<String, SignInError> {
    let registry = state.mcp.registry();
    let Some(config) = registry.get(id).cloned() else {
        return Err(SignInError::new(
            StatusCode::NOT_FOUND,
            format!("No MCP server named `{id}`."),
        ));
    };

    let Some(url) = config.endpoint().map(|url| url.to_string()) else {
        return Err(SignInError::new(
            StatusCode::BAD_REQUEST,
            "A local server has no sign-in.",
        ));
    };

    let Some(redirect) = redirect_uri(headers) else {
        return Err(SignInError::new(
            StatusCode::BAD_REQUEST,
            "The sign-in address is not on this machine.",
        ));
    };

    let client = OAuthClient::new();
    let pending = match client.start(&url, "XELOXY", &redirect, scope).await {
        Ok(pending) => pending,
        Err(err) => {
            return Err(SignInError::new(
                StatusCode::BAD_GATEWAY,
                format!("The sign-in could not be started: {err}"),
            ));
        }
    };

    let authorization_url = pending.authorization_url.clone();
    let state_value = pending.state.clone();
    state.oauth_pending.write().await.insert(
        state_value,
        PendingSignIn {
            server_id: id.to_string(),
            pending,
        },
    );

    Ok(authorization_url)
}

/// Start the sign-in and open it in the person's own browser.
///
/// The address is the one the app just built from the server's own metadata,
/// so this route cannot be used to open an arbitrary page.
pub async fn signin(
    State(state): State<SharedState>,
    Path(id): Path<String>,
    headers: HeaderMap,
) -> Response {
    let url = match begin_oauth(&state, &id, &headers, None).await {
        Ok(url) => url,
        Err(err) => return err.into_response(),
    };

    if let Err(err) = open_in_browser(&url) {
        return (
            StatusCode::BAD_GATEWAY,
            Json(json!({
                "error": format!("The sign-in page could not be opened: {err}"),
                "authorization_url": url,
            })),
        )
            .into_response();
    }

    (
        StatusCode::OK,
        Json(json!({
            "ok": true,
            "authorization_url": url,
            "message": "The sign-in page opened in your browser. Come back here when you are done.",
        })),
    )
        .into_response()
}

/// Hand an address to the browser the person uses.
///
/// The address is passed as its own argument, so nothing in it is read as a
/// command.
fn open_in_browser(url: &str) -> Result<(), String> {
    #[cfg(target_os = "windows")]
    {
        std::process::Command::new("rundll32.exe")
            .arg("url.dll,FileProtocolHandler")
            .arg(url)
            .spawn()
            .map(|_| ())
            .map_err(|err| err.to_string())
    }
    #[cfg(not(target_os = "windows"))]
    {
        let _ = url;
        Err("opening a sign-in page is only done on Windows".to_string())
    }
}

/// The query the authorization server sends back.
#[derive(Debug, Deserialize)]
pub struct OAuthCallbackQuery {
    #[serde(default)]
    pub code: Option<String>,
    #[serde(default)]
    pub state: Option<String>,
    #[serde(default)]
    pub error: Option<String>,
}

/// The browser lands here after the person signed in.
///
/// The code is traded for a token, the token goes to the vault, and the server
/// is asked again with the new credential.
pub async fn oauth_callback(
    State(state): State<SharedState>,
    Query(query): Query<OAuthCallbackQuery>,
) -> Response {
    if let Some(error) = &query.error {
        return oauth_page(
            StatusCode::BAD_REQUEST,
            "The sign-in did not finish",
            &format!("The server said: {error}"),
        );
    }

    let Some(code) = query.code else {
        return oauth_page(
            StatusCode::BAD_REQUEST,
            "The sign-in did not finish",
            "The server did not send a code back.",
        );
    };

    let Some(state_value) = query.state else {
        return oauth_page(
            StatusCode::BAD_REQUEST,
            "The sign-in did not finish",
            "The server did not send the proof of the sign-in back.",
        );
    };

    let pending = state.oauth_pending.write().await.remove(&state_value);

    let Some(pending) = pending else {
        return oauth_page(
            StatusCode::BAD_REQUEST,
            "The sign-in did not finish",
            "This sign-in is not one this app started. Start it again from the server list.",
        );
    };

    let client = OAuthClient::new();
    let tokens = match client.exchange(&pending.pending, &code).await {
        Ok(tokens) => tokens,
        Err(err) => {
            return oauth_page(
                StatusCode::BAD_GATEWAY,
                "The sign-in did not finish",
                &format!("The code could not be traded for a token: {err}"),
            );
        }
    };

    let name = token_name(&pending.server_id);
    if let Err(err) = state.vault.store(
        &name,
        &tokens.access_token,
        xeloxy_security::CredentialKind::OAuthToken,
    ) {
        return oauth_page(
            StatusCode::INTERNAL_SERVER_ERROR,
            "The sign-in did not finish",
            &format!("The token could not be stored: {err}"),
        );
    }

    if let Some(refresh) = &tokens.refresh_token {
        let _ = state.vault.store(
            &refresh_token_name(&pending.server_id),
            refresh,
            xeloxy_security::CredentialKind::OAuthToken,
        );
    }

    /* The server is asked again, so the new token is used right away. The
    server is already running, so it has to be replaced rather than left
    alone: a plain reconcile leaves a running server where it is. */
    match state.mcp.restart_now(&pending.server_id).await {
        Ok(()) => oauth_page(
            StatusCode::OK,
            "You are signed in",
            "The token is stored in the protected vault on this device, and the server is connected. You can close this tab and go back to XELOXY.",
        ),
        Err(err) => {
            /* The sign-in itself worked: the token is in the vault. The
               server is a separate matter, and the app shows its state in
               the Tools list, where it can be tried again. */
            tracing::warn!(
                target: "xeloxy::ui",
                "MCP server `{}` did not come back after the sign-in: {err}",
                pending.server_id
            );
            oauth_page(
                StatusCode::OK,
                "You are signed in",
                &format!(
                    "The token is stored in the protected vault on this device, but the server did not come back: {err}. XELOXY shows its state in the Tools list, where you can try again."
                ),
            )
        }
    }
}

/// The small page the browser shows after a sign-in.
fn oauth_page(status: StatusCode, title: &str, message: &str) -> Response {
    let body = format!(
        "<!doctype html><html><head><meta charset=\"utf-8\"><title>{title}</title>\
         <style>body{{font-family:system-ui,sans-serif;margin:4rem auto;max-width:34rem;line-height:1.5}}\
         h1{{font-size:1.4rem}}p{{color:#444}}</style></head>\
         <body><h1>{title}</h1><p>{message}</p></body></html>"
    );
    (
        status,
        [(axum::http::header::CONTENT_TYPE, "text/html; charset=utf-8")],
        body,
    )
        .into_response()
}

#[cfg(test)]
mod oauth_tests {
    use super::*;
    use crate::state::AppState;
    use axum::extract::Form;
    use axum::routing::{get, post};
    use axum::Router;
    use std::collections::HashMap;
    use std::sync::{Arc, Mutex};
    use xeloxy_core::XeloxyPaths;
    use xeloxy_security::CredentialVault;

    /// A fake authorization server.
    #[derive(Clone)]
    struct FakeState {
        base: String,
        token_requests: Arc<Mutex<Vec<HashMap<String, String>>>>,
    }

    async fn protected_resource(State(state): State<FakeState>) -> Json<Value> {
        Json(json!({ "authorization_servers": [state.base] }))
    }

    async fn authorization_server(State(state): State<FakeState>) -> Json<Value> {
        Json(json!({
            "issuer": state.base,
            "authorization_endpoint": format!("{}/authorize", state.base),
            "token_endpoint": format!("{}/token", state.base),
            "registration_endpoint": format!("{}/register", state.base),
            "code_challenge_methods_supported": ["S256"],
        }))
    }

    async fn register() -> Json<Value> {
        Json(json!({ "client_id": "test-client" }))
    }

    async fn token(
        State(state): State<FakeState>,
        Form(form): Form<HashMap<String, String>>,
    ) -> Json<Value> {
        state
            .token_requests
            .lock()
            .expect("the lock")
            .push(form.clone());
        Json(json!({
            "access_token": "test-access-token",
            "refresh_token": "test-refresh-token",
            "token_type": "Bearer",
            "expires_in": 3600,
        }))
    }

    async fn start_fake_server() -> (String, Arc<Mutex<Vec<HashMap<String, String>>>>) {
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0")
            .await
            .expect("the fake server binds");
        let address = listener.local_addr().expect("the address");
        let base = format!("http://{address}");
        let token_requests = Arc::new(Mutex::new(Vec::new()));
        let state = FakeState {
            base: base.clone(),
            token_requests: token_requests.clone(),
        };
        let app = Router::new()
            .route(
                "/.well-known/oauth-protected-resource",
                get(protected_resource),
            )
            .route(
                "/.well-known/oauth-authorization-server",
                get(authorization_server),
            )
            .route("/register", post(register))
            .route("/token", post(token))
            .with_state(state);
        tokio::spawn(async move {
            let _ = axum::serve(listener, app).await;
        });
        (base, token_requests)
    }

    /// A state with a throwaway profile and a vault only this test uses.
    async fn test_state(dir: &std::path::Path) -> SharedState {
        let prefix = format!("XELOXY-test-{}/", uuid::Uuid::new_v4());
        let vault = CredentialVault::with_prefix_and_index_dir(prefix, dir.join("vault-index"));
        let paths = XeloxyPaths::new(dir.join("profile"));
        Arc::new(
            AppState::bootstrap_with_vault(paths, vault)
                .await
                .expect("the state starts"),
        )
    }

    #[tokio::test]
    async fn a_sign_in_stores_the_token_in_the_vault() {
        let _guard = xeloxy_security::test_support::vault_guard();
        let dir = tempfile::tempdir().expect("a temporary directory");
        let state = test_state(dir.path()).await;
        let (base, requests) = start_fake_server().await;

        let mut registry = state.mcp.registry();
        registry.add(McpServerConfig {
            id: "cloud".to_string(),
            name: "Cloud".to_string(),
            transport: TransportKind::Http {
                url: format!("{base}/mcp"),
            },
            enabled: true,
            permissions: Vec::new(),
            network: NetworkPolicy::PublicOnly,
            origin: McpOrigin::UserConfigured,
            reviewed: true,
            read_only_tools: Vec::new(),
        });
        state.mcp.set_registry(registry);

        let mut headers = HeaderMap::new();
        headers.insert(
            axum::http::header::HOST,
            "127.0.0.1:9999".parse().expect("the host"),
        );

        let response = start_oauth(
            State(state.clone()),
            Path("cloud".to_string()),
            headers,
            Json(StartOAuthRequest { scope: None }),
        )
        .await;
        assert_eq!(response.status(), StatusCode::OK);

        let body = response_body(response).await;
        let authorization_url = body["authorization_url"]
            .as_str()
            .expect("the sign-in address")
            .to_string();
        assert!(authorization_url.contains("code_challenge_method=S256"));

        /* The proof key of the flow comes back with the code. */
        let state_value = state
            .oauth_pending
            .read()
            .await
            .keys()
            .next()
            .cloned()
            .expect("the sign-in is waiting");

        let response = oauth_callback(
            State(state.clone()),
            Query(OAuthCallbackQuery {
                code: Some("the-code".to_string()),
                state: Some(state_value),
                error: None,
            }),
        )
        .await;
        assert_eq!(response.status(), StatusCode::OK);

        let stored = state
            .vault
            .load(&token_name("cloud"))
            .expect("the token is in the vault");
        assert_eq!(stored.into_value(), "test-access-token");

        let sent = requests.lock().expect("the lock").clone();
        assert_eq!(sent.len(), 1);
        assert_eq!(sent[0].get("code").map(String::as_str), Some("the-code"));
    }

    #[tokio::test]
    async fn a_callback_without_a_known_proof_is_refused() {
        let dir = tempfile::tempdir().expect("a temporary directory");
        let state = test_state(dir.path()).await;

        let response = oauth_callback(
            State(state.clone()),
            Query(OAuthCallbackQuery {
                code: Some("the-code".to_string()),
                state: Some("not-a-known-sign-in".to_string()),
                error: None,
            }),
        )
        .await;
        assert_eq!(response.status(), StatusCode::BAD_REQUEST);
    }

    #[tokio::test]
    async fn a_sign_in_that_is_not_on_this_machine_is_refused() {
        let dir = tempfile::tempdir().expect("a temporary directory");
        let state = test_state(dir.path()).await;

        let mut registry = state.mcp.registry();
        registry.add(McpServerConfig {
            id: "cloud".to_string(),
            name: "Cloud".to_string(),
            transport: TransportKind::Http {
                url: "https://example.test/mcp".to_string(),
            },
            enabled: true,
            permissions: Vec::new(),
            network: NetworkPolicy::PublicOnly,
            origin: McpOrigin::UserConfigured,
            reviewed: true,
            read_only_tools: Vec::new(),
        });
        state.mcp.set_registry(registry);

        let mut headers = HeaderMap::new();
        headers.insert(
            axum::http::header::HOST,
            "example.test".parse().expect("the host"),
        );

        let response = start_oauth(
            State(state.clone()),
            Path("cloud".to_string()),
            headers,
            Json(StartOAuthRequest { scope: None }),
        )
        .await;
        assert_eq!(response.status(), StatusCode::BAD_REQUEST);
    }

    /// Read the JSON body of a response.
    async fn response_body(response: Response) -> Value {
        let bytes = axum::body::to_bytes(response.into_body(), 64 * 1024)
            .await
            .expect("the body");
        serde_json::from_slice(&bytes).expect("the body is JSON")
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_name_becomes_a_safe_id() {
        assert_eq!(slugify("My Server"), "my-server");
        assert_eq!(slugify("  Files  "), "files");
        assert_eq!(slugify("!!!"), "mcp-server");
        assert_eq!(slugify("a/b\\c"), "a-b-c");
    }

    #[test]
    fn a_local_server_needs_a_command() {
        let request = AddServerRequest {
            name: "Local".to_string(),
            transport: TransportChoice::Stdio,
            command: "  ".to_string(),
            args: Vec::new(),
            url: String::new(),
            permissions: Vec::new(),
            network_policy: NetworkChoice::Disabled,
            allowed_origins: Vec::new(),
            enabled: true,
        };
        let error = build_transport(&request).unwrap_err();
        assert!(error.contains("command"));
    }

    #[test]
    fn a_cloud_server_needs_an_http_url() {
        let request = AddServerRequest {
            name: "Cloud".to_string(),
            transport: TransportChoice::Http,
            command: String::new(),
            args: Vec::new(),
            url: "ftp://example.test".to_string(),
            permissions: Vec::new(),
            network_policy: NetworkChoice::PublicOnly,
            allowed_origins: Vec::new(),
            enabled: true,
        };
        let error = build_transport(&request).unwrap_err();
        assert!(error.contains("http://"));
    }

    #[test]
    fn a_local_server_carries_its_command_and_arguments() {
        let request = AddServerRequest {
            name: "Local".to_string(),
            transport: TransportChoice::Stdio,
            command: "npx".to_string(),
            args: vec!["-y".to_string(), "server".to_string()],
            url: String::new(),
            permissions: Vec::new(),
            network_policy: NetworkChoice::Disabled,
            allowed_origins: Vec::new(),
            enabled: true,
        };
        let transport = build_transport(&request).unwrap();
        match transport {
            TransportKind::Stdio { command, args, .. } => {
                assert_eq!(command, "npx");
                assert_eq!(args, vec!["-y".to_string(), "server".to_string()]);
            }
            other => panic!("expected stdio, got {other:?}"),
        }
    }

    #[test]
    fn the_network_is_off_until_the_user_asks_for_it() {
        let policy = NetworkChoice::default().build(&[]);
        assert_eq!(policy, NetworkPolicy::Disabled);
        assert!(!policy.allows_network());
    }

    #[test]
    fn an_allow_list_keeps_the_origins_the_user_typed() {
        let origins = vec!["api.example.com".to_string()];
        let policy = NetworkChoice::AllowList.build(&origins);
        assert_eq!(policy.origins(), origins.as_slice());
        assert!(!policy.allows_private());
    }

    #[test]
    fn only_the_allow_private_choice_reaches_a_private_address() {
        let policy = NetworkChoice::AllowPrivate.build(&[]);
        assert!(policy.allows_private());
        assert!(policy.allows_network());
    }

    #[test]
    fn unknown_permission_names_are_dropped_rather_than_guessed() {
        let parsed = parse_permissions(&[
            "filesystem".to_string(),
            "not_a_permission".to_string(),
            "shell".to_string(),
        ]);
        let names: Vec<&str> = parsed.iter().map(|p| p.as_str()).collect();
        assert!(names.contains(&"filesystem"));
        assert!(names.contains(&"shell"));
        assert_eq!(names.len(), 2);
    }

    #[test]
    fn a_server_without_a_status_is_not_claimed_to_be_connected() {
        let config = McpServerConfig {
            id: "quiet".to_string(),
            name: "Quiet".to_string(),
            transport: TransportKind::Stdio {
                command: "npx".to_string(),
                args: Vec::new(),
                env: Vec::new(),
            },
            enabled: true,
            permissions: Vec::new(),
            network: NetworkPolicy::Disabled,
            origin: McpOrigin::UserConfigured,
            reviewed: true,
            read_only_tools: Vec::new(),
        };
        let described = describe(&config, &[], None);
        assert_eq!(described["state"], "idle");
        assert_eq!(described["state_label"], "Not started");
        assert!(described["state_detail"].is_null());
        assert!(described["state_reason"].is_null());
    }

    #[test]
    fn a_running_server_is_connected_even_without_a_recorded_status() {
        let config = McpServerConfig {
            id: "live".to_string(),
            name: "Live".to_string(),
            transport: TransportKind::Stdio {
                command: "npx".to_string(),
                args: Vec::new(),
                env: Vec::new(),
            },
            enabled: true,
            permissions: Vec::new(),
            network: NetworkPolicy::Disabled,
            origin: McpOrigin::UserConfigured,
            reviewed: true,
            read_only_tools: Vec::new(),
        };
        let described = describe(&config, &["live".to_string()], None);
        assert_eq!(described["state"], "connected");
    }

    #[test]
    fn a_recorded_status_is_the_one_the_interface_reads() {
        let config = McpServerConfig {
            id: "signed-out".to_string(),
            name: "Signed out".to_string(),
            transport: TransportKind::Http {
                url: "https://example.test/mcp".to_string(),
            },
            enabled: true,
            permissions: Vec::new(),
            network: NetworkPolicy::PublicOnly,
            origin: McpOrigin::UserConfigured,
            reviewed: true,
            read_only_tools: Vec::new(),
        };
        let status = McpServerStatus {
            state: McpServerState::NeedsSignIn,
            reason: Some("the server wants a sign-in".to_string()),
            detail: Some("the server wants a sign-in".to_string()),
        };
        let described = describe(&config, &[], Some(&status));
        assert_eq!(described["state"], "needs_sign_in");
        assert_eq!(described["state_label"], "Needs sign-in");
        assert_eq!(described["state_reason"], "the server wants a sign-in");
        assert_eq!(described["state_detail"], "the server wants a sign-in");
    }
}
