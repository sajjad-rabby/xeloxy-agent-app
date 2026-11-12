//! The engines screen.
//!
//! XELOXY has two engines. OpenCode runs as the supervised sidecar and is
//! updated by XELOXY itself; Rig is built into the application and is
//! updated with the application. This module is what the engines screen
//! reads.
//!
//! The update behaviour is not built yet: the mode is stored, and it is
//! honoured by the simple rule that nothing in the application reaches for
//! an update unless the mode allows it. The screen says so in plain words
//! rather than offering a button that would do nothing.

use axum::extract::State;
use axum::http::StatusCode;
use axum::response::{IntoResponse, Response};
use axum::Json;
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use xeloxy_core::EngineUpdateMode;

use crate::state::SharedState;

/// What the engines screen shows about one engine.
#[derive(Debug, Clone, Serialize)]
pub struct EngineCard {
    /// The engine's own identifier.
    pub id: String,
    /// The name the person reads.
    pub name: String,
    /// The version that is installed.
    pub version: Option<String>,
    /// Where it comes from.
    pub source: String,
    /// What it connects to, in one line.
    pub connects_to: String,
    /// Whether it can serve right now.
    pub status: String,
    /// The note about how it is updated.
    pub update_note: String,
    /// Whether this engine can be rolled back.
    pub rollback_possible: bool,
}

/// The whole engines screen, as one payload.
pub async fn show(State(state): State<SharedState>) -> Json<Value> {
    let status = crate::status_payload(&state).await;
    let engine = status.get("engine").cloned().unwrap_or(Value::Null);
    let ready = status
        .get("app")
        .and_then(|app| app.get("ready"))
        .and_then(Value::as_bool)
        .unwrap_or(false);

    let opencode = EngineCard {
        id: "opencode".to_string(),
        name: "OpenCode".to_string(),
        version: engine
            .get("server_version")
            .and_then(Value::as_str)
            .map(|value| value.to_string()),
        source: "XELOXY-managed copy".to_string(),
        connects_to: "Your connected providers over HTTPS, through the supervised sidecar."
            .to_string(),
        status: if ready { "Running" } else { "Not running" }.to_string(),
        update_note:
            "Updated by XELOXY itself, from the project's own release channel. Never from another installation."
                .to_string(),
        rollback_possible: false,
    };

    let rig = EngineCard {
        id: "rig".to_string(),
        name: "Rig".to_string(),
        version: Some(xeloxy_core::VERSION.to_string()),
        source: "Built into XELOXY".to_string(),
        connects_to: "Your connected providers over HTTPS, in this process.".to_string(),
        status: if ready { "Ready" } else { "Not ready" }.to_string(),
        update_note: "Updated with XELOXY releases. It is not a separate program.".to_string(),
        rollback_possible: false,
    };

    let mode = state.config.read().await.engine_update_mode;

    Json(json!({
        "ok": true,
        "engines": [opencode, rig],
        "update": {
            "mode": mode.as_str(),
            "mode_label": mode.label(),
            "may_check": mode.may_check(),
            "last_checked": Value::Null,
            "available_version": Value::Null,
            "previous_versions": Vec::<Value>::new(),
            "note": "The updater itself is built in WP-H. Until then XELOXY never reaches for a version, whatever the mode says.",
        },
    }))
}

/// What the person sends to change the update mode.
#[derive(Debug, Deserialize)]
pub struct UpdateModeRequest {
    /// `off`, `notify` or `install_when_idle`.
    pub mode: String,
}

/// Change the update mode.
pub async fn set_update_mode(
    State(state): State<SharedState>,
    Json(request): Json<UpdateModeRequest>,
) -> Response {
    let Some(mode) = EngineUpdateMode::parse(request.mode.trim()) else {
        return (
            StatusCode::BAD_REQUEST,
            Json(json!({
                "error": format!(
                    "`{}` is not an update mode. Use `off`, `notify` or `install_when_idle`.",
                    request.mode
                ),
            })),
        )
            .into_response();
    };

    {
        let mut config = state.config.write().await;
        config.engine_update_mode = mode;
        if let Err(err) = config.save(&state.paths) {
            tracing::warn!(target: "xeloxy::ui", "the update mode could not be saved: {err}");
            return (
                StatusCode::INTERNAL_SERVER_ERROR,
                Json(json!({ "error": format!("The update mode could not be saved: {err}") })),
            )
                .into_response();
        }
    }

    (
        StatusCode::OK,
        Json(json!({
            "ok": true,
            "mode": mode.as_str(),
            "mode_label": mode.label(),
            "may_check": mode.may_check(),
        })),
    )
        .into_response()
}
