//! End-to-end checks for a chat that cannot be answered.

use std::sync::Arc;

use tower::ServiceExt;
use xeloxy_core::{AppEvent, XeloxyPaths};
use xeloxy_security::CredentialVault;
use xeloxy_tasks::RunStatus;
use xeloxy_ui::state::AppState;

fn test_paths(dir: &std::path::Path) -> XeloxyPaths {
    XeloxyPaths::new(dir.join("profile"))
}

fn test_vault(dir: &std::path::Path) -> CredentialVault {
    xeloxy_security::test_support::test_vault("ui", dir.join("vault-index"))
}

#[tokio::test]
async fn a_failed_chat_keeps_the_message_and_finishes_with_one_run_id() {
    let _guard = xeloxy_security::test_support::vault_guard();
    let dir = tempfile::tempdir().expect("a temporary directory");
    let state = Arc::new(
        AppState::bootstrap_with_vault(test_paths(dir.path()), test_vault(dir.path()))
            .await
            .expect("the state starts"),
    );
    let mut events = state.bus.subscribe();

    let app = xeloxy_ui::router(state.clone());
    let response = app
        .oneshot(
            axum::http::Request::post("/api/chat")
                .header("content-type", "application/json")
                .body(axum::body::Body::from(
                    serde_json::json!({
                        "message": "this request must fail",
                        "run_id": "run-failed-chat"
                    })
                    .to_string(),
                ))
                .unwrap(),
        )
        .await
        .unwrap();

    assert_eq!(response.status(), 502);
    let body = axum::body::to_bytes(response.into_body(), 64 * 1024)
        .await
        .unwrap();
    let reply: serde_json::Value = serde_json::from_slice(&body).unwrap();
    assert_eq!(reply["ok"], false);
    assert!(reply["error"]
        .as_str()
        .unwrap_or_default()
        .contains("engine"));

    let conversations = state
        .store
        .list_conversations()
        .expect("the conversations are readable");
    assert_eq!(conversations.len(), 1);
    let conversation = &conversations[0];
    let messages = state
        .store
        .messages(&conversation.id)
        .expect("the transcript is readable");
    assert_eq!(messages.len(), 2);
    assert_eq!(messages[0].role, "user");
    assert_eq!(messages[0].content, "this request must fail");
    assert_eq!(messages[1].role, "system");
    assert!(messages[1].content.contains("request failed"));

    let run = state
        .store
        .run_binding("run-failed-chat")
        .expect("the run record is readable")
        .expect("the failed run is durable");
    assert_eq!(
        run.conversation_id.as_deref(),
        Some(conversation.id.as_str())
    );
    assert_eq!(run.status, RunStatus::Failed);
    assert!(run.error.as_deref().unwrap_or_default().contains("engine"));
    assert!(run.finished_at_ms.is_some());

    let mut received = Vec::new();
    while let Ok(event) = events.try_recv() {
        let finished = matches!(&event, AppEvent::ChatDone { .. });
        received.push(event);
        if finished {
            break;
        }
    }
    assert!(
        received.len() >= 2,
        "the run published its state before it finished: {received:?}"
    );
    match received.last() {
        Some(AppEvent::ChatDone { run_id }) => assert_eq!(run_id, "run-failed-chat"),
        other => panic!("ChatDone was not the final event: {other:?}"),
    }
    assert!(
        events.try_recv().is_err(),
        "no event was published after ChatDone"
    );
}
