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

use axum::extract::State;
use axum::http::StatusCode;
use axum::response::{IntoResponse, Response};
use axum::Json;
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use xeloxy_mcp::permissions::{McpPermission, NetworkPolicy};
use xeloxy_mcp::registry::{McpOrigin, McpRegistry, McpServerConfig};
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
fn describe(server: &McpServerConfig, running: &[String]) -> Value {
    let rejected = server.validate().err();
    let (command, url) = match &server.transport {
        TransportKind::Stdio { command, args, .. } => {
            (Some(json!({ "command": command, "args": args })), None)
        }
        TransportKind::Http { url } | TransportKind::Sse { url } => (None, Some(url.clone())),
    };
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
    let servers: Vec<Value> = registry
        .servers()
        .iter()
        .map(|s| describe(s, &running))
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

    let config = McpServerConfig {
        id: id.clone(),
        name: name.to_string(),
        transport,
        enabled: request.enabled,
        permissions: parse_permissions(&request.permissions),
        network: request.network_policy.build(&request.allowed_origins),
        // The user typed this in, so they have reviewed it.
        origin: McpOrigin::UserConfigured,
        reviewed: true,
        read_only_tools: Vec::new(),
    };

    if let Err(err) = config.validate() {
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
}
