//! Vision API endpoints.
//!
//! Three things live here: the list of usable vision models, the analysis
//! call itself, and the capture session control. Capture is off until the
//! user starts a session and grants permission.

use axum::extract::State;
use axum::http::StatusCode;
use axum::response::{IntoResponse, Response};
use axum::Json;
use serde::Deserialize;
use serde_json::json;
use xeloxy_vision::{
    analyze, routing, CaptureError, CaptureMode, CaptureRequest, CaptureSource, CaptureState,
    FrameDestination, RetentionPolicy,
};

use crate::state::SharedState;

/// `GET /api/vision/models`
///
/// Lists the models that can actually take an image, and why the others were
/// left out.
pub async fn models(State(state): State<SharedState>) -> Response {
    let router = state.router.read().await;
    let route = routing::route(router.registry(), None);
    let rejected: Vec<_> = route
        .rejected
        .iter()
        .map(|rejected| {
            json!({
                "model_id": rejected.model_id,
                "reason": routing::explain(&rejected.reason),
            })
        })
        .collect();
    (
        StatusCode::OK,
        Json(json!({
            "ok": true,
            "selected": route.selected,
            "candidates": route.candidates,
            "rejected": rejected,
            "capture_active": state.capture.read().await.any_capturing(),
        })),
    )
        .into_response()
}

/// `POST /api/vision/analyze`
#[derive(Debug, Deserialize)]
pub struct AnalyzeBody {
    pub prompt: String,
    #[serde(default)]
    pub images: Vec<String>,
    #[serde(default)]
    pub model_id: Option<String>,
    #[serde(default)]
    pub source: Option<String>,
}

/// Analyse one or more images with the selected vision model.
pub async fn analyze_images(
    State(state): State<SharedState>,
    Json(body): Json<AnalyzeBody>,
) -> Response {
    let request = analyze::AnalyzeRequest {
        prompt: body.prompt,
        images: body.images,
        model_id: body.model_id,
        source: body.source,
    };
    let router = state.router.read().await;
    state.bus.publish(xeloxy_core::AppEvent::AvatarState {
        state: xeloxy_core::AvatarState::Executing,
    });
    let result = analyze::analyze(router.registry(), &request).await;
    drop(router);
    match result {
        Ok(result) => {
            // The vision call is accounted for in the same ledger as the
            // chat calls.
            {
                let mut router = state.router.write().await;
                router.record_usage(xeloxy_router::usage::UsageRecord {
                    provider_id: result.provider_id.clone(),
                    model_id: result.model_id.clone(),
                    task: "vision_analysis".to_string(),
                    outcome: xeloxy_router::usage::CallOutcome::Success,
                    prompt_tokens: result.observation.prompt_tokens,
                    completion_tokens: result.observation.completion_tokens,
                    total_tokens: result.observation.total_tokens,
                    latency_ms: result.observation.latency_ms,
                    ttft_ms: result.observation.ttft_ms,
                    cost_usd: None,
                    at_ms: xeloxy_core::now_ms(),
                    failure: None,
                });
                if let Err(err) = router.usage().save(&state.usage_path) {
                    tracing::warn!(target: "xeloxy::ui", "saving the usage ledger failed: {err}");
                }
            }
            state.bus.publish(xeloxy_core::AppEvent::AvatarState {
                state: xeloxy_core::AvatarState::Success,
            });
            (
                StatusCode::OK,
                Json(json!({
                    "ok": true,
                    "text": result.text,
                    "model_id": result.model_id,
                    "provider_id": result.provider_id,
                    "images_used": result.images_used,
                    "image_bytes": result.image_bytes,
                    "transmitted": result.transmitted,
                    "source": result.source,
                    "usage": {
                        "prompt_tokens": result.observation.prompt_tokens,
                        "completion_tokens": result.observation.completion_tokens,
                        "total_tokens": result.observation.total_tokens,
                        "latency_ms": result.observation.latency_ms,
                    },
                })),
            )
                .into_response()
        }
        Err(error) => {
            state.bus.publish(xeloxy_core::AppEvent::AvatarState {
                state: xeloxy_core::AvatarState::Error,
            });
            let status = match error {
                analyze::AnalyzeError::BadImage { .. } => StatusCode::BAD_REQUEST,
                analyze::AnalyzeError::NoUsableModel { .. }
                | analyze::AnalyzeError::OverrideNotUsable { .. } => {
                    StatusCode::SERVICE_UNAVAILABLE
                }
                analyze::AnalyzeError::Provider { .. } => StatusCode::BAD_GATEWAY,
            };
            (
                status,
                Json(json!({"ok": false, "error": error.to_string()})),
            )
                .into_response()
        }
    }
}

/// `POST /api/vision/capture`
///
/// Starts, grants, denies or stops a capture session.
#[derive(Debug, Deserialize)]
pub struct CaptureBody {
    /// `start`, `grant`, `deny` or `stop`.
    pub action: String,
    #[serde(default)]
    pub source: Option<CaptureSource>,
    #[serde(default)]
    pub mode: Option<CaptureMode>,
    #[serde(default)]
    pub device_id: Option<String>,
    #[serde(default)]
    pub interval_ms: Option<u64>,
    #[serde(default)]
    pub max_duration_s: Option<u64>,
    #[serde(default)]
    pub destination: Option<FrameDestination>,
    #[serde(default)]
    pub retention: Option<RetentionPolicy>,
    #[serde(default)]
    pub model_id: Option<String>,
    #[serde(default)]
    pub session_id: Option<String>,
}

/// Control a capture session.
pub async fn capture(State(state): State<SharedState>, Json(body): Json<CaptureBody>) -> Response {
    let mut registry = state.capture.write().await;
    match body.action.as_str() {
        "start" => {
            let request = CaptureRequest {
                source: body.source.unwrap_or(CaptureSource::Screen),
                mode: body.mode.unwrap_or(CaptureMode::Snapshot),
                device_id: body.device_id,
                interval_ms: body.interval_ms,
                max_duration_s: body.max_duration_s,
                destination: body.destination.unwrap_or(FrameDestination::LocalOnly),
                retention: body.retention.unwrap_or(RetentionPolicy::Ephemeral),
                model_id: body.model_id,
            };
            match registry.start(request) {
                Ok(session) => capture_ok(json!({
                    "ok": true,
                    "session": session,
                    "devices": registry.devices(),
                })),
                Err(error) => capture_error(&error),
            }
        }
        "grant" => {
            let Some(id) = body.session_id.as_deref() else {
                return capture_error(&CaptureError::UnknownSession);
            };
            match registry.grant(id) {
                Ok(session) => capture_ok(json!({"ok": true, "session": session})),
                Err(error) => capture_error(&error),
            }
        }
        "deny" => {
            let Some(id) = body.session_id.as_deref() else {
                return capture_error(&CaptureError::UnknownSession);
            };
            match registry.deny(id) {
                Ok(session) => capture_ok(json!({"ok": true, "session": session})),
                Err(error) => capture_error(&error),
            }
        }
        "stop" => {
            let Some(id) = body.session_id.as_deref() else {
                return capture_error(&CaptureError::UnknownSession);
            };
            match registry.stop(id, "stopped by the user") {
                Ok(session) => capture_ok(json!({"ok": true, "session": session})),
                Err(error) => capture_error(&error),
            }
        }
        other => (
            StatusCode::BAD_REQUEST,
            Json(json!({
                "ok": false,
                "error": format!("unknown capture action '{other}'"),
            })),
        )
            .into_response(),
    }
}

/// `GET /api/vision/capture`
///
/// The current capture state, so the UI can show the camera-active
/// indicator after a reload.
pub async fn capture_status(State(state): State<SharedState>) -> Response {
    let registry = state.capture.read().await;
    let sessions: Vec<_> = registry.sessions().into_iter().cloned().collect();
    (
        StatusCode::OK,
        Json(json!({
            "ok": true,
            "active": registry.any_capturing(),
            "devices": registry.devices(),
            "sessions": sessions,
        })),
    )
        .into_response()
}

fn capture_ok(body: serde_json::Value) -> Response {
    (StatusCode::OK, Json(body)).into_response()
}

fn capture_error(error: &CaptureError) -> Response {
    let status = match error {
        CaptureError::UnknownSession => StatusCode::NOT_FOUND,
        CaptureError::WrongState { .. } => StatusCode::CONFLICT,
        _ => StatusCode::BAD_REQUEST,
    };
    (
        status,
        Json(json!({"ok": false, "error": error.to_string()})),
    )
        .into_response()
}

/// The state a capture session is in, for the UI indicator.
pub fn is_capturing(state: &CaptureState) -> bool {
    state.is_capturing()
}
