//! The hardware consent endpoint.
//!
//! The app asks the person in its own dialog, where the question can say
//! what is about to happen. The desktop shell answers the webview's own
//! permission request, and it answers "yes" only while this gate is open.
//!
//! The camera opens its gate here as well as through the capture session,
//! because the webview asks for the hardware before the capture session
//! exists: the gate has to be open before `getUserMedia` is called, or the
//! shell refuses the request and the camera never opens. The microphone
//! has no session of its own, so it says so here.

use axum::extract::State;
use axum::http::StatusCode;
use axum::response::{IntoResponse, Response};
use axum::Json;
use serde::Deserialize;
use serde_json::json;

use crate::state::SharedState;

/// `GET /api/hardware`
///
/// What the shell would let the webview open right now.
///
/// The gate is the record of the person's answer, so it can be read. The
/// interface reads it to know whether the hardware may be asked for, and
/// the checks read it to prove the gate was open before the hardware was
/// asked for.
pub async fn status(State(state): State<SharedState>) -> Response {
    (
        StatusCode::OK,
        Json(json!({
            "ok": true,
            "camera": state.hardware.camera_allowed(),
            "microphone": state.hardware.microphone_allowed(),
        })),
    )
        .into_response()
}

/// `POST /api/hardware/camera`
///
/// The camera consent, as the person gave it in the app's dialog.
#[derive(Debug, Deserialize)]
pub struct CameraBody {
    /// True when the person said yes.
    pub allowed: bool,
}

/// Open or close the camera gate.
pub async fn camera(State(state): State<SharedState>, Json(body): Json<CameraBody>) -> Response {
    if body.allowed {
        state.hardware.allow_camera();
    } else {
        state.hardware.deny_camera();
    }
    (
        StatusCode::OK,
        Json(json!({
            "ok": true,
            "camera": state.hardware.camera_allowed(),
        })),
    )
        .into_response()
}

/// `POST /api/hardware/microphone`
///
/// The microphone consent, as the person gave it in the app's dialog.
#[derive(Debug, Deserialize)]
pub struct MicrophoneBody {
    /// True when the person said yes.
    pub allowed: bool,
}

/// Open or close the microphone gate.
pub async fn microphone(
    State(state): State<SharedState>,
    Json(body): Json<MicrophoneBody>,
) -> Response {
    if body.allowed {
        state.hardware.allow_microphone();
    } else {
        state.hardware.deny_microphone();
    }
    (
        StatusCode::OK,
        Json(json!({
            "ok": true,
            "microphone": state.hardware.microphone_allowed(),
        })),
    )
        .into_response()
}
