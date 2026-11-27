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
use serde_json::{json, Value};
use xeloxy_vision::{
    analyze, image, routing, CaptureConsent, CaptureDevice, CaptureError, CaptureMode,
    CaptureRequest, CaptureSource, CaptureState, FrameDestination, RetentionPolicy,
};

use crate::state::SharedState;

/// The current time in seconds since the epoch.
fn now_seconds() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or_default()
}

/// `POST /api/vision/devices`
///
/// The cameras the browser can open, as the browser reports them.
///
/// The webview is the only part of the application that can open a camera,
/// so it is the part that reports the devices. The registry learns them here
/// and refuses a capture that names a camera it has not been told about.
#[derive(Debug, Deserialize)]
pub struct DevicesBody {
    #[serde(default)]
    pub devices: Vec<DeviceEntry>,
}

/// One camera the browser can open.
#[derive(Debug, Deserialize)]
pub struct DeviceEntry {
    /// The id the browser gave the camera.
    pub id: String,
    /// The name the browser shows for it.
    #[serde(default)]
    pub label: Option<String>,
}

/// Record the cameras the browser can open.
pub async fn devices(State(state): State<SharedState>, Json(body): Json<DevicesBody>) -> Response {
    let devices: Vec<CaptureDevice> = body
        .devices
        .into_iter()
        .filter(|device| !device.id.trim().is_empty())
        .map(|device| CaptureDevice {
            id: device.id,
            label: device.label.unwrap_or_default(),
            kind: CaptureSource::Camera,
        })
        .collect();

    let count = devices.len();
    state.capture.write().await.set_devices(devices);

    (StatusCode::OK, Json(json!({"ok": true, "devices": count}))).into_response()
}

/// `POST /api/vision/frame`
///
/// One frame from a running capture session.
///
/// The frame is validated before it is counted, so a session only reports
/// frames that were really images. The bytes are not kept unless the
/// session asked for that.
#[derive(Debug, Deserialize)]
pub struct FrameBody {
    /// The session the frame belongs to.
    pub session_id: String,
    /// The frame, as base64.
    pub image: String,
}

/// Count one frame against a capture session.
pub async fn frame(State(state): State<SharedState>, Json(body): Json<FrameBody>) -> Response {
    let image = match image::validate_one(&body.image) {
        Ok(image) => image,
        Err(err) => {
            return (
                StatusCode::BAD_REQUEST,
                Json(json!({"ok": false, "error": err.to_string()})),
            )
                .into_response()
        }
    };

    let mut registry = state.capture.write().await;
    match registry.record_frame(&body.session_id, false) {
        Ok(session) => (
            StatusCode::OK,
            Json(json!({
                "ok": true,
                "frames_captured": session.frames_captured,
                "bytes": image.byte_len,
                "width": image.width,
                "height": image.height,
            })),
        )
            .into_response(),
        Err(err) => capture_error(&err),
    }
}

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

/// `GET /api/vision/destination`
///
/// Where a camera frame would go if one were sent now.
///
/// The consent asks the person before the first frame leaves the machine,
/// so it has to name the destination. This is that destination: the model
/// that would take the frame, the provider behind it, and whether that
/// provider runs here or somewhere else.
pub async fn destination(State(state): State<SharedState>) -> Response {
    let router = state.router.read().await;
    /* The "keep the frames on this machine" setting decides whether a
    model that runs elsewhere may see the frame at all. */
    let local_only = crate::settings_api::load(&state).keep_frames_on_device;
    let route = routing::route_with(router.registry(), None, local_only);

    let Some(candidate) = route.selected else {
        let detail = xeloxy_vision::analyze::explain_empty_route(&route);
        return (
            StatusCode::OK,
            Json(json!({
                "ok": true,
                "model_id": Value::Null,
                "model": Value::Null,
                "provider_id": Value::Null,
                "provider": Value::Null,
                "local": false,
                "available": false,
                "reason": detail,
            })),
        )
            .into_response();
    };

    let provider = router
        .registry()
        .provider(&candidate.provider_id)
        .map(|definition| {
            (
                definition.id.clone(),
                definition.name.clone(),
                definition.is_local(),
            )
        })
        .unwrap_or_else(|| {
            (
                candidate.provider_id.clone(),
                candidate.provider_id.clone(),
                false,
            )
        });

    (
        StatusCode::OK,
        Json(json!({
            "ok": true,
            "model_id": candidate.model_id,
            "model": candidate.display_name,
            "provider_id": provider.0,
            "provider": provider.1,
            /* True when the frame stays on this machine. */
            "local": provider.2,
            "available": true,
            "reason": Value::Null,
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
    /// The provider the frames would go to, when the person was told.
    #[serde(default)]
    pub provider_id: Option<String>,
    /// The name of that provider, as it is shown.
    #[serde(default)]
    pub provider: Option<String>,
    /// True when the frames stay on this machine.
    #[serde(default)]
    pub local: Option<bool>,
}

/// Control a capture session.
pub async fn capture(State(state): State<SharedState>, Json(body): Json<CaptureBody>) -> Response {
    /* A grant says where the frames go. The interface usually does not name
    a provider, because the capture session already knows: it was started
    with the model the frames are for and the destination they may reach.
    The grant therefore takes its destination from the session when the
    caller does not name one, and the record still says where the frames
    went.

    The destination is worked out before the capture lock is held, because
    the provider name comes from the router, which is a separate lock. */
    let derived = if body.action == "grant" {
        match derive_consent(&state, &body).await {
            Ok(consent) => Some(consent),
            Err(error) => return capture_error(&error),
        }
    } else {
        None
    };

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
            /* The consent is recorded with the grant, so the session's
            record says where the frames go and whether that is this
            machine. The consent is derived from the session when the
            caller did not name a destination, so a grant is never a
            grant without a record of where the frames may go. */
            if let Some(consent) = derived {
                if let Err(error) = registry.grant_consent(id, consent) {
                    return capture_error(&error);
                }
            }
            match registry.grant(id) {
                Ok(session) => {
                    /* The person agreed in the app's own dialog, so the
                    shell may now let the webview open the camera. */
                    state.hardware.allow_camera();
                    capture_ok(json!({"ok": true, "session": session}))
                }
                Err(error) => capture_error(&error),
            }
        }
        "revoke" => {
            let Some(id) = body.session_id.as_deref() else {
                return capture_error(&CaptureError::UnknownSession);
            };
            match registry.withdraw_consent(id) {
                Ok(session) => {
                    /* The consent is gone, so the shell stops letting the
                    webview open the camera. */
                    state.hardware.deny_camera();
                    capture_ok(json!({"ok": true, "session": session}))
                }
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
                Ok(session) => {
                    state.hardware.deny_camera();
                    capture_ok(json!({"ok": true, "session": session}))
                }
                Err(error) => capture_error(&error),
            }
        }
        /* Every session, not only the one the caller remembers.
        A page that is reloaded loses the session it started, and the
        camera it opened would stay lit with no way to turn it off. */
        "stop-all" => {
            let stopped = registry.stop_all("stopped by the user");
            state.hardware.deny_camera();
            capture_ok(json!({"ok": true, "stopped": stopped}))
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

/// Work out what a capture grant consents to.
///
/// The caller may name the provider. When it does not, the capture session
/// knows: it was started with the model the frames are for and the
/// destination they may reach. A session whose frames stay on this machine
/// consents to nothing leaving it.
///
/// The result is the consent the session's record carries, so the record
/// says where the frames go and whether that is here or somewhere else.
async fn derive_consent(
    state: &SharedState,
    body: &CaptureBody,
) -> Result<CaptureConsent, CaptureError> {
    let Some(id) = body.session_id.as_deref() else {
        return Err(CaptureError::UnknownSession);
    };
    let request = {
        let capture = state.capture.read().await;
        let session = capture.session(id).ok_or(CaptureError::UnknownSession)?;
        session.request.clone()
    };

    // A caller that names the provider has said where the frames go.
    if let Some(provider_id) = body.provider_id.as_deref().map(str::trim) {
        if !provider_id.is_empty() {
            let provider = body
                .provider
                .clone()
                .unwrap_or_else(|| provider_id.to_string());
            return Ok(CaptureConsent {
                provider_id: provider_id.to_string(),
                provider,
                local: body.local.unwrap_or(false),
                granted_at: now_seconds(),
                withdrawn_at: None,
            });
        }
    }

    // Otherwise the destination is the session's own.
    let (provider_id, provider, model_is_local) = match request.model_id.as_deref() {
        Some(model_id) => {
            let router = state.router.read().await;
            let registry = router.registry();
            let provider_id = registry
                .model(model_id)
                .map(|model| model.provider_id.clone())
                .unwrap_or_else(|| {
                    model_id
                        .split_once('/')
                        .map(|(provider, _)| provider.to_string())
                        .unwrap_or_else(|| model_id.to_string())
                });
            let provider = registry
                .provider(&provider_id)
                .map(|definition| definition.name.clone())
                .unwrap_or_else(|| provider_id.clone());
            let local = registry
                .model(model_id)
                .map(|model| model.local)
                .or_else(|| {
                    registry
                        .provider(&provider_id)
                        .map(|definition| definition.is_local())
                })
                .unwrap_or(false);
            (provider_id, provider, local)
        }
        None => ("local-only".to_string(), "this machine".to_string(), true),
    };

    Ok(CaptureConsent {
        provider_id,
        provider,
        // A session that keeps the frames here consents to nothing leaving
        // it, whatever model it happens to name.
        local: !request.destination.transmits() || model_is_local,
        granted_at: now_seconds(),
        withdrawn_at: None,
    })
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

#[cfg(test)]
mod tests {
    use super::*;
    use crate::state::AppState;
    use std::sync::Arc;
    use xeloxy_core::XeloxyPaths;

    /// A state with a throwaway profile and a vault only this test uses.
    async fn test_state(dir: &std::path::Path) -> SharedState {
        let vault = xeloxy_security::test_support::test_vault("vision", dir.join("vault-index"));
        let paths = XeloxyPaths::new(dir.join("profile"));
        Arc::new(
            AppState::bootstrap_with_vault(paths, vault)
                .await
                .expect("the state starts"),
        )
    }

    /// A one pixel JPEG, which is a real image the validator accepts.
    fn a_jpeg() -> String {
        // The smallest JPEG that still carries a frame: SOI, APP0, a
        // quantisation table, a frame header and EOI.
        let bytes: Vec<u8> = vec![
            0xff, 0xd8, 0xff, 0xe0, 0x00, 0x10, b'J', b'F', b'I', b'F', 0x00, 0x01, 0x01, 0x00,
            0x00, 0x01, 0x00, 0x01, 0x00, 0x00, 0xff, 0xdb, 0x00, 0x43, 0x00, 0x08, 0x06, 0x06,
            0x07, 0x06, 0x05, 0x08, 0x07, 0x07, 0x07, 0x09, 0x09, 0x08, 0x0a, 0x0c, 0x14, 0x0d,
            0x0c, 0x0b, 0x0b, 0x0c, 0x19, 0x12, 0x13, 0x0f, 0x14, 0x1d, 0x1a, 0x1f, 0x1e, 0x1d,
            0x1a, 0x1c, 0x1c, 0x20, 0x24, 0x2e, 0x27, 0x20, 0x22, 0x2c, 0x23, 0x1c, 0x1c, 0x28,
            0x37, 0x29, 0x2c, 0x30, 0x31, 0x34, 0x34, 0x34, 0x1f, 0x27, 0x39, 0x3d, 0x38, 0x32,
            0x3c, 0x2e, 0x33, 0x34, 0x32, 0xff, 0xc0, 0x00, 0x0b, 0x08, 0x00, 0x01, 0x00, 0x01,
            0x01, 0x01, 0x11, 0x00, 0xff, 0xc4, 0x00, 0x1f, 0x00, 0x00, 0x01, 0x05, 0x01, 0x01,
            0x01, 0x01, 0x01, 0x01, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x01, 0x02,
            0x01, 0x03, 0x01, 0x01, 0x01, 0x01, 0x01, 0x01, 0xff, 0xd9,
        ];
        image::base64_encode(&bytes)
    }

    #[tokio::test]
    async fn the_browser_tells_the_backend_which_cameras_exist() {
        let dir = tempfile::tempdir().expect("a temporary directory");
        let state = test_state(dir.path()).await;

        let response = devices(
            State(state.clone()),
            Json(DevicesBody {
                devices: vec![
                    DeviceEntry {
                        id: "cam-0".to_string(),
                        label: Some("Logi C270 HD WebCam".to_string()),
                    },
                    DeviceEntry {
                        id: String::new(),
                        label: None,
                    },
                ],
            }),
        )
        .await;
        assert_eq!(response.status(), StatusCode::OK);

        // The camera with no id is not a camera, so it is dropped.
        let devices = state.capture.read().await.devices().to_vec();
        assert_eq!(devices.len(), 1);
        assert_eq!(devices[0].id, "cam-0");
        assert_eq!(devices[0].label, "Logi C270 HD WebCam");
    }

    #[tokio::test]
    async fn a_capture_names_a_camera_the_backend_knows() {
        let dir = tempfile::tempdir().expect("a temporary directory");
        let state = test_state(dir.path()).await;

        devices(
            State(state.clone()),
            Json(DevicesBody {
                devices: vec![DeviceEntry {
                    id: "cam-0".to_string(),
                    label: Some("Logi C270 HD WebCam".to_string()),
                }],
            }),
        )
        .await;

        let response = capture(
            State(state.clone()),
            Json(CaptureBody {
                action: "start".to_string(),
                source: Some(CaptureSource::Camera),
                mode: Some(CaptureMode::Snapshot),
                device_id: Some("cam-0".to_string()),
                interval_ms: None,
                max_duration_s: None,
                destination: None,
                retention: None,
                model_id: None,
                session_id: None,
                provider_id: None,
                provider: None,
                local: None,
            }),
        )
        .await;
        assert_eq!(response.status(), StatusCode::OK);
    }

    #[tokio::test]
    async fn a_capture_that_names_an_unknown_camera_is_refused() {
        let dir = tempfile::tempdir().expect("a temporary directory");
        let state = test_state(dir.path()).await;

        let response = capture(
            State(state.clone()),
            Json(CaptureBody {
                action: "start".to_string(),
                source: Some(CaptureSource::Camera),
                mode: Some(CaptureMode::Snapshot),
                device_id: Some("cam-nobody-has".to_string()),
                interval_ms: None,
                max_duration_s: None,
                destination: None,
                retention: None,
                model_id: None,
                session_id: None,
                provider_id: None,
                provider: None,
                local: None,
            }),
        )
        .await;
        assert_eq!(response.status(), StatusCode::BAD_REQUEST);
    }

    #[tokio::test]
    async fn a_frame_is_counted_against_a_running_session() {
        let dir = tempfile::tempdir().expect("a temporary directory");
        let state = test_state(dir.path()).await;

        devices(
            State(state.clone()),
            Json(DevicesBody {
                devices: vec![DeviceEntry {
                    id: "cam-0".to_string(),
                    label: Some("Logi C270 HD WebCam".to_string()),
                }],
            }),
        )
        .await;

        let started = capture(
            State(state.clone()),
            Json(CaptureBody {
                action: "start".to_string(),
                source: Some(CaptureSource::Camera),
                mode: Some(CaptureMode::Snapshot),
                device_id: Some("cam-0".to_string()),
                interval_ms: None,
                max_duration_s: None,
                destination: None,
                retention: None,
                model_id: None,
                session_id: None,
                provider_id: None,
                provider: None,
                local: None,
            }),
        )
        .await;
        let body: serde_json::Value = serde_json::from_slice(
            &axum::body::to_bytes(started.into_body(), usize::MAX)
                .await
                .expect("the body is read"),
        )
        .expect("the body is json");
        let session_id = body["session"]["id"]
            .as_str()
            .expect("the session id")
            .to_string();

        // The session has to be granted before it counts frames.
        let refused = frame(
            State(state.clone()),
            Json(FrameBody {
                session_id: session_id.clone(),
                image: a_jpeg(),
            }),
        )
        .await;
        assert_eq!(refused.status(), StatusCode::CONFLICT);

        capture(
            State(state.clone()),
            Json(CaptureBody {
                action: "grant".to_string(),
                source: None,
                mode: None,
                device_id: None,
                interval_ms: None,
                max_duration_s: None,
                destination: None,
                retention: None,
                model_id: None,
                session_id: Some(session_id.clone()),
                provider_id: None,
                provider: None,
                local: None,
            }),
        )
        .await;

        let counted = frame(
            State(state.clone()),
            Json(FrameBody {
                session_id: session_id.clone(),
                image: a_jpeg(),
            }),
        )
        .await;
        assert_eq!(counted.status(), StatusCode::OK);

        let session = state
            .capture
            .read()
            .await
            .session(&session_id)
            .cloned()
            .expect("the session");
        assert_eq!(session.frames_captured, 1);
    }

    #[tokio::test]
    async fn a_frame_that_is_not_an_image_is_refused() {
        let dir = tempfile::tempdir().expect("a temporary directory");
        let state = test_state(dir.path()).await;

        let response = frame(
            State(state.clone()),
            Json(FrameBody {
                session_id: "capture-1".to_string(),
                image: image::base64_encode(b"not an image at all"),
            }),
        )
        .await;
        assert_eq!(response.status(), StatusCode::BAD_REQUEST);
    }

    /// Start a camera session and return its id.
    async fn start_camera(
        state: &SharedState,
        destination: FrameDestination,
        model_id: Option<&str>,
    ) -> String {
        devices(
            State(state.clone()),
            Json(DevicesBody {
                devices: vec![DeviceEntry {
                    id: "cam-0".to_string(),
                    label: Some("Test camera".to_string()),
                }],
            }),
        )
        .await;

        let started = capture(
            State(state.clone()),
            Json(CaptureBody {
                action: "start".to_string(),
                source: Some(CaptureSource::Camera),
                mode: Some(CaptureMode::Snapshot),
                device_id: Some("cam-0".to_string()),
                interval_ms: None,
                max_duration_s: None,
                destination: Some(destination),
                retention: None,
                model_id: model_id.map(str::to_string),
                session_id: None,
                provider_id: None,
                provider: None,
                local: None,
            }),
        )
        .await;
        assert_eq!(started.status(), StatusCode::OK);
        let body: serde_json::Value = serde_json::from_slice(
            &axum::body::to_bytes(started.into_body(), usize::MAX)
                .await
                .expect("the body is read"),
        )
        .expect("the body is json");
        body["session"]["id"]
            .as_str()
            .expect("the session id")
            .to_string()
    }

    /// A grant without a provider, which is what the interface sends.
    async fn grant(state: &SharedState, session_id: &str, provider_id: Option<&str>) {
        let response = capture(
            State(state.clone()),
            Json(CaptureBody {
                action: "grant".to_string(),
                source: None,
                mode: None,
                device_id: None,
                interval_ms: None,
                max_duration_s: None,
                destination: None,
                retention: None,
                model_id: None,
                session_id: Some(session_id.to_string()),
                provider_id: provider_id.map(str::to_string),
                provider: None,
                local: None,
            }),
        )
        .await;
        assert_eq!(response.status(), StatusCode::OK);
    }

    /// A grant that names no provider still records where the frames go.
    ///
    /// The interface grants the camera without naming a provider, because
    /// the capture session already knows the model the frames are for. The
    /// grant used to be recorded with no destination at all, and the chat
    /// path then refused the frame: the person allowed the camera and the
    /// agent still could not see anything.
    #[tokio::test]
    async fn a_grant_without_a_provider_records_the_destinations_of_the_session() {
        let dir = tempfile::tempdir().expect("a temporary directory");
        let state = test_state(dir.path()).await;

        let session_id = start_camera(
            &state,
            FrameDestination::VisionModel,
            Some("nvidia-nim/nemotron-3.5-super-vl"),
        )
        .await;
        grant(&state, &session_id, None).await;

        let session = state
            .capture
            .read()
            .await
            .session(&session_id)
            .cloned()
            .expect("the session");
        let consent = session.consent.expect("the consent was recorded");
        assert_eq!(consent.provider_id, "nvidia-nim");
        assert!(consent.is_live());
        assert!(!consent.local, "the frames leave this machine");
    }

    /// A grant on a session that keeps the frames here consents to nothing
    /// leaving the machine.
    #[tokio::test]
    async fn a_grant_on_a_local_session_consents_to_nothing_leaving_the_machine() {
        let dir = tempfile::tempdir().expect("a temporary directory");
        let state = test_state(dir.path()).await;

        let session_id = start_camera(&state, FrameDestination::LocalOnly, None).await;
        grant(&state, &session_id, None).await;

        let session = state
            .capture
            .read()
            .await
            .session(&session_id)
            .cloned()
            .expect("the session");
        let consent = session.consent.expect("the consent was recorded");
        assert_eq!(consent.provider_id, "local-only");
        assert!(consent.local, "the frames stay on this machine");
    }

    /// A grant that names a provider keeps that provider.
    #[tokio::test]
    async fn a_grant_that_names_a_provider_keeps_it() {
        let dir = tempfile::tempdir().expect("a temporary directory");
        let state = test_state(dir.path()).await;

        let session_id = start_camera(
            &state,
            FrameDestination::VisionModel,
            Some("nvidia-nim/nemotron-3.5-super-vl"),
        )
        .await;
        grant(&state, &session_id, Some("openai")).await;

        let session = state
            .capture
            .read()
            .await
            .session(&session_id)
            .cloned()
            .expect("the session");
        let consent = session.consent.expect("the consent was recorded");
        assert_eq!(consent.provider_id, "openai");
    }

    /// A grant for a session that is not there is refused.
    #[tokio::test]
    async fn a_grant_for_an_unknown_session_is_refused() {
        let dir = tempfile::tempdir().expect("a temporary directory");
        let state = test_state(dir.path()).await;

        let response = capture(
            State(state.clone()),
            Json(CaptureBody {
                action: "grant".to_string(),
                source: None,
                mode: None,
                device_id: None,
                interval_ms: None,
                max_duration_s: None,
                destination: None,
                retention: None,
                model_id: None,
                session_id: Some("capture-does-not-exist".to_string()),
                provider_id: None,
                provider: None,
                local: None,
            }),
        )
        .await;
        assert_eq!(response.status(), StatusCode::NOT_FOUND);
    }
}
