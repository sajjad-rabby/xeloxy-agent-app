//! Durable follow-up queue route and event-ordering checks.

mod common;

use std::time::Duration;

use axum::body::Body;
use axum::http::{Request, StatusCode};
use tower::ServiceExt;
use xeloxy_core::{AppEvent, EngineChoice};
use xeloxy_tasks::QueuedMessage;

use common::{
    get_json, install_fake_provider, post_json, response_json, test_state, FakeProvider,
    FAKE_MODEL_ID,
};

async fn delete_json(
    state: &std::sync::Arc<xeloxy_ui::state::AppState>,
    path: &str,
) -> (StatusCode, serde_json::Value) {
    let response = xeloxy_ui::router(state.clone())
        .oneshot(
            Request::delete(path)
                .body(Body::empty())
                .expect("the request is valid"),
        )
        .await
        .expect("the route answers");
    let status = response.status();
    let body = response_json(response).await;
    (status, body)
}

async fn wait_for_events(
    receiver: &mut tokio::sync::broadcast::Receiver<AppEvent>,
    run_id: &str,
) -> Vec<AppEvent> {
    let events = tokio::time::timeout(Duration::from_secs(15), async {
        let mut events = Vec::new();
        loop {
            let event = receiver.recv().await.expect("the event bus stays open");
            let matches_run = match &event {
                AppEvent::ChatDone { run_id: id } => id == run_id,
                AppEvent::ChatStarted { run_id: id, .. } => id == run_id,
                AppEvent::QueuedDone { run_id: id, .. } => id == run_id,
                _ => false,
            };
            if matches_run {
                let done = matches!(event, AppEvent::ChatDone { .. });
                events.push(event);
                if done {
                    return events;
                }
            }
        }
    })
    .await
    .expect("the queued run finishes");
    events
}

#[tokio::test]
async fn a_busy_conversation_admits_a_send_as_one_durable_queue_item() {
    let _vault_guard = xeloxy_security::test_support::vault_guard();
    let dir = tempfile::tempdir().expect("a temporary directory");
    let state = test_state(dir.path()).await;
    let conversation = state
        .sessions
        .read()
        .await
        .create(
            "Queued work",
            &state.paths.root().to_string_lossy(),
            None,
            None,
            EngineChoice::Rig,
        )
        .expect("the conversation is created");

    let _active = state
        .chat_cancels
        .try_register(&conversation.id, "run-active", "rig", 0)
        .await
        .expect("the first run owns the conversation");

    let (status, body) = post_json(
        &state,
        "/api/chat",
        serde_json::json!({
            "message": "Do this after the current turn.",
            "conversation": conversation.id,
            "delivery": "send",
            "run_id": "run-queued",
            "engine": "Rig",
        }),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "the follow-up is accepted: {body}");
    assert_eq!(body["ok"], true);
    assert_eq!(body["reply"]["queued"], true);
    assert_eq!(body["reply"]["delivery"], "queue");
    let item_id = body["reply"]["queue_item"]
        .as_str()
        .expect("the durable item has an id")
        .to_string();

    let queue = get_json(&state, &format!("/api/sessions/{}/queue", conversation.id)).await;
    assert_eq!(queue["items"].as_array().map(Vec::len), Some(1));
    assert_eq!(queue["items"][0]["id"], item_id);
    assert_eq!(queue["items"][0]["status"], "queued");
    assert_eq!(queue["items"][0]["delivery"], "queue");

    let (status, replay) = post_json(
        &state,
        "/api/chat",
        serde_json::json!({
            "message": "Do this after the current turn.",
            "conversation": conversation.id,
            "delivery": "send",
            "run_id": "run-queued",
            "engine": "Rig",
        }),
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(replay["reply"]["queue_item"], item_id);
    let queue = get_json(&state, &format!("/api/sessions/{}/queue", conversation.id)).await;
    assert_eq!(queue["items"].as_array().map(Vec::len), Some(1));

    let (status, removed) = delete_json(
        &state,
        &format!("/api/sessions/{}/queue/{item_id}", conversation.id),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{removed}");
    assert_eq!(removed["removed"], true);
    let queue = get_json(&state, &format!("/api/sessions/{}/queue", conversation.id)).await;
    assert_eq!(queue["items"].as_array().map(Vec::len), Some(0));
}

#[tokio::test]
async fn a_stop_advances_the_generation_and_refuses_a_stale_claim() {
    let _vault_guard = xeloxy_security::test_support::vault_guard();
    let dir = tempfile::tempdir().expect("a temporary directory");
    let state = test_state(dir.path()).await;
    let conversation = state
        .sessions
        .read()
        .await
        .create(
            "Generation fence",
            &state.paths.root().to_string_lossy(),
            None,
            None,
            EngineChoice::Rig,
        )
        .expect("the conversation is created");
    let _active = state
        .chat_cancels
        .try_register(&conversation.id, "run-active", "rig", 0)
        .await
        .expect("the run is admitted");

    let waiting = QueuedMessage::new(&conversation.id, "Wait", "queue", "run-waiting");
    state
        .store
        .put_queued_message(&waiting)
        .expect("the item is stored");
    let generation = state
        .store
        .queue_generation(&conversation.id)
        .expect("the generation is readable");
    assert_eq!(generation, 0);

    let (status, stopped) = post_json(
        &state,
        "/api/chat/cancel",
        serde_json::json!({ "conversation": conversation.id }),
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(stopped["stopped"], true);
    assert_eq!(
        state
            .store
            .queue_generation(&conversation.id)
            .expect("the generation is readable"),
        1
    );

    assert!(
        !state
            .store
            .claim_queued_message(&waiting.id, generation)
            .expect("the stale claim is checked"),
        "a claim made for the old generation is refused"
    );
    assert!(
        state
            .store
            .claim_queued_message(&waiting.id, 1)
            .expect("the current claim is checked"),
        "the item can be claimed under the current generation"
    );
}

#[tokio::test]
async fn a_successful_queued_run_is_terminal_before_chat_done() {
    let _vault_guard = xeloxy_security::test_support::vault_guard();
    let dir = tempfile::tempdir().expect("a temporary directory");
    let provider = FakeProvider::start().await;
    let state = test_state(dir.path()).await;
    install_fake_provider(&state, &provider).await;
    let conversation = state
        .sessions
        .read()
        .await
        .create(
            "Successful queue",
            &state.paths.root().to_string_lossy(),
            Some(FAKE_MODEL_ID.to_string()),
            None,
            EngineChoice::Rig,
        )
        .expect("the conversation is created");
    let mut events = state.bus.subscribe();

    let (status, body) = post_json(
        &state,
        "/api/chat",
        serde_json::json!({
            "message": "Answer through the fake provider.",
            "conversation": conversation.id,
            "delivery": "queue",
            "run_id": "run-queued-success",
            "model": FAKE_MODEL_ID,
            "engine": "Rig",
        }),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{body}");
    let item_id = body["reply"]["queue_item"]
        .as_str()
        .expect("the durable item has an id")
        .to_string();
    let seen = wait_for_events(&mut events, "run-queued-success").await;

    let queued_done = seen
        .iter()
        .position(
            |event| matches!(event, AppEvent::QueuedDone { item_id: id, .. } if id == &item_id),
        )
        .expect("the queue item is terminal");
    let chat_done = seen
        .iter()
        .position(|event| matches!(event, AppEvent::ChatDone { run_id } if run_id == "run-queued-success"))
        .expect("the run is closed");
    assert!(queued_done < chat_done, "QueuedDone must precede ChatDone");

    let queue = get_json(&state, &format!("/api/sessions/{}/queue", conversation.id)).await;
    assert_eq!(queue["items"][0]["status"], "completed");
}

#[tokio::test]
async fn an_early_queued_failure_is_terminal_before_chat_done() {
    let _vault_guard = xeloxy_security::test_support::vault_guard();
    let dir = tempfile::tempdir().expect("a temporary directory");
    let provider = FakeProvider::start().await;
    let state = test_state(dir.path()).await;
    install_fake_provider(&state, &provider).await;
    {
        let mut router = state.router.write().await;
        let mut model = provider.model_definition();
        model.effort_levels = vec!["low".to_string(), "high".to_string()];
        router.registry_mut().register_model(model);
    }
    let conversation = state
        .sessions
        .read()
        .await
        .create(
            "Rejected effort",
            &state.paths.root().to_string_lossy(),
            Some(FAKE_MODEL_ID.to_string()),
            None,
            EngineChoice::Rig,
        )
        .expect("the conversation is created");
    let mut events = state.bus.subscribe();

    let (status, body) = post_json(
        &state,
        "/api/chat",
        serde_json::json!({
            "message": "Use an effort this model does not accept.",
            "conversation": conversation.id,
            "delivery": "queue",
            "run_id": "run-queued-rejected",
            "model": FAKE_MODEL_ID,
            "effort": "unsupported",
            "engine": "Rig",
        }),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{body}");
    let item_id = body["reply"]["queue_item"]
        .as_str()
        .expect("the durable item has an id")
        .to_string();
    let seen = wait_for_events(&mut events, "run-queued-rejected").await;

    let queued_done = seen
        .iter()
        .position(
            |event| matches!(event, AppEvent::QueuedDone { item_id: id, .. } if id == &item_id),
        )
        .expect("the queue item is terminal");
    let chat_done = seen
        .iter()
        .position(|event| matches!(event, AppEvent::ChatDone { run_id } if run_id == "run-queued-rejected"))
        .expect("the run is closed");
    assert!(queued_done < chat_done, "QueuedDone must precede ChatDone");

    let queue = get_json(&state, &format!("/api/sessions/{}/queue", conversation.id)).await;
    assert_eq!(queue["items"][0]["status"], "failed");
    assert!(queue["items"][0]["reason"]
        .as_str()
        .expect("the failure has a reason")
        .contains("does not accept the effort level"));
}
