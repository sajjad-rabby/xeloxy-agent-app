//! Connector API.
//!
//! Exposes the two integration paths separately and labels them honestly:
//!
//! * `/api/connectors` lists every connector with its `kind`
//!   (`native_oauth` or `mcp_server`), its permissions, its health and its
//!   permission status.
//! * `/api/connectors/slack/*` drives the native Slack installation flow.
//!
//! No handler ever returns a token. The UI only ever sees workspace names,
//! scope identifiers and timestamps.

use axum::extract::State;
use axum::http::StatusCode;
use axum::response::{IntoResponse, Response};
use axum::Json;
use serde::Deserialize;
use serde_json::{json, Value};
use xeloxy_connectors::slack::api::SlackClient;
use xeloxy_connectors::slack::oauth::SlackOAuthConfig;
use xeloxy_connectors::slack::scopes;
use xeloxy_connectors::slack::store::{SlackAppConfig, SlackToken, SlackTokenStore};
use xeloxy_connectors::slack::{SlackConnector, SlackError, SlackOperation, SlackPolicy};
use xeloxy_connectors::{Connector, ConnectorHealth, ConnectorKind, ConnectorStatus};

use crate::state::SharedState;

/// The Slack token store used by the UI.
pub fn slack_store() -> SlackTokenStore {
    SlackTokenStore::new()
}

/// List every connector, native and MCP, with an honest label.
pub async fn list(State(state): State<SharedState>) -> Json<Value> {
    let store = slack_store();
    let mut connectors: Vec<ConnectorStatus> = Vec::new();

    // Native OAuth connectors.
    for workspace_id in store.connected_workspaces() {
        let Ok(token) = store.load(&workspace_id) else {
            continue;
        };
        let connector = SlackConnector::new(
            SlackClient::new("https://slack.com/api", token.access_token.clone()),
            token,
            SlackPolicy::for_connected_workspace(),
        );
        connectors.push(connector.status());
    }

    // MCP servers. These are *not* native connectors and are labelled as such.
    let registry = state.mcp.registry();
    for server in registry.servers() {
        let rejected = server.validate().err();
        connectors.push(ConnectorStatus {
            id: format!("mcp:{}", server.id),
            name: server.name.clone(),
            kind: ConnectorKind::McpServer,
            connected: server.enabled && rejected.is_none(),
            health: if !server.enabled {
                ConnectorHealth::Disconnected
            } else if rejected.is_some() {
                ConnectorHealth::Unhealthy
            } else {
                ConnectorHealth::Healthy
            },
            scopes: Vec::new(),
            workspace: None,
            last_sync: None,
            permission_status: if server.permissions.is_empty() {
                xeloxy_connectors::PermissionStatus::Allowed
            } else {
                xeloxy_connectors::PermissionStatus::NeedsApproval
            },
            detail: rejected.map(|err| err.to_string()).or_else(|| {
                Some(format!(
                    "{} · {}",
                    server.origin.label(),
                    server
                        .permissions
                        .iter()
                        .map(|p| p.label())
                        .collect::<Vec<_>>()
                        .join(", ")
                ))
            }),
        });
    }

    Json(json!({
        "connectors": connectors,
        "kinds": {
            "native_oauth": ConnectorKind::NativeOAuth.label(),
            "mcp_server": ConnectorKind::McpServer.label(),
        },
    }))
}

/// The Slack scope catalogue, for the consent screen.
pub async fn slack_scopes(State(_state): State<SharedState>) -> Json<Value> {
    let store = slack_store();
    let granted = store
        .connected_workspaces()
        .first()
        .and_then(|id| store.load(id).ok())
        .map(|token| token.scopes)
        .unwrap_or_default();

    Json(json!({
        "scopes": scopes::describe_granted(&granted),
        "minimum": scopes::minimum_scopes(),
        "write": scopes::write_scopes(),
        "app_configured": store.has_app(),
    }))
}

#[derive(Debug, Deserialize)]
pub struct SlackAppRequest {
    pub client_id: String,
    pub client_secret: String,
    pub redirect_uri: String,
}

/// Store the Slack application credentials in the OS vault.
pub async fn slack_configure(
    State(_state): State<SharedState>,
    Json(request): Json<SlackAppRequest>,
) -> Response {
    let store = slack_store();
    let config = SlackAppConfig {
        client_id: request.client_id,
        client_secret: request.client_secret,
        redirect_uri: request.redirect_uri,
    };
    match store.save_app(&config) {
        Ok(()) => (
            StatusCode::OK,
            Json(json!({ "ok": true, "app_configured": true })),
        )
            .into_response(),
        Err(err) => (
            StatusCode::INTERNAL_SERVER_ERROR,
            Json(json!({ "ok": false, "error": err.to_string() })),
        )
            .into_response(),
    }
}

#[derive(Debug, Deserialize)]
pub struct SlackAuthorizeRequest {
    /// Extra scopes to request on top of the minimum set.
    #[serde(default)]
    pub extra_scopes: Vec<String>,
}

/// A Slack sign-in that is waiting for the person to finish it.
#[derive(Debug, Clone)]
pub struct PendingSlackSignIn {
    /// The proof key of the flow. The callback has to send it back.
    pub state: String,
    /// When the sign-in was started.
    pub started_at: std::time::Instant,
}

/// How long a Slack sign-in may wait for the person before it is forgotten.
pub const SLACK_SIGN_IN_TTL: std::time::Duration = std::time::Duration::from_secs(15 * 60);

/// Build the Slack authorisation URL and the scope explanations.
pub async fn slack_authorize(
    State(state): State<SharedState>,
    Json(request): Json<SlackAuthorizeRequest>,
) -> Response {
    let store = slack_store();
    let Ok(app) = store.load_app() else {
        return (
            StatusCode::PRECONDITION_FAILED,
            Json(json!({
                "ok": false,
                "error": "the Slack application is not configured yet",
            })),
        )
            .into_response();
    };

    let mut requested = scopes::minimum_scopes()
        .into_iter()
        .map(str::to_string)
        .collect::<Vec<String>>();
    for scope in request.extra_scopes {
        if scopes::scope_info(&scope).is_some() && !requested.contains(&scope) {
            requested.push(scope);
        }
    }

    let config = SlackOAuthConfig::new(&app.client_id, &app.client_secret, &app.redirect_uri);
    let proof = uuid::Uuid::new_v4().to_string();
    let url = config.authorize_url(&requested, &proof);

    /* The proof key stays in memory until the code comes back, so a sign-in
    that is never finished leaves nothing behind. */
    *state.slack_pending.write().await = Some(PendingSlackSignIn {
        state: proof.clone(),
        started_at: std::time::Instant::now(),
    });

    (
        StatusCode::OK,
        Json(json!({
            "ok": true,
            "authorize_url": url,
            "state": proof,
            "requested_scopes": scopes::describe_requested(&requested),
        })),
    )
        .into_response()
}

#[derive(Debug, Deserialize)]
pub struct SlackCallbackRequest {
    pub code: String,
    /// The proof key of the sign-in. It has to match the one the app made.
    #[serde(default)]
    pub state: String,
}

/// Complete the installation: exchange the code, store the token in the vault.
pub async fn slack_callback(
    State(state): State<SharedState>,
    Json(request): Json<SlackCallbackRequest>,
) -> Response {
    /* The proof key has to match the sign-in this app started. A code that
    comes with another key is not one this app asked for. */
    {
        let mut pending = state.slack_pending.write().await;
        let Some(expected) = pending.as_ref() else {
            return (
                StatusCode::BAD_REQUEST,
                Json(json!({
                    "ok": false,
                    "error": "there is no Slack sign-in waiting to be finished",
                })),
            )
                .into_response();
        };
        if expected.started_at.elapsed() > SLACK_SIGN_IN_TTL {
            *pending = None;
            return (
                StatusCode::BAD_REQUEST,
                Json(json!({
                    "ok": false,
                    "error": "the Slack sign-in took too long. Start it again.",
                })),
            )
                .into_response();
        }
        if request.state.trim() != expected.state {
            *pending = None;
            return (
                StatusCode::BAD_REQUEST,
                Json(json!({
                    "ok": false,
                    "error": "the proof of the sign-in did not match. Start it again.",
                })),
            )
                .into_response();
        }
        *pending = None;
    }

    let store = slack_store();
    let Ok(app) = store.load_app() else {
        return (
            StatusCode::PRECONDITION_FAILED,
            Json(json!({ "ok": false, "error": "the Slack application is not configured yet" })),
        )
            .into_response();
    };

    let config = SlackOAuthConfig::new(&app.client_id, &app.client_secret, &app.redirect_uri);
    let response = match config.exchange_code(&request.code).await {
        Ok(response) => response,
        Err(err) => {
            return (
                StatusCode::BAD_GATEWAY,
                Json(json!({ "ok": false, "error": err.to_string() })),
            )
                .into_response()
        }
    };

    let Some(access_token) = response.access_token.clone() else {
        return (
            StatusCode::BAD_GATEWAY,
            Json(json!({ "ok": false, "error": "slack did not return an access token" })),
        )
            .into_response();
    };

    let granted = scopes::parse_scope_string(response.scope.as_deref().unwrap_or_default());
    let missing = scopes::missing_required(&granted);
    if !missing.is_empty() {
        return (
            StatusCode::BAD_REQUEST,
            Json(json!({
                "ok": false,
                "error": format!("slack did not grant the required scopes: {}", missing.join(", ")),
                "missing": missing,
            })),
        )
            .into_response();
    }

    let token = SlackToken {
        access_token,
        refresh_token: None,
        token_type: response.token_type.clone().unwrap_or_else(|| "bot".into()),
        scopes: granted,
        workspace_id: response
            .team
            .as_ref()
            .map(|t| t.id.clone())
            .unwrap_or_else(|| "unknown".into()),
        workspace_name: response
            .team
            .as_ref()
            .map(|t| t.name.clone())
            .unwrap_or_else(|| "Slack workspace".into()),
        app_id: response.app_id.clone(),
        bot_user_id: response.bot_user_id.clone(),
        authed_user_id: response.authed_user.as_ref().map(|u| u.id.clone()),
        connected_at: chrono::Utc::now(),
        last_sync: None,
    };

    if let Err(err) = store.save(&token) {
        return (
            StatusCode::INTERNAL_SERVER_ERROR,
            Json(json!({ "ok": false, "error": err.to_string() })),
        )
            .into_response();
    }

    state.bus.publish(xeloxy_core::AppEvent::Status {
        message: format!("Slack connected to {}", token.workspace_name),
    });

    (
        StatusCode::OK,
        Json(json!({
            "ok": true,
            "workspace": token.workspace_name,
            "workspace_id": token.workspace_id,
            "scopes": token.scopes,
        })),
    )
        .into_response()
}

#[derive(Debug, Deserialize)]
pub struct SlackWorkspaceRequest {
    #[serde(default)]
    pub workspace_id: Option<String>,
}

/// Disconnect a workspace: revoke the token at Slack, then delete it locally.
pub async fn slack_disconnect(
    State(state): State<SharedState>,
    Json(request): Json<SlackWorkspaceRequest>,
) -> Response {
    let store = slack_store();
    let workspace_id = match request.workspace_id {
        Some(id) => id,
        None => match store.connected_workspaces().first().cloned() {
            Some(id) => id,
            None => {
                return (
                    StatusCode::NOT_FOUND,
                    Json(json!({ "ok": false, "error": "no Slack workspace is connected" })),
                )
                    .into_response()
            }
        },
    };

    let Ok(token) = store.load(&workspace_id) else {
        return (
            StatusCode::NOT_FOUND,
            Json(json!({ "ok": false, "error": "no such Slack workspace" })),
        )
            .into_response();
    };

    // Revoke at Slack first, so a local delete never leaves a live token
    // behind on the service side.
    let mut revoked = true;
    if let Ok(app) = store.load_app() {
        let config = SlackOAuthConfig::new(&app.client_id, &app.client_secret, &app.redirect_uri);
        if let Err(err) = config.revoke(&token.access_token).await {
            revoked = false;
            tracing::warn!(target: "xeloxy::connectors", "slack revoke failed: {err}");
        }
    }

    let removed = store.delete(&workspace_id).unwrap_or(false);

    state.bus.publish(xeloxy_core::AppEvent::Status {
        message: format!("Slack disconnected from {}", token.workspace_name),
    });

    (
        StatusCode::OK,
        Json(json!({
            "ok": true,
            "revoked_at_slack": revoked,
            "removed_locally": removed,
        })),
    )
        .into_response()
}

/// Build a connector for a connected workspace.
fn connector_for(store: &SlackTokenStore, workspace_id: Option<&str>) -> Option<SlackConnector> {
    let id = match workspace_id {
        Some(id) => id.to_string(),
        None => store.connected_workspaces().first().cloned()?,
    };
    let token = store.load(&id).ok()?;
    Some(SlackConnector::new(
        SlackClient::new("https://slack.com/api", token.access_token.clone()),
        token,
        SlackPolicy::for_connected_workspace(),
    ))
}

/// List the channels of the connected workspace.
pub async fn slack_channels(State(_state): State<SharedState>) -> Response {
    let store = slack_store();
    let Some(connector) = connector_for(&store, None) else {
        return (
            StatusCode::NOT_FOUND,
            Json(json!({ "ok": false, "error": "no Slack workspace is connected" })),
        )
            .into_response();
    };

    match connector.list_channels(100).await {
        Ok(channels) => (
            StatusCode::OK,
            Json(json!({ "ok": true, "channels": channels })),
        )
            .into_response(),
        Err(err) => (
            StatusCode::BAD_GATEWAY,
            Json(json!({ "ok": false, "error": err.to_string() })),
        )
            .into_response(),
    }
}

#[derive(Debug, Deserialize)]
pub struct SlackMessageRequest {
    pub channel: String,
    pub text: String,
    #[serde(default)]
    pub thread_ts: Option<String>,
    /// The user approved this specific send.
    #[serde(default)]
    pub approved: bool,
}

/// Post a message. The request must carry an explicit approval.
pub async fn slack_message(
    State(state): State<SharedState>,
    Json(request): Json<SlackMessageRequest>,
) -> Response {
    let store = slack_store();
    let Some(mut connector) = connector_for(&store, None) else {
        return (
            StatusCode::NOT_FOUND,
            Json(json!({ "ok": false, "error": "no Slack workspace is connected" })),
        )
            .into_response();
    };

    if request.approved {
        connector.policy_mut().approve(SlackOperation::PostMessage);
    }

    state.bus.publish(xeloxy_core::AppEvent::AvatarState {
        state: xeloxy_core::AvatarState::Executing,
    });
    match connector
        .post_message(
            &request.channel,
            &request.text,
            request.thread_ts.as_deref(),
        )
        .await
    {
        Ok(message) => {
            state.bus.publish(xeloxy_core::AppEvent::Status {
                message: format!("Slack message posted to {}", request.channel),
            });
            state.bus.publish(xeloxy_core::AppEvent::AvatarState {
                state: xeloxy_core::AvatarState::Success,
            });
            (
                StatusCode::OK,
                Json(json!({ "ok": true, "message": message })),
            )
                .into_response()
        }
        Err(SlackError::ApprovalRequired { summary, .. }) => {
            state.bus.publish(xeloxy_core::AppEvent::AvatarState {
                state: xeloxy_core::AvatarState::AwaitingApproval,
            });
            (
                StatusCode::FORBIDDEN,
                Json(json!({
                    "ok": false,
                    "error": "this send needs an explicit approval",
                    "needs_approval": true,
                    "summary": summary,
                })),
            )
                .into_response()
        }
        Err(err) => {
            state.bus.publish(xeloxy_core::AppEvent::AvatarState {
                state: xeloxy_core::AvatarState::Error,
            });
            (
                StatusCode::BAD_GATEWAY,
                Json(json!({ "ok": false, "error": err.to_string() })),
            )
                .into_response()
        }
    }
}
