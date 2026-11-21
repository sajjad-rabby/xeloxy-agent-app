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
        source: opencode_source(engine.get("binary").and_then(Value::as_str)),
        connects_to: "Your connected providers over HTTPS, through the supervised sidecar."
            .to_string(),
        status: if ready { "Running" } else { "Not running" }.to_string(),
        update_note: opencode_update_note(engine.get("binary").and_then(Value::as_str)),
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
        "app_version": xeloxy_core::VERSION,
        "engines": [opencode, rig],
        "update": {
            "mode": mode.as_str(),
            "mode_label": mode.label(),
            "may_check": mode.may_check(),
            "last_checked": Value::Null,
            "available_version": Value::Null,
            "previous_versions": Vec::<Value>::new(),
            "note": "The updater is built with the installer. Until then XELOXY never reaches for a version, whatever the mode says.",
        },
    }))
}

/// Where the sidecar binary comes from, in the person's words.
///
/// The binary is not always XELOXY's own copy. Until WP-H ships one, the
/// sidecar is the binary the OpenWork app installed, and the screen says so
/// rather than claiming a copy XELOXY does not have.
fn opencode_source(binary: Option<&str>) -> String {
    match binary {
        Some(path) if is_xeloxy_copy(path) => "XELOXY-managed copy".to_string(),
        Some(_) => "The sidecar binary the OpenWork app installed".to_string(),
        None => "The sidecar binary, not yet reported".to_string(),
    }
}

/// How the sidecar is updated, in the person's words.
fn opencode_update_note(binary: Option<&str>) -> String {
    match binary {
        Some(path) if is_xeloxy_copy(path) => {
            "Updated by XELOXY itself, from the project's own release channel. Never from another installation."
                .to_string()
        }
        Some(_) => {
            "The binary is the one the OpenWork app installed. XELOXY runs it with its own data, configuration and credentials, and ships its own copy with the installer."
                .to_string()
        }
        None => "The updater is built with the installer. Until then XELOXY never reaches for a version, whatever the mode says."
            .to_string(),
    }
}

/// Whether the binary at this path is the copy XELOXY manages.
fn is_xeloxy_copy(path: &str) -> bool {
    let lower = path.to_lowercase();
    lower.contains("xeloxy-rust") || lower.contains("\\xeloxy\\")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_screen_does_not_claim_a_copy_xeloxy_does_not_have() {
        let source = opencode_source(Some(
            r"C:\Users\Sajjad\AppData\Local\Programs\@openworkdesktop\resources\sidecars\opencode.exe",
        ));
        assert!(source.contains("OpenWork"));
        assert!(!source.contains("XELOXY-managed"));
    }

    #[test]
    fn a_copy_under_the_xeloxy_root_is_named_as_xeloxys_own() {
        let source = opencode_source(Some(r"E:\XELOXY-Rust\app\engines\opencode.exe"));
        assert_eq!(source, "XELOXY-managed copy");
    }

    #[test]
    fn the_update_note_names_the_binary_that_is_really_in_use() {
        let note = opencode_update_note(Some(
            r"C:\Users\Sajjad\AppData\Local\Programs\@openworkdesktop\resources\sidecars\opencode.exe",
        ));
        assert!(note.contains("OpenWork"));
        assert!(note.contains("installer"));
    }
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
