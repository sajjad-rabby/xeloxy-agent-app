//! Tests for the vision capability.

use super::*;
use xeloxy_core::{
    ApiStyle, CostTier, HealthReport, HealthState, ModelDefinition, ProviderDefinition,
    ProviderKind, TaskClass,
};
use xeloxy_router::ProviderRegistry;

fn provider(id: &str, vision: bool, local: bool) -> ProviderDefinition {
    ProviderDefinition {
        id: id.to_string(),
        name: id.to_string(),
        kind: if local {
            ProviderKind::Local
        } else {
            ProviderKind::Cloud
        },
        base_url: "https://example.invalid/v1".to_string(),
        env_key: Some(format!("{}_KEY", id.to_uppercase())),
        api_style: ApiStyle::OpenAiCompatible,
        docs_url: None,
        priority: 10,
        tags: vec![],
        supports_vision: vision,
        supports_tools: true,
        supports_streaming: true,
        local,
        voice_capable: false,
    }
}

fn model(id: &str, provider_id: &str, vision: bool, local: bool) -> ModelDefinition {
    ModelDefinition {
        id: id.to_string(),
        provider_id: provider_id.to_string(),
        model: format!("{}-api", id),
        display_name: id.to_string(),
        context_window: 128_000,
        cost_tier: CostTier::Low,
        ttft_ms: 150,
        capabilities: if vision {
            vec![TaskClass::VisionAnalysis, TaskClass::FastToolCall]
        } else {
            vec![TaskClass::FastToolCall]
        },
        effort_levels: Vec::new(),
        voice_capable: false,
        tts_capable: false,
        stt_capable: false,
        local,
    }
}

fn registry_with(
    models: Vec<ModelDefinition>,
    providers: Vec<ProviderDefinition>,
) -> ProviderRegistry {
    ProviderRegistry::with_catalog(providers, models)
}

/// A one pixel PNG.
fn tiny_png() -> Vec<u8> {
    let mut bytes = vec![0x89, b'P', b'N', b'G', 0x0d, 0x0a, 0x1a, 0x0a];
    bytes.extend_from_slice(&[0, 0, 0, 13]);
    bytes.extend_from_slice(b"IHDR");
    bytes.extend_from_slice(&1u32.to_be_bytes());
    bytes.extend_from_slice(&1u32.to_be_bytes());
    bytes.extend_from_slice(&[8, 6, 0, 0, 0]);
    bytes.extend_from_slice(&[0, 0, 0, 0]);
    bytes
}

#[test]
fn png_signature_is_detected() {
    let bytes = tiny_png();
    assert_eq!(ImageFormat::detect(&bytes), Some(ImageFormat::Png));
    assert_eq!(ImageFormat::Png.mime_type(), "image/png");
}

#[test]
fn jpeg_and_webp_signatures_are_detected() {
    assert_eq!(
        ImageFormat::detect(&[0xff, 0xd8, 0xff, 0xe0, 0, 0]),
        Some(ImageFormat::Jpeg)
    );
    let mut webp = b"RIFF".to_vec();
    webp.extend_from_slice(&[0, 0, 0, 0]);
    webp.extend_from_slice(b"WEBP");
    assert_eq!(ImageFormat::detect(&webp), Some(ImageFormat::Webp));
}

#[test]
fn unknown_bytes_are_not_an_image() {
    assert_eq!(ImageFormat::detect(b"not an image at all"), None);
}

#[test]
fn base64_round_trips() {
    let bytes: Vec<u8> = (0u8..=255).collect();
    let encoded = image::base64_encode(&bytes);
    assert_eq!(image::base64_decode(&encoded).unwrap(), bytes);
}

#[test]
fn base64_decode_rejects_invalid_characters() {
    assert!(image::base64_decode("!!!!").is_none());
}

#[test]
fn a_valid_png_passes_validation() {
    let encoded = image::base64_encode(&tiny_png());
    let validated = image::validate_one(&encoded).unwrap();
    assert_eq!(validated.format, ImageFormat::Png);
    assert_eq!(validated.width, Some(1));
    assert_eq!(validated.height, Some(1));
    assert!(validated
        .to_part()
        .data_uri()
        .starts_with("data:image/png;base64,"));
}

#[test]
fn a_non_image_is_rejected() {
    let encoded = image::base64_encode(b"this is plain text, not an image");
    assert_eq!(
        image::validate_one(&encoded).unwrap_err(),
        ImageError::UnsupportedFormat
    );
}

#[test]
fn invalid_base64_is_rejected() {
    assert_eq!(
        image::validate_one("!!!!not base64!!!!").unwrap_err(),
        ImageError::NotBase64
    );
}

#[test]
fn an_empty_image_is_rejected() {
    assert_eq!(image::validate_one("").unwrap_err(), ImageError::Empty);
}

#[test]
fn too_many_images_are_rejected() {
    let encoded = image::base64_encode(&tiny_png());
    let batch = vec![encoded; image::MAX_IMAGES + 1];
    assert!(matches!(
        image::validate_batch(&batch),
        Err(ImageError::TooManyImages { .. })
    ));
}

#[test]
fn a_text_only_model_is_never_a_vision_candidate() {
    let registry = registry_with(
        vec![model("text-only", "prov", false, false)],
        vec![provider("prov", true, false)],
    );
    let route = routing::route(&registry, None);
    assert!(route.selected.is_none());
    assert_eq!(route.rejected.len(), 1);
    assert_eq!(route.rejected[0].reason, VisionRejection::NotVisionCapable);
}

#[test]
fn a_vision_model_on_a_disconnected_provider_is_rejected() {
    let registry = registry_with(
        vec![model("vision", "prov", true, false)],
        vec![provider("prov", true, false)],
    );
    let route = routing::route(&registry, None);
    assert!(route.selected.is_none());
    assert_eq!(
        route.rejected[0].reason,
        VisionRejection::ProviderNotConnected
    );
}

#[test]
fn a_connected_provider_without_a_key_is_rejected() {
    let mut registry = registry_with(
        vec![model("vision", "prov", true, false)],
        vec![provider("prov", true, false)],
    );
    registry.set_connected("prov", true);
    let route = routing::route(&registry, None);
    assert!(route.selected.is_none());
    assert_eq!(route.rejected[0].reason, VisionRejection::NoApiKey);
}

#[test]
fn a_connected_provider_with_a_key_is_selected() {
    let mut registry = registry_with(
        vec![model("vision", "prov", true, false)],
        vec![provider("prov", true, false)],
    );
    registry.set_connected("prov", true);
    registry.connect("prov", Some("secret".into())).unwrap();
    let route = routing::route(&registry, None);
    assert_eq!(route.selected.unwrap().model_id, "vision");
    assert!(route.rejected.is_empty());
}

#[test]
fn a_provider_that_does_not_declare_vision_is_rejected() {
    let mut registry = registry_with(
        vec![model("vision", "prov", true, false)],
        vec![provider("prov", false, false)],
    );
    registry.set_connected("prov", true);
    registry.connect("prov", Some("secret".into())).unwrap();
    let route = routing::route(&registry, None);
    assert!(route.selected.is_none());
    assert_eq!(
        route.rejected[0].reason,
        VisionRejection::ProviderNotVisionCapable
    );
}

#[test]
fn an_unhealthy_provider_is_rejected() {
    let mut registry = registry_with(
        vec![model("vision", "prov", true, false)],
        vec![provider("prov", true, false)],
    );
    registry.set_connected("prov", true);
    registry.connect("prov", Some("secret".into())).unwrap();
    registry.set_health(HealthReport {
        provider_id: "prov".into(),
        state: HealthState::Unhealthy,
        latency_ms: None,
        checked_at_ms: 0,
        detail: Some("timeout".into()),
    });
    let route = routing::route(&registry, None);
    assert!(route.selected.is_none());
    assert!(matches!(
        route.rejected[0].reason,
        VisionRejection::ProviderUnhealthy { .. }
    ));
}

#[test]
fn a_user_override_pins_the_chosen_model() {
    let mut registry = registry_with(
        vec![
            model("first", "prov", true, false),
            model("second", "prov", true, false),
        ],
        vec![provider("prov", true, false)],
    );
    registry.set_connected("prov", true);
    registry.connect("prov", Some("secret".into())).unwrap();
    let route = routing::route(&registry, Some("second"));
    assert_eq!(route.selected.unwrap().model_id, "second");
    assert!(route.user_override);
}

#[test]
fn an_unusable_override_does_not_fall_back_silently() {
    let mut registry = registry_with(
        vec![model("first", "prov", true, false)],
        vec![provider("prov", true, false)],
    );
    registry.set_connected("prov", true);
    registry.connect("prov", Some("secret".into())).unwrap();
    let route = routing::route(&registry, Some("missing"));
    assert!(route.selected.is_none());
    assert!(route.user_override);
}

#[test]
fn a_local_vision_model_outranks_a_remote_one() {
    let mut registry = registry_with(
        vec![
            model("remote", "remote-prov", true, false),
            model("local", "local-prov", true, true),
        ],
        vec![
            provider("remote-prov", true, false),
            provider("local-prov", true, true),
        ],
    );
    registry.set_connected("remote-prov", true);
    registry
        .connect("remote-prov", Some("secret".into()))
        .unwrap();
    registry.set_connected("local-prov", true);
    registry
        .connect("local-prov", Some("secret".into()))
        .unwrap();
    let route = routing::route(&registry, None);
    assert_eq!(route.selected.unwrap().model_id, "local");
}

#[test]
fn the_local_only_rule_leaves_out_a_model_that_runs_elsewhere() {
    let mut registry = registry_with(
        vec![
            model("remote", "remote-prov", true, false),
            model("local", "local-prov", true, true),
        ],
        vec![
            provider("remote-prov", true, false),
            provider("local-prov", true, true),
        ],
    );
    registry.set_connected("remote-prov", true);
    registry
        .connect("remote-prov", Some("secret".into()))
        .unwrap();
    registry.set_connected("local-prov", true);
    registry
        .connect("local-prov", Some("secret".into()))
        .unwrap();

    let route = routing::route_with(&registry, None, true);
    assert_eq!(route.selected.unwrap().model_id, "local");
    assert!(
        route
            .rejected
            .iter()
            .any(|entry| entry.model_id == "remote" && entry.reason == VisionRejection::NotLocal),
        "the remote model is left out with the reason"
    );
}

#[test]
fn the_local_only_rule_leaves_nothing_when_no_local_model_exists() {
    let mut registry = registry_with(
        vec![model("remote", "remote-prov", true, false)],
        vec![provider("remote-prov", true, false)],
    );
    registry.set_connected("remote-prov", true);
    registry
        .connect("remote-prov", Some("secret".into()))
        .unwrap();

    let route = routing::route_with(&registry, None, true);
    assert!(route.selected.is_none());
    assert_eq!(route.rejected.len(), 1);
    assert_eq!(route.rejected[0].reason, VisionRejection::NotLocal);
    assert!(
        routing::explain(&route.rejected[0].reason).contains("stay here"),
        "the reason says the frames would leave the machine"
    );
}

#[test]
fn capture_is_off_until_a_session_is_started() {
    let registry = CaptureRegistry::new();
    assert!(!registry.any_capturing());
    assert!(registry.sessions().is_empty());
}

/// The state has to reach the interface as the same word the backend uses.
///
/// The interface asks for the camera, reads the state of the session and
/// grants the consent when the session is waiting for it. A state that
/// arrives as `AwaitingPermission` is never matched, and the consent the
/// person gave is thrown away.
#[test]
fn a_capture_state_has_the_same_word_on_the_wire_as_in_the_code() {
    for state in [
        CaptureState::AwaitingPermission,
        CaptureState::Active,
        CaptureState::Stopped,
        CaptureState::Denied,
        CaptureState::Unavailable,
    ] {
        let wire = serde_json::to_string(&state).expect("the state is json");
        assert_eq!(wire, format!("\"{}\"", state.as_str()));
    }
}

#[test]
fn a_camera_session_needs_a_known_device() {
    let mut registry = CaptureRegistry::new();
    registry.set_devices(vec![CaptureDevice {
        id: "cam-0".into(),
        label: "Logi C270".into(),
        kind: CaptureSource::Camera,
    }]);
    let request = CaptureRequest {
        source: CaptureSource::Camera,
        mode: CaptureMode::Snapshot,
        device_id: None,
        interval_ms: None,
        max_duration_s: Some(30),
        destination: FrameDestination::LocalOnly,
        retention: RetentionPolicy::Ephemeral,
        model_id: None,
    };
    assert_eq!(
        registry.start(request.clone()).unwrap_err(),
        CaptureError::NoDeviceSelected
    );
    let mut with_device = request;
    with_device.device_id = Some("nope".into());
    assert_eq!(
        registry.start(with_device).unwrap_err(),
        CaptureError::UnknownDevice
    );
}

#[test]
fn a_session_starts_awaiting_permission_and_becomes_active() {
    let mut registry = CaptureRegistry::new();
    registry.set_devices(vec![CaptureDevice {
        id: "cam-0".into(),
        label: "Logi C270".into(),
        kind: CaptureSource::Camera,
    }]);
    let session = registry
        .start(CaptureRequest {
            source: CaptureSource::Camera,
            mode: CaptureMode::Snapshot,
            device_id: Some("cam-0".into()),
            interval_ms: None,
            max_duration_s: Some(30),
            destination: FrameDestination::LocalOnly,
            retention: RetentionPolicy::Ephemeral,
            model_id: None,
        })
        .unwrap();
    assert_eq!(session.state, CaptureState::AwaitingPermission);
    assert!(!registry.any_capturing());
    let granted = registry.grant(&session.id).unwrap();
    assert_eq!(granted.state, CaptureState::Active);
    assert!(registry.any_capturing());
}

#[test]
fn denying_permission_stops_the_session() {
    let mut registry = CaptureRegistry::new();
    let session = registry
        .start(CaptureRequest {
            source: CaptureSource::Screen,
            mode: CaptureMode::Snapshot,
            device_id: None,
            interval_ms: None,
            max_duration_s: Some(30),
            destination: FrameDestination::LocalOnly,
            retention: RetentionPolicy::Ephemeral,
            model_id: None,
        })
        .unwrap();
    let denied = registry.deny(&session.id).unwrap();
    assert_eq!(denied.state, CaptureState::Denied);
    assert!(!registry.any_capturing());
}

#[test]
fn ephemeral_frames_are_discarded_when_the_session_stops() {
    let mut registry = CaptureRegistry::new();
    let session = registry
        .start(CaptureRequest {
            source: CaptureSource::Screen,
            mode: CaptureMode::Live,
            device_id: None,
            interval_ms: None,
            max_duration_s: Some(30),
            destination: FrameDestination::LocalOnly,
            retention: RetentionPolicy::Ephemeral,
            model_id: None,
        })
        .unwrap();
    registry.grant(&session.id).unwrap();
    registry.record_frame(&session.id, false).unwrap();
    let stopped = registry
        .stop(&session.id, "user ended the session")
        .unwrap();
    assert_eq!(stopped.frames_captured, 1);
    assert_eq!(stopped.frames_retained, 0);
    assert_eq!(stopped.state, CaptureState::Stopped);
}

#[test]
fn kept_frames_survive_the_session() {
    let mut registry = CaptureRegistry::new();
    let session = registry
        .start(CaptureRequest {
            source: CaptureSource::Screen,
            mode: CaptureMode::Live,
            device_id: None,
            interval_ms: None,
            max_duration_s: Some(30),
            destination: FrameDestination::LocalOnly,
            retention: RetentionPolicy::Keep,
            model_id: None,
        })
        .unwrap();
    registry.grant(&session.id).unwrap();
    registry.record_frame(&session.id, false).unwrap();
    let stopped = registry.stop(&session.id, "done").unwrap();
    assert_eq!(stopped.frames_retained, 1);
}

#[test]
fn a_session_longer_than_the_limit_is_refused() {
    let mut registry = CaptureRegistry::new();
    let error = registry
        .start(CaptureRequest {
            source: CaptureSource::Screen,
            mode: CaptureMode::Live,
            device_id: None,
            interval_ms: None,
            max_duration_s: Some(capture::MAX_SESSION_SECONDS + 1),
            destination: FrameDestination::LocalOnly,
            retention: RetentionPolicy::Ephemeral,
            model_id: None,
        })
        .unwrap_err();
    assert!(matches!(error, CaptureError::SessionTooLong { .. }));
}

#[test]
fn a_periodic_interval_outside_the_range_is_refused() {
    let mut registry = CaptureRegistry::new();
    let error = registry
        .start(CaptureRequest {
            source: CaptureSource::Screen,
            mode: CaptureMode::Periodic,
            device_id: None,
            interval_ms: Some(10),
            max_duration_s: Some(30),
            destination: FrameDestination::LocalOnly,
            retention: RetentionPolicy::Ephemeral,
            model_id: None,
        })
        .unwrap_err();
    assert!(matches!(error, CaptureError::IntervalOutOfRange { .. }));
}

#[test]
fn sending_frames_needs_a_model() {
    let mut registry = CaptureRegistry::new();
    let error = registry
        .start(CaptureRequest {
            source: CaptureSource::Screen,
            mode: CaptureMode::Snapshot,
            device_id: None,
            interval_ms: None,
            max_duration_s: Some(30),
            destination: FrameDestination::VisionModel,
            retention: RetentionPolicy::Ephemeral,
            model_id: None,
        })
        .unwrap_err();
    assert_eq!(error, CaptureError::NoModelSelected);
}

#[test]
fn stopping_everything_ends_all_running_sessions() {
    let mut registry = CaptureRegistry::new();
    let first = registry
        .start(CaptureRequest {
            source: CaptureSource::Screen,
            mode: CaptureMode::Live,
            device_id: None,
            interval_ms: None,
            max_duration_s: Some(30),
            destination: FrameDestination::LocalOnly,
            retention: RetentionPolicy::Ephemeral,
            model_id: None,
        })
        .unwrap();
    registry.grant(&first.id).unwrap();
    assert_eq!(registry.stop_all("xeloxy exited"), 1);
    assert!(!registry.any_capturing());
}

#[tokio::test]
async fn an_analysis_without_images_is_refused() {
    let registry = ProviderRegistry::new();
    let error = analyze::analyze(
        &registry,
        &AnalyzeRequest {
            prompt: "what is this?".into(),
            images: vec![],
            model_id: None,
            source: None,
        },
    )
    .await
    .unwrap_err();
    assert!(matches!(error, AnalyzeError::BadImage { .. }));
}

#[tokio::test]
async fn an_analysis_without_a_usable_model_is_refused() {
    let registry = ProviderRegistry::new();
    let encoded = image::base64_encode(&tiny_png());
    let error = analyze::analyze(
        &registry,
        &AnalyzeRequest {
            prompt: "what is this?".into(),
            images: vec![encoded],
            model_id: None,
            source: None,
        },
    )
    .await
    .unwrap_err();
    assert!(matches!(error, AnalyzeError::NoUsableModel { .. }));
}

/// A consent that names a provider and says whether it runs here.
fn consent(provider_id: &str, local: bool) -> CaptureConsent {
    CaptureConsent {
        provider_id: provider_id.to_string(),
        provider: provider_id.to_string(),
        local,
        granted_at: 1,
        withdrawn_at: None,
    }
}

fn camera_request() -> CaptureRequest {
    CaptureRequest {
        source: CaptureSource::Camera,
        mode: CaptureMode::Snapshot,
        device_id: Some("cam-0".into()),
        interval_ms: None,
        max_duration_s: Some(30),
        destination: FrameDestination::LocalOnly,
        retention: RetentionPolicy::Ephemeral,
        model_id: None,
    }
}

fn registry_with_a_camera() -> CaptureRegistry {
    let mut registry = CaptureRegistry::new();
    registry.set_devices(vec![CaptureDevice {
        id: "cam-0".into(),
        label: "Logi C270".into(),
        kind: CaptureSource::Camera,
    }]);
    registry
}

#[test]
fn a_grant_records_where_the_frames_go() {
    let mut registry = registry_with_a_camera();
    let session = registry.start(camera_request()).unwrap();
    registry
        .grant_consent(&session.id, consent("nvidia-nim", false))
        .unwrap();
    let stored = registry.session(&session.id).unwrap();
    let recorded = stored.consent.as_ref().expect("the consent is recorded");
    assert_eq!(recorded.provider_id, "nvidia-nim");
    assert!(!recorded.local);
    assert!(recorded.is_live());
}

#[test]
fn a_local_provider_is_recorded_as_staying_on_this_machine() {
    let mut registry = registry_with_a_camera();
    let session = registry.start(camera_request()).unwrap();
    registry
        .grant_consent(&session.id, consent("ollama", true))
        .unwrap();
    let stored = registry.session(&session.id).unwrap();
    assert!(stored.consent.as_ref().unwrap().local);
}

#[test]
fn a_session_without_a_consent_may_not_send_frames() {
    let mut registry = registry_with_a_camera();
    let session = registry.start(camera_request()).unwrap();
    registry.grant(&session.id).unwrap();
    assert!(!registry.may_send(&session.id));
}

#[test]
fn a_session_with_a_live_consent_may_send_frames() {
    let mut registry = registry_with_a_camera();
    let session = registry.start(camera_request()).unwrap();
    registry
        .grant_consent(&session.id, consent("nvidia-nim", false))
        .unwrap();
    registry.grant(&session.id).unwrap();
    assert!(registry.may_send(&session.id));
}

#[test]
fn withdrawing_the_consent_stops_the_session_and_its_frames() {
    let mut registry = registry_with_a_camera();
    let session = registry.start(camera_request()).unwrap();
    registry
        .grant_consent(&session.id, consent("nvidia-nim", false))
        .unwrap();
    registry.grant(&session.id).unwrap();
    let withdrawn = registry.withdraw_consent(&session.id).unwrap();
    assert_eq!(withdrawn.state, CaptureState::Stopped);
    assert!(!withdrawn.consent.as_ref().unwrap().is_live());
    assert!(!registry.may_send(&session.id));
}

#[test]
fn withdrawing_a_consent_that_was_never_given_is_refused() {
    let mut registry = registry_with_a_camera();
    let session = registry.start(camera_request()).unwrap();
    assert_eq!(
        registry.withdraw_consent(&session.id).unwrap_err(),
        CaptureError::NoConsent
    );
}

#[test]
fn withdrawing_a_consent_twice_is_harmless() {
    let mut registry = registry_with_a_camera();
    let session = registry.start(camera_request()).unwrap();
    registry
        .grant_consent(&session.id, consent("nvidia-nim", false))
        .unwrap();
    registry.withdraw_consent(&session.id).unwrap();
    let again = registry.withdraw_consent(&session.id).unwrap();
    assert_eq!(again.state, CaptureState::Stopped);
}
