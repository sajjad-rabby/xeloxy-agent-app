//! Contract tests for the authenticated loopback computer bridge.
//!
//! The bridge is the only path a model-facing computer call takes.  These
//! tests cover the authority it enforces rather than the pixels it returns:
//!
//! * the bearer token is checked before the broker is touched at all;
//! * the caller's scope is verified against the engine's own ancestry and
//!   XELOXY's durable conversation binding, not against the plugin's claim;
//! * a conversation can only ever reach its own lease;
//! * an observation is consumed once for a whole action batch.

mod common;

use std::collections::HashMap;
use std::sync::Arc;

use axum::body::Body;
use axum::extract::{Path, State};
use axum::http::{Request, StatusCode};
use axum::response::{IntoResponse, Response};
use axum::routing::get;
use axum::{Json, Router};
use serde_json::{json, Value};
use tower::ServiceExt;
use xeloxy_core::{EngineChoice, HardwareGate};
use xeloxy_engine::client::EngineClient;
use xeloxy_tasks::EngineSession;
use xeloxy_ui::computer_broker::{FakeAdapterCall, FakeComputerAdapter};
use xeloxy_ui::state::AppState;

const ADAPTER: &str = "fake-windows";

const ROOT: &str = "ses_root";
const CHILD: &str = "ses_child";
const OTHER_ROOT: &str = "ses_other_root";

/// The stub sidecar's session table.
#[derive(Clone, Default)]
struct StubSessions {
    sessions: Arc<HashMap<String, (Option<String>, String)>>,
}

impl StubSessions {
    fn with(sessions: Vec<(&str, Option<&str>, &str)>) -> Self {
        let table = sessions
            .into_iter()
            .map(|(id, parent, title)| {
                (id.to_owned(), (parent.map(str::to_owned), title.to_owned()))
            })
            .collect();
        Self {
            sessions: Arc::new(table),
        }
    }
}

/// `GET /api/session/{id}` — the only sidecar route the bridge needs.
async fn stub_session(State(stub): State<StubSessions>, Path(id): Path<String>) -> Response {
    match stub.sessions.get(&id) {
        Some((parent, title)) => Json(json!({
            "data": {
                "id": id,
                "parentID": parent,
                "title": title,
            }
        }))
        .into_response(),
        None => (StatusCode::NOT_FOUND, "no such session").into_response(),
    }
}

/// Start the stub sidecar and return the port it listens on.
async fn start_stub(stub: StubSessions) -> u16 {
    let app = Router::new()
        .route("/api/session/{id}", get(stub_session))
        .with_state(stub);
    let listener = tokio::net::TcpListener::bind(("127.0.0.1", 0))
        .await
        .expect("the stub sidecar binds a port");
    let port = listener
        .local_addr()
        .expect("the stub sidecar has an address")
        .port();
    tokio::spawn(async move {
        let _ = axum::serve(listener, app).await;
    });
    port
}

/// Everything one test needs.
struct Harness {
    state: Arc<AppState>,
    adapter: Arc<FakeComputerAdapter>,
    _dir: tempfile::TempDir,
}

/// Build a harness whose sidecar answers with the given sessions.
async fn harness(sessions: Vec<(&str, Option<&str>, &str)>) -> Harness {
    let dir = tempfile::tempdir().expect("a temporary directory");
    let adapter = Arc::new(FakeComputerAdapter::new(ADAPTER));
    let state = Arc::new(
        AppState::bootstrap_with_vault_and_gate_and_computer(
            common::test_paths(dir.path()),
            common::test_vault(dir.path()),
            HardwareGate::new(),
            adapter.clone(),
        )
        .await
        .expect("the state starts"),
    );
    let port = start_stub(StubSessions::with(sessions)).await;
    state
        .computer_bridge
        .use_client(EngineClient::new(format!("http://127.0.0.1:{port}")))
        .await;
    Harness {
        state,
        adapter,
        _dir: dir,
    }
}

/// Bind one engine session to one conversation.
async fn bind(harness: &Harness, conversation_id: &str, session_id: &str) {
    let sessions = harness.state.sessions.read().await;
    sessions
        .put_engine_session(&EngineSession {
            conversation_id: conversation_id.to_owned(),
            engine: "opencode".to_owned(),
            session_id: session_id.to_owned(),
            synced_messages: 0,
            created_at_ms: 1,
            last_used_ms: 1,
        })
        .expect("the binding is stored");
}

/// Create one conversation.
async fn conversation(harness: &Harness, title: &str) -> String {
    let sessions = harness.state.sessions.read().await;
    sessions
        .create(
            title,
            &harness.state.paths.root().to_string_lossy(),
            None,
            None,
            EngineChoice::OpenCode,
        )
        .expect("the conversation is created")
        .id
}

/// Build one bridge envelope.
fn envelope(
    operation: &str,
    session_id: &str,
    canonical_root: &str,
    parent: Option<&str>,
    arguments: Value,
) -> Value {
    let mut trusted = json!({
        "session_id": session_id,
        "canonical_root_session_id": canonical_root,
    });
    if let Some(parent) = parent {
        trusted["parent_session_id"] = json!(parent);
    }
    json!({
        "protocol": "xeloxy.computer-use/1",
        "operation": operation,
        "trusted_scope": trusted,
        "arguments": arguments,
    })
}

/// Make one bridge call with the bridge's own bearer token.
async fn call(harness: &Harness, body: Value) -> (StatusCode, Value) {
    let token = harness.state.computer_bridge.token().to_owned();
    call_with_token(harness, &token, body).await
}

/// Make one bridge call with a specific bearer token.
async fn call_with_token(harness: &Harness, token: &str, body: Value) -> (StatusCode, Value) {
    let response = xeloxy_ui::router(harness.state.clone())
        .oneshot(
            Request::post(xeloxy_ui::computer_bridge::BRIDGE_PATH)
                .header("authorization", format!("Bearer {token}"))
                .header("content-type", "application/json")
                .body(Body::from(body.to_string()))
                .expect("the request is valid"),
        )
        .await
        .expect("the route answers");
    let status = response.status();
    let bytes = axum::body::to_bytes(response.into_body(), 4 * 1024 * 1024)
        .await
        .expect("the response body is readable");
    let value = serde_json::from_slice(&bytes).unwrap_or(Value::Null);
    (status, value)
}

/// The text of the first content part of an answer.
fn answer_text(body: &Value) -> &str {
    body["content"][0]["text"].as_str().unwrap_or_default()
}

/// The error code of a failed call.
fn error_code(body: &Value) -> &str {
    body["error"]["code"].as_str().unwrap_or_default()
}

#[tokio::test]
async fn an_unauthenticated_call_is_refused_before_the_broker_is_touched() {
    let harness = harness(vec![(ROOT, None, "Root")]).await;
    let chat = conversation(&harness, "Owner").await;
    bind(&harness, &chat, ROOT).await;

    let request = envelope("computer_discover", ROOT, ROOT, None, json!({}));

    /* No credential at all. */
    let response = xeloxy_ui::router(harness.state.clone())
        .oneshot(
            Request::post(xeloxy_ui::computer_bridge::BRIDGE_PATH)
                .header("content-type", "application/json")
                .body(Body::from(request.to_string()))
                .expect("the request is valid"),
        )
        .await
        .expect("the route answers");
    assert_eq!(response.status(), StatusCode::UNAUTHORIZED);

    /* The wrong credential. */
    let (status, body) = call_with_token(&harness, "not-the-token", request.clone()).await;
    assert_eq!(status, StatusCode::UNAUTHORIZED);
    assert_eq!(error_code(&body), "bridge_unauthorized");

    /* A credential of the right shape but the wrong case. */
    let real = harness.state.computer_bridge.token().to_owned();
    let (status, _) = call_with_token(&harness, &real.to_uppercase(), request).await;
    assert_eq!(status, StatusCode::UNAUTHORIZED);

    assert!(
        harness.adapter.calls().is_empty(),
        "the broker was reached before the bearer was checked"
    );
}

#[tokio::test]
async fn a_verified_scope_reaches_the_broker() {
    let harness = harness(vec![(ROOT, None, "Root"), (CHILD, Some(ROOT), "Child")]).await;
    let chat = conversation(&harness, "Owner").await;
    /* A conversation has one engine session.  The child is not bound
     * separately: it inherits the conversation's authority through the
     * ancestry the bridge verifies for itself. */
    bind(&harness, &chat, ROOT).await;

    let (status, body) = call(
        &harness,
        envelope("computer_discover", ROOT, ROOT, None, json!({})),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "the answer was {body}");
    let text = answer_text(&body);
    assert!(text.contains("notepad"), "the app list was {text}");
    assert!(text.contains("paint"), "the app list was {text}");

    /* The child reaches the same conversation's authority. */
    let (status, body) = call(
        &harness,
        envelope("computer_discover", CHILD, ROOT, Some(ROOT), json!({})),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "the answer was {body}");
    assert!(answer_text(&body).contains("notepad"));
}

#[tokio::test]
async fn an_unknown_session_is_refused() {
    let harness = harness(vec![(ROOT, None, "Root")]).await;
    let chat = conversation(&harness, "Owner").await;
    bind(&harness, &chat, ROOT).await;

    let (status, body) = call(
        &harness,
        envelope(
            "computer_discover",
            "ses_does_not_exist",
            ROOT,
            None,
            json!({}),
        ),
    )
    .await;
    assert_eq!(status, StatusCode::FORBIDDEN, "the answer was {body}");
    assert_eq!(error_code(&body), "session_unknown");
}

#[tokio::test]
async fn a_claimed_root_or_parent_outside_the_verified_chain_is_refused() {
    let harness = harness(vec![(ROOT, None, "Root"), (CHILD, Some(ROOT), "Child")]).await;
    let chat = conversation(&harness, "Owner").await;
    bind(&harness, &chat, ROOT).await;

    /* The plugin claims a root that the engine's ancestry does not hold. */
    let (status, body) = call(
        &harness,
        envelope(
            "computer_discover",
            CHILD,
            "ses_invented_root",
            Some(ROOT),
            json!({}),
        ),
    )
    .await;
    assert_eq!(status, StatusCode::FORBIDDEN, "the answer was {body}");
    assert_eq!(error_code(&body), "session_unknown");

    /* The plugin claims a parent that is not in the ancestry. */
    let (status, body) = call(
        &harness,
        envelope(
            "computer_discover",
            CHILD,
            ROOT,
            Some("ses_invented_parent"),
            json!({}),
        ),
    )
    .await;
    assert_eq!(status, StatusCode::FORBIDDEN, "the answer was {body}");
    assert_eq!(error_code(&body), "session_unknown");

    /* A session that is not bound to any conversation has no authority. */
    let (status, body) = call(
        &harness,
        envelope(
            "computer_discover",
            "ses_unbound",
            "ses_unbound",
            None,
            json!({}),
        ),
    )
    .await;
    assert_eq!(status, StatusCode::FORBIDDEN, "the answer was {body}");
    assert_eq!(error_code(&body), "session_unknown");
}

#[tokio::test]
async fn a_conversation_never_reaches_another_conversations_lease() {
    let harness = harness(vec![(ROOT, None, "Root"), (OTHER_ROOT, None, "Other root")]).await;
    let first = conversation(&harness, "First").await;
    let second = conversation(&harness, "Second").await;
    bind(&harness, &first, ROOT).await;
    bind(&harness, &second, OTHER_ROOT).await;

    /* The first conversation takes the only lease. */
    let (status, body) = call(
        &harness,
        envelope(
            "computer_open",
            ROOT,
            ROOT,
            None,
            json!({ "app_id": "notepad", "purpose": "read the window" }),
        ),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "the answer was {body}");

    let observes_before = harness
        .adapter
        .calls()
        .into_iter()
        .filter(|call| matches!(call, FakeAdapterCall::Observe { .. }))
        .count();

    /* The second conversation may not observe the first one's window. */
    let (status, body) = call(
        &harness,
        envelope("computer_observe", OTHER_ROOT, OTHER_ROOT, None, json!({})),
    )
    .await;
    assert_eq!(status, StatusCode::FORBIDDEN, "the answer was {body}");
    assert_eq!(error_code(&body), "session_unknown");

    let observes_after = harness
        .adapter
        .calls()
        .into_iter()
        .filter(|call| matches!(call, FakeAdapterCall::Observe { .. }))
        .count();
    assert_eq!(
        observes_after, observes_before,
        "the second conversation observed a window it does not own"
    );
}

#[tokio::test]
async fn a_batch_consumes_the_observation_once() {
    let harness = harness(vec![(ROOT, None, "Root")]).await;
    let chat = conversation(&harness, "Owner").await;
    bind(&harness, &chat, ROOT).await;

    let (status, body) = call(
        &harness,
        envelope(
            "computer_open",
            ROOT,
            ROOT,
            None,
            json!({ "app_id": "notepad", "purpose": "read the window" }),
        ),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "the answer was {body}");

    let (status, body) = call(
        &harness,
        envelope("computer_observe", ROOT, ROOT, None, json!({})),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "the answer was {body}");
    let text = answer_text(&body).to_owned();
    let observation_id = text
        .split("Observation ")
        .nth(1)
        .and_then(|rest| rest.split('.').next())
        .expect("the answer names the observation")
        .trim()
        .to_owned();
    assert!(!observation_id.is_empty(), "the answer was {text}");

    /* One batch of two actions against one observation. */
    let (status, body) = call(
        &harness,
        envelope(
            "computer_act",
            ROOT,
            ROOT,
            None,
            json!({
                "observation_id": observation_id,
                "actions": [
                    { "type": "click", "x": 10, "y": 20 },
                    { "type": "type", "text": "hello" },
                ],
            }),
        ),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "the answer was {body}");
    assert!(
        answer_text(&body).contains("Applied 2"),
        "the answer was {}",
        answer_text(&body)
    );

    let acts = harness
        .adapter
        .calls()
        .into_iter()
        .filter_map(|call| match call {
            FakeAdapterCall::Act { actions, .. } => Some(actions),
            _ => None,
        })
        .collect::<Vec<_>>();
    assert_eq!(acts.len(), 1, "the batch was dispatched more than once");
    assert_eq!(acts[0].len(), 2, "the batch lost an action");

    /* The observation is spent: a second batch against it is refused. */
    let (status, body) = call(
        &harness,
        envelope(
            "computer_act",
            ROOT,
            ROOT,
            None,
            json!({
                "observation_id": observation_id,
                "action": { "type": "click", "x": 30, "y": 40 },
            }),
        ),
    )
    .await;
    assert_eq!(status, StatusCode::CONFLICT, "the answer was {body}");

    let acts = harness
        .adapter
        .calls()
        .into_iter()
        .filter(|call| matches!(call, FakeAdapterCall::Act { .. }))
        .count();
    assert_eq!(acts, 1, "a spent observation still dispatched an action");
}

#[tokio::test]
async fn a_model_cannot_name_a_lease_or_a_native_session() {
    let harness = harness(vec![(ROOT, None, "Root")]).await;
    let chat = conversation(&harness, "Owner").await;
    bind(&harness, &chat, ROOT).await;

    /* The arguments are closed: a lease id in the model input is refused
     * before the broker is asked to do anything. */
    let (status, body) = call(
        &harness,
        envelope(
            "computer_observe",
            ROOT,
            ROOT,
            None,
            json!({ "lease_id": "lease-invented" }),
        ),
    )
    .await;
    assert_eq!(status, StatusCode::BAD_REQUEST, "the answer was {body}");
    assert_eq!(error_code(&body), "invalid_arguments");

    /* The envelope is closed too. */
    let mut request = envelope("computer_discover", ROOT, ROOT, None, json!({}));
    request["trusted_scope"]["native_session_id"] = json!("native-invented");
    let (status, body) = call(&harness, request).await;
    assert_eq!(status, StatusCode::BAD_REQUEST, "the answer was {body}");
    assert_eq!(error_code(&body), "invalid_arguments");
}
