//! The UI's exact engine-session reverse lookup used by the trusted bridge.

mod common;

use common::test_state;
use xeloxy_tasks::EngineSession;

#[tokio::test]
async fn an_opencode_session_resolves_to_its_canonical_conversation() {
    let dir = tempfile::tempdir().expect("a temporary directory");
    let state = test_state(dir.path()).await;
    let conversation_id = {
        let sessions = state.sessions.read().await;
        sessions
            .create(
                "bridge owner",
                &dir.path().to_string_lossy(),
                None,
                None,
                xeloxy_core::EngineChoice::OpenCode,
            )
            .expect("the conversation is created")
            .id
    };

    {
        let sessions = state.sessions.read().await;
        sessions
            .put_engine_session(&EngineSession {
                conversation_id: conversation_id.clone(),
                engine: "opencode".to_string(),
                session_id: "ses_bridge_owner".to_string(),
                synced_messages: 0,
                created_at_ms: 1,
                last_used_ms: 1,
            })
            .expect("the binding is stored");
    }

    let sessions = state.sessions.read().await;
    assert_eq!(
        sessions
            .conversation_for_engine_session("opencode", "ses_bridge_owner")
            .as_deref(),
        Some(conversation_id.as_str())
    );
    assert_eq!(
        sessions
            .conversation_for_engine_session("opencode", "ses_unknown")
            .as_deref(),
        None
    );
}
