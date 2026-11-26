//! End-to-end checks for a chat that is answered successfully.

mod common;

use common::{install_fake_provider, post_json, test_state, FakeProvider, FAKE_MODEL_ID};
use xeloxy_core::AppEvent;
use xeloxy_tasks::RunStatus;

#[tokio::test]
async fn a_successful_chat_finishes_with_chat_done_as_the_final_run_event() {
    let _vault_guard = xeloxy_security::test_support::vault_guard();
    let dir = tempfile::tempdir().expect("a temporary directory");
    let provider = FakeProvider::start().await;
    let state = test_state(dir.path()).await;
    install_fake_provider(&state, &provider).await;

    let mut events = state.bus.subscribe();
    let (status, reply) = post_json(
        &state,
        "/api/chat",
        serde_json::json!({
            "message": "Answer through the fake provider.",
            "model": FAKE_MODEL_ID,
            "engine": "Rig",
            "run_id": "run-successful-chat",
        }),
    )
    .await;

    assert_eq!(status, 200, "the chat succeeds: {reply}");
    assert_eq!(reply["ok"], true);
    assert_eq!(reply["reply"]["reply"], "Fake provider answer.");
    assert_eq!(reply["reply"]["engine"], "rig");
    assert_eq!(provider.unary_requests(), 1);
    assert_eq!(provider.stream_requests(), 1);

    let run = state
        .store
        .run_binding("run-successful-chat")
        .expect("the run record is readable")
        .expect("the successful run is durable");
    assert_eq!(run.status, RunStatus::Succeeded);
    assert_eq!(run.engine, "rig");

    let mut received = Vec::new();
    while let Ok(event) = events.try_recv() {
        received.push(event);
    }
    assert!(
        received
            .iter()
            .any(|event| matches!(event, AppEvent::ChatDelta { .. })),
        "the answer arrived as a run event: {received:?}"
    );
    match received.last() {
        Some(AppEvent::ChatDone { run_id }) => assert_eq!(run_id, "run-successful-chat"),
        other => panic!("ChatDone was not the final event: {other:?}"),
    }
    assert!(
        events.try_recv().is_err(),
        "no event was published after ChatDone"
    );
}
