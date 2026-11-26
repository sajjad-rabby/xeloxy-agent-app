//! Shared test fixtures for XELOXY UI integration tests.
#![allow(dead_code)]

use std::path::Path;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::Arc;

use axum::body::Body;
use axum::extract::State;
use axum::http::{Request, StatusCode};
use axum::response::{IntoResponse, Response};
use axum::routing::post;
use axum::Json;
use serde_json::{json, Value};
use tower::ServiceExt;
use xeloxy_core::{
    ApiStyle, AppConfig, CostTier, EngineChoice, ModelDefinition, ProviderDefinition, ProviderKind,
    RoutingMode, TaskClass, XeloxyPaths,
};
use xeloxy_security::CredentialVault;
use xeloxy_ui::state::AppState;

pub const FAKE_PROVIDER_ID: &str = "fake-openai";
pub const FAKE_MODEL_ID: &str = "fake-openai/fake-model";
pub const FAKE_API_KEY: &str = "fake-openai-test-key";

/// A deterministic OpenAI-compatible provider served from this machine.
pub struct FakeProvider {
    base_url: String,
    unary_requests: Arc<AtomicUsize>,
    stream_requests: Arc<AtomicUsize>,
    server: tokio::task::JoinHandle<()>,
}

impl FakeProvider {
    /// Start the provider on a loopback port chosen by the operating system.
    pub async fn start() -> Self {
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0")
            .await
            .expect("the fake provider binds a local port");
        let address = listener.local_addr().expect("the local address is known");
        let state = FakeProviderState {
            unary_requests: Arc::new(AtomicUsize::new(0)),
            stream_requests: Arc::new(AtomicUsize::new(0)),
        };
        let app = axum::Router::new()
            .route("/v1/chat/completions", post(completions))
            .with_state(state.clone());
        let server = tokio::spawn(async move {
            let _ = axum::serve(listener, app).await;
        });

        Self {
            base_url: format!("http://{address}/v1"),
            unary_requests: state.unary_requests,
            stream_requests: state.stream_requests,
            server,
        }
    }

    /// The base URL the provider definition uses.
    pub fn base_url(&self) -> &str {
        &self.base_url
    }

    /// The number of whole-response requests received.
    pub fn unary_requests(&self) -> usize {
        self.unary_requests.load(Ordering::SeqCst)
    }

    /// The number of streaming requests received.
    pub fn stream_requests(&self) -> usize {
        self.stream_requests.load(Ordering::SeqCst)
    }

    /// The provider definition registered in XELOXY's router.
    pub fn provider_definition(&self) -> ProviderDefinition {
        ProviderDefinition {
            id: FAKE_PROVIDER_ID.to_string(),
            name: "Fake OpenAI Provider".to_string(),
            kind: ProviderKind::SelfHosted,
            base_url: self.base_url.clone(),
            env_key: None,
            api_style: ApiStyle::OpenAiCompatible,
            docs_url: None,
            priority: 0,
            tags: vec!["test".to_string()],
            supports_vision: false,
            supports_tools: true,
            supports_streaming: true,
            local: false,
            voice_capable: false,
        }
    }

    /// The model registered in XELOXY's router.
    pub fn model_definition(&self) -> ModelDefinition {
        ModelDefinition {
            id: FAKE_MODEL_ID.to_string(),
            provider_id: FAKE_PROVIDER_ID.to_string(),
            model: "fake-model".to_string(),
            display_name: "Fake Model".to_string(),
            context_window: 8_192,
            cost_tier: CostTier::Free,
            ttft_ms: 1,
            capabilities: vec![TaskClass::Conversation],
            effort_levels: Vec::new(),
            voice_capable: false,
            tts_capable: false,
            stt_capable: false,
            local: false,
        }
    }
}

impl Drop for FakeProvider {
    fn drop(&mut self) {
        self.server.abort();
    }
}

#[derive(Clone)]
struct FakeProviderState {
    unary_requests: Arc<AtomicUsize>,
    stream_requests: Arc<AtomicUsize>,
}

/// Answer both Rig's readiness probe and a streaming chat turn.
async fn completions(State(state): State<FakeProviderState>, Json(body): Json<Value>) -> Response {
    let streaming = body.get("stream").and_then(Value::as_bool).unwrap_or(false);
    if streaming {
        state.stream_requests.fetch_add(1, Ordering::SeqCst);
        let chunk = json!({
            "id": "fake-completion",
            "object": "chat.completion.chunk",
            "created": 1,
            "model": "fake-model",
            "choices": [{
                "index": 0,
                "delta": {
                    "role": "assistant",
                    "content": "Fake provider answer."
                },
                "finish_reason": null,
            }],
        });
        let finished = json!({
            "id": "fake-completion",
            "object": "chat.completion.chunk",
            "created": 1,
            "model": "fake-model",
            "choices": [{
                "index": 0,
                "delta": {},
                "finish_reason": "stop",
            }],
        });
        let body = format!("data: {chunk}\n\ndata: {finished}\n\ndata: [DONE]\n\n");
        return (
            StatusCode::OK,
            [("content-type", "text/event-stream")],
            body,
        )
            .into_response();
    }

    state.unary_requests.fetch_add(1, Ordering::SeqCst);
    Json(json!({
        "id": "fake-completion",
        "object": "chat.completion",
        "created": 1,
        "model": "fake-model",
        "choices": [{
            "index": 0,
            "message": {
                "role": "assistant",
                "content": "OK",
            },
            "finish_reason": "stop",
        }],
        "usage": {
            "prompt_tokens": 1,
            "completion_tokens": 1,
            "total_tokens": 2,
        },
    }))
    .into_response()
}

/// The profile paths used by one test.
pub fn test_paths(dir: &Path) -> XeloxyPaths {
    XeloxyPaths::new(dir.join("profile"))
}

/// The isolated credential vault used by one test.
pub fn test_vault(dir: &Path) -> CredentialVault {
    xeloxy_security::test_support::test_vault("ui", dir.join("vault-index"))
}

/// Start the UI state for one test.
pub async fn test_state(dir: &Path) -> Arc<AppState> {
    Arc::new(
        AppState::bootstrap_with_vault(test_paths(dir), test_vault(dir))
            .await
            .expect("the state starts"),
    )
}

/// Register and connect the deterministic provider, then select it.
pub async fn install_fake_provider(state: &AppState, provider: &FakeProvider) {
    {
        let mut router = state.router.write().await;
        router
            .registry_mut()
            .register_provider(provider.provider_definition());
        router
            .registry_mut()
            .register_model(provider.model_definition());
        router
            .registry_mut()
            .connect(FAKE_PROVIDER_ID, Some(FAKE_API_KEY.to_string()))
            .expect("the fake provider connects");
    }

    let mut config = state.config.write().await;
    config.routing_mode = RoutingMode::Manual;
    config.preferred_model = Some(FAKE_MODEL_ID.to_string());
    config.engine_choice = EngineChoice::Rig;
}

/// Save a test configuration without changing the caller's profile defaults.
pub async fn save_config(config: &AppConfig, paths: &XeloxyPaths) {
    config.save(paths).expect("the test configuration is saved");
}

/// Make a GET request and decode its JSON body.
pub async fn get_json(state: &Arc<AppState>, path: &str) -> Value {
    let response = xeloxy_ui::router(state.clone())
        .oneshot(
            Request::get(path)
                .body(Body::empty())
                .expect("the request is valid"),
        )
        .await
        .expect("the route answers");
    assert_eq!(response.status(), StatusCode::OK, "GET {path}");
    response_json(response).await
}

/// Make a JSON POST request and decode its JSON body.
pub async fn post_json(state: &Arc<AppState>, path: &str, body: Value) -> (StatusCode, Value) {
    let response = xeloxy_ui::router(state.clone())
        .oneshot(
            Request::post(path)
                .header("content-type", "application/json")
                .body(Body::from(body.to_string()))
                .expect("the request is valid"),
        )
        .await
        .expect("the route answers");
    let status = response.status();
    let body = response_json(response).await;
    (status, body)
}

/// Decode one response body as JSON.
pub async fn response_json(response: axum::response::Response) -> Value {
    let bytes = axum::body::to_bytes(response.into_body(), 1024 * 1024)
        .await
        .expect("the response body is readable");
    serde_json::from_slice(&bytes).expect("the response body is JSON")
}
