//! Route tests for the child-agent inventory, transcript, and stop APIs.

use std::sync::{Arc, Mutex};

use axum::body::Body;
use axum::http::Request;
use serde_json::{json, Value};
use tokio::io::AsyncWriteExt;
use tower::ServiceExt;
use xeloxy_core::{AppConfig, EngineChoice, XeloxyPaths};
use xeloxy_tasks::{Conversation, EngineSession, RunBinding, RunStatus};

use xeloxy_ui::state::AppState;

const PARENT: &str = "ses_parent";
const WORKSPACE: &str = r"E:\work";

/// A small OpenCode V2 server that serves the child-session contracts.
async fn spawn_canned_server(interrupted: Arc<Mutex<Vec<String>>>, fail_sessions: bool) -> u16 {
    let listener = tokio::net::TcpListener::bind(("127.0.0.1", 0))
        .await
        .expect("bind the canned server");
    let port = listener.local_addr().expect("address").port();

    tokio::spawn(async move {
        loop {
            let Ok((mut stream, _)) = listener.accept().await else {
                continue;
            };
            let mut request = Vec::new();
            let mut chunk = [0u8; 4096];
            let head_end = loop {
                let count = tokio::io::AsyncReadExt::read(&mut stream, &mut chunk)
                    .await
                    .unwrap_or(0);
                if count == 0 {
                    break request.len();
                }
                request.extend_from_slice(&chunk[..count]);
                if let Some(position) = request.windows(4).position(|part| part == b"\r\n\r\n") {
                    break position + 4;
                }
            };
            let head = String::from_utf8_lossy(&request[..head_end]).to_string();
            let mut lines = head.lines();
            let request_line = lines.next().unwrap_or_default();
            let mut parts = request_line.split_whitespace();
            let method = parts.next().unwrap_or_default().to_string();
            let target = parts.next().unwrap_or_default().to_string();
            let path = target.split('?').next().unwrap_or_default().to_string();
            let query = target
                .split_once('?')
                .map(|(_, query)| query)
                .unwrap_or_default();
            let content_length = head
                .lines()
                .find_map(|line| {
                    line.strip_prefix("content-length:")
                        .and_then(|value| value.trim().parse::<usize>().ok())
                })
                .unwrap_or(0);
            while request.len() < head_end + content_length {
                let count = tokio::io::AsyncReadExt::read(&mut stream, &mut chunk)
                    .await
                    .unwrap_or(0);
                if count == 0 {
                    break;
                }
                request.extend_from_slice(&chunk[..count]);
            }

            let (status, body) = match (method.as_str(), path.as_str()) {
                ("GET", "/api/session/active") => (
                    200,
                    json!({
                        "data": {
                            "ses_live": { "type": "running" },
                            "ses_grand": { "type": "running" }
                        }
                    })
                    .to_string(),
                ),
                ("GET", "/api/permission/request") | ("GET", "/api/form") => {
                    (200, json!({ "data": [] }).to_string())
                }
                ("GET", "/api/session") if fail_sessions => (
                    500,
                    json!({ "error": "the session store is unavailable" }).to_string(),
                ),
                ("GET", "/api/session") => {
                    let parent = query_value(query, "parentID");
                    let sessions = match parent.as_deref() {
                        Some(PARENT) => vec![
                            child_session("ses_current", PARENT, 100, Some("succeeded")),
                            child_session("ses_live", PARENT, 10, None),
                            child_session("ses_old", PARENT, 20, Some("succeeded")),
                            child_session("ses_foreign", "ses_other", 100, None),
                        ],
                        Some("ses_live") => {
                            vec![child_session("ses_grand", "ses_live", 15, None)]
                        }
                        _ => Vec::new(),
                    };
                    (200, json!({ "data": sessions, "cursor": {} }).to_string())
                }
                ("GET", "/api/session/ses_parent") => (
                    200,
                    json!({
                        "data": {
                            "id": PARENT,
                            "title": "Parent",
                            "location": { "directory": WORKSPACE },
                            "time": { "created": 1, "updated": 200 }
                        }
                    })
                    .to_string(),
                ),
                ("GET", "/api/session/ses_current/message") => (
                    200,
                    json!({
                        "data": [{
                            "role": "assistant",
                            "time": { "created": 101 },
                            "parts": [
                                { "type": "reasoning", "text": "private" },
                                { "type": "text", "text": "The review is complete." }
                            ]
                        }]
                    })
                    .to_string(),
                ),
                ("POST", "/api/session/ses_current/interrupt") => {
                    interrupted
                        .lock()
                        .expect("the interrupt log")
                        .push("ses_current".to_string());
                    (200, json!({ "interrupted": true }).to_string())
                }
                _ => (404, json!({ "error": "not found" }).to_string()),
            };

            let reason = if status == 200 { "OK" } else { "Error" };
            let response = format!(
                "HTTP/1.1 {status} {reason}\r\nContent-Type: application/json\r\n\
                 Content-Length: {}\r\nConnection: close\r\n\r\n{body}",
                body.len()
            );
            let _ = stream.write_all(response.as_bytes()).await;
            let _ = stream.shutdown().await;
        }
    });

    port
}

fn query_value(query: &str, name: &str) -> Option<String> {
    query.split('&').find_map(|entry| {
        let (key, value) = entry.split_once('=')?;
        (key == name).then(|| value.to_string())
    })
}

fn child_session(id: &str, parent_id: &str, created: u64, outcome: Option<&str>) -> Value {
    json!({
        "id": id,
        "parentID": parent_id,
        "agent": "Reviewer",
        "title": "Review the change",
        "location": { "directory": WORKSPACE },
        "outcome": outcome,
        "time": { "created": created, "updated": created }
    })
}

async fn state_on(port: u16, dir: &std::path::Path) -> Arc<AppState> {
    let paths = XeloxyPaths::new(dir.join("profile"));
    paths.ensure().expect("the profile paths are ready");
    let config = AppConfig {
        engine_port: port,
        engine_enabled: false,
        ..Default::default()
    };
    config.save(&paths).expect("the config is saved");
    let vault =
        xeloxy_security::test_support::test_vault("ui-subagent-routes", dir.join("vault-index"));
    Arc::new(
        AppState::bootstrap_with_vault(paths, vault)
            .await
            .expect("the state starts"),
    )
}

async fn state_with_parent(port: u16, dir: &std::path::Path) -> Arc<AppState> {
    let state = state_on(port, dir).await;
    let conversation = Conversation::new("Review", WORKSPACE, None, None, EngineChoice::OpenCode);
    state
        .store
        .put_conversation(&conversation)
        .expect("the conversation is stored");
    state
        .sessions
        .write()
        .await
        .put_engine_session(&EngineSession {
            conversation_id: conversation.id.clone(),
            engine: "opencode".to_string(),
            session_id: PARENT.to_string(),
            synced_messages: 0,
            created_at_ms: 1,
            last_used_ms: 200,
        })
        .expect("the engine session is stored");
    state
        .store
        .bind_run(&RunBinding {
            run_id: "run-current".to_string(),
            task_id: None,
            conversation_id: Some(conversation.id.clone()),
            engine: "opencode".to_string(),
            provider: None,
            model: None,
            effort: None,
            engine_session: Some(PARENT.to_string()),
            started_at_ms: 50,
            status: RunStatus::Succeeded,
            error: None,
            finished_at_ms: Some(200),
        })
        .expect("the run is stored");
    state
}

async fn json_body(response: axum::response::Response) -> Value {
    let bytes = axum::body::to_bytes(response.into_body(), 256 * 1024)
        .await
        .expect("the body is read");
    serde_json::from_slice(&bytes).expect("the body is JSON")
}

#[tokio::test]
async fn a_conversation_without_an_engine_session_has_no_children() {
    let _guard = xeloxy_security::test_support::vault_guard();
    let dir = tempfile::tempdir().expect("a temporary directory");
    let state = state_on(9, dir.path()).await;
    let conversation = Conversation::new(
        "No engine session",
        WORKSPACE,
        None,
        None,
        EngineChoice::OpenCode,
    );
    state
        .store
        .put_conversation(&conversation)
        .expect("the conversation is stored");

    let response = xeloxy_ui::router(state)
        .oneshot(
            Request::get(format!("/api/sessions/{}/children", conversation.id))
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .expect("the route answers");
    assert_eq!(response.status(), 200);
    let body = json_body(response).await;
    assert_eq!(body["ok"], true);
    assert_eq!(body["children"].as_array().map(Vec::len), Some(0));
}

#[tokio::test]
async fn owned_children_are_ordered_filtered_and_stopped_through_the_engine() {
    let _guard = xeloxy_security::test_support::vault_guard();
    let dir = tempfile::tempdir().expect("a temporary directory");
    let interrupted = Arc::new(Mutex::new(Vec::new()));
    let port = spawn_canned_server(interrupted.clone(), false).await;
    let state = state_with_parent(port, dir.path()).await;
    let conversation_id = state
        .store
        .list_conversations()
        .expect("the conversations are readable")
        .first()
        .expect("the conversation exists")
        .id
        .clone();

    let response = xeloxy_ui::router(state.clone())
        .oneshot(
            Request::get(format!("/api/sessions/{conversation_id}/children"))
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .expect("the route answers");
    assert_eq!(response.status(), 200);
    let body = json_body(response).await;
    let children = body["children"]
        .as_array()
        .expect("the children are listed");
    let ids = children
        .iter()
        .map(|child| child["id"].as_str().unwrap_or_default())
        .collect::<Vec<_>>();
    assert_eq!(ids, vec!["ses_current", "ses_live", "ses_grand"]);
    assert_eq!(children[0]["current_turn"], true);
    assert_eq!(children[1]["current_turn"], false);
    assert!(!ids.contains(&"ses_old"), "settled earlier work is hidden");
    assert!(!ids.contains(&"ses_foreign"), "an unowned child is hidden");

    let response = xeloxy_ui::router(state.clone())
        .oneshot(
            Request::get(format!(
                "/api/sessions/{conversation_id}/children/ses_current"
            ))
            .body(Body::empty())
            .unwrap(),
        )
        .await
        .expect("the route answers");
    assert_eq!(response.status(), 200);
    let body = json_body(response).await;
    assert_eq!(body["messages"][0]["role"], "assistant");
    assert_eq!(body["messages"][0]["content"], "The review is complete.");

    let response = xeloxy_ui::router(state.clone())
        .oneshot(
            Request::get(format!(
                "/api/sessions/{conversation_id}/children/ses_foreign"
            ))
            .body(Body::empty())
            .unwrap(),
        )
        .await
        .expect("the route answers");
    assert_eq!(response.status(), 404, "an unowned child is not exposed");

    let response = xeloxy_ui::router(state)
        .oneshot(
            Request::post(format!(
                "/api/sessions/{conversation_id}/children/ses_current/stop"
            ))
            .body(Body::empty())
            .unwrap(),
        )
        .await
        .expect("the route answers");
    assert_eq!(response.status(), 200);
    let body = json_body(response).await;
    assert_eq!(body["stopped"], true);
    assert_eq!(
        interrupted.lock().expect("the interrupt log").as_slice(),
        ["ses_current".to_string()],
        "the stop used the child's own interrupt contract"
    );
}

#[tokio::test]
async fn an_engine_failure_is_reported_as_a_bad_gateway() {
    let _guard = xeloxy_security::test_support::vault_guard();
    let dir = tempfile::tempdir().expect("a temporary directory");
    let interrupted = Arc::new(Mutex::new(Vec::new()));
    let port = spawn_canned_server(interrupted, true).await;
    let state = state_with_parent(port, dir.path()).await;
    let conversation_id = state
        .store
        .list_conversations()
        .expect("the conversations are readable")
        .first()
        .expect("the conversation exists")
        .id
        .clone();

    let response = xeloxy_ui::router(state)
        .oneshot(
            Request::get(format!("/api/sessions/{conversation_id}/children"))
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .expect("the route answers");
    assert_eq!(response.status(), 502);
    let body = json_body(response).await;
    assert_eq!(body["ok"], false);
    assert!(body["error"]
        .as_str()
        .is_some_and(|error| !error.is_empty()));
}
