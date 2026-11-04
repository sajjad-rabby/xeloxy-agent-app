//! A mock Slack service.
//!
//! The mock implements the subset of the Slack Web API that XELOXY uses, so
//! the connector can be tested end to end without a real workspace, a real
//! app or a network connection. It is also what the UI's "demo workspace"
//! mode talks to.
//!
//! The mock is deliberately strict: it checks the `Authorization` header and
//! answers `invalid_auth` when the token is missing, exactly like Slack.

use std::collections::HashMap;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};

use axum::extract::{Multipart, Query, State};
use axum::http::HeaderMap;
use axum::routing::{get, post};
use axum::{Json, Router};
use serde_json::{json, Value};

use crate::slack::api::{SlackChannel, SlackMessage, SlackUser};

/// A message the mock accepted.
#[derive(Debug, Clone)]
pub struct PostedMessage {
    pub channel: String,
    pub text: String,
    pub thread_ts: Option<String>,
}

/// A file the mock accepted.
#[derive(Debug, Clone)]
pub struct UploadedFile {
    pub channel: String,
    pub filename: String,
    pub size: usize,
}

/// The mutable state of the mock service.
#[derive(Clone, Default)]
pub struct MockSlackState {
    pub channels: Arc<Mutex<Vec<SlackChannel>>>,
    pub messages: Arc<Mutex<HashMap<String, Vec<SlackMessage>>>>,
    pub users: Arc<Mutex<HashMap<String, SlackUser>>>,
    pub posted: Arc<Mutex<Vec<PostedMessage>>>,
    pub uploaded: Arc<Mutex<Vec<UploadedFile>>>,
    pub revoked: Arc<Mutex<Vec<String>>>,
    /// When true, requests without a bearer token are rejected.
    pub require_auth: Arc<AtomicBool>,
    /// OAuth codes the mock will accept, mapped to the token it returns.
    pub oauth_codes: Arc<Mutex<HashMap<String, String>>>,
}

impl MockSlackState {
    /// A state pre-populated with one channel, one message and one user.
    pub fn seeded() -> Self {
        let state = Self::default();
        state.require_auth.store(true, Ordering::SeqCst);
        state.channels.lock().unwrap().push(SlackChannel {
            id: "C100".to_string(),
            name: "general".to_string(),
            is_private: false,
            is_archived: false,
            num_members: Some(3),
            topic: None,
        });
        state.messages.lock().unwrap().insert(
            "C100".to_string(),
            vec![SlackMessage {
                ts: "1700000000.000100".to_string(),
                text: "hello from the mock".to_string(),
                user: Some("U100".to_string()),
                bot_id: None,
                thread_ts: None,
                reply_count: Some(0),
                subtype: None,
            }],
        );
        state.users.lock().unwrap().insert(
            "U100".to_string(),
            SlackUser {
                id: "U100".to_string(),
                name: "sajjad".to_string(),
                real_name: Some("Sajjad".to_string()),
                is_bot: false,
                deleted: false,
                profile: None,
            },
        );
        state
    }

    /// Register an OAuth code the mock will accept.
    pub fn add_oauth_code(&self, code: &str, token: &str) {
        self.oauth_codes
            .lock()
            .unwrap()
            .insert(code.to_string(), token.to_string());
    }

    /// Every message the mock accepted.
    pub fn posted_messages(&self) -> Vec<PostedMessage> {
        self.posted.lock().unwrap().clone()
    }

    /// Every file the mock accepted.
    pub fn uploaded_files(&self) -> Vec<UploadedFile> {
        self.uploaded.lock().unwrap().clone()
    }

    /// Every token the mock revoked.
    pub fn revoked_tokens(&self) -> Vec<String> {
        self.revoked.lock().unwrap().clone()
    }
}

/// A running mock Slack service.
pub struct MockSlack {
    pub state: MockSlackState,
    pub base_url: String,
}

impl MockSlack {
    /// Start the mock on a random loopback port.
    pub async fn start() -> Self {
        Self::start_with(MockSlackState::seeded()).await
    }

    /// Start the mock with a specific state.
    pub async fn start_with(state: MockSlackState) -> Self {
        let app = router(state.clone());
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0")
            .await
            .expect("mock slack should bind a loopback port");
        let addr = listener.local_addr().expect("local addr");
        tokio::spawn(async move {
            let _ = axum::serve(listener, app).await;
        });
        Self {
            state,
            base_url: format!("http://{addr}"),
        }
    }

    /// The OAuth base URL of this mock.
    pub fn oauth_base(&self) -> String {
        self.base_url.clone()
    }
}

/// Build the router for the mock service.
pub fn router(state: MockSlackState) -> Router {
    Router::new()
        .route("/api/conversations.list", get(list_channels))
        .route("/api/conversations.history", get(channel_history))
        .route("/api/conversations.replies", get(thread_replies))
        .route("/api/users.info", get(users_info))
        .route("/api/chat.postMessage", post(post_message))
        .route("/api/files.upload", post(upload_file))
        .route("/api/oauth.v2.access", post(oauth_access))
        .route("/api/auth.revoke", post(auth_revoke))
        .with_state(state)
}

/// Reject the request when the mock requires a bearer token and none is set.
fn check_auth(state: &MockSlackState, headers: &HeaderMap) -> Option<Json<Value>> {
    if !state.require_auth.load(Ordering::SeqCst) {
        return None;
    }
    let token = headers
        .get("authorization")
        .and_then(|v| v.to_str().ok())
        .unwrap_or("");
    if token.starts_with("Bearer ") && token.len() > "Bearer ".len() {
        return None;
    }
    Some(Json(json!({"ok": false, "error": "invalid_auth"})))
}

async fn list_channels(
    State(state): State<MockSlackState>,
    headers: HeaderMap,
    Query(query): Query<HashMap<String, String>>,
) -> Json<Value> {
    if let Some(error) = check_auth(&state, &headers) {
        return error;
    }
    let limit = query
        .get("limit")
        .and_then(|v| v.parse::<usize>().ok())
        .unwrap_or(100);
    let channels = state.channels.lock().unwrap().clone();
    let channels: Vec<_> = channels.into_iter().take(limit).collect();
    Json(json!({"ok": true, "channels": channels}))
}

async fn channel_history(
    State(state): State<MockSlackState>,
    headers: HeaderMap,
    Query(query): Query<HashMap<String, String>>,
) -> Json<Value> {
    if let Some(error) = check_auth(&state, &headers) {
        return error;
    }
    let channel = query.get("channel").cloned().unwrap_or_default();
    let limit = query
        .get("limit")
        .and_then(|v| v.parse::<usize>().ok())
        .unwrap_or(100);
    let messages = state
        .messages
        .lock()
        .unwrap()
        .get(&channel)
        .cloned()
        .unwrap_or_default();
    let messages: Vec<_> = messages.into_iter().take(limit).collect();
    Json(json!({"ok": true, "messages": messages}))
}

async fn thread_replies(
    State(state): State<MockSlackState>,
    headers: HeaderMap,
    Query(query): Query<HashMap<String, String>>,
) -> Json<Value> {
    if let Some(error) = check_auth(&state, &headers) {
        return error;
    }
    let channel = query.get("channel").cloned().unwrap_or_default();
    let ts = query.get("ts").cloned().unwrap_or_default();
    let messages = state
        .messages
        .lock()
        .unwrap()
        .get(&channel)
        .cloned()
        .unwrap_or_default();
    let replies: Vec<_> = messages
        .into_iter()
        .filter(|m| m.thread_ts.as_deref() == Some(ts.as_str()))
        .collect();
    Json(json!({"ok": true, "messages": replies}))
}

async fn users_info(
    State(state): State<MockSlackState>,
    headers: HeaderMap,
    Query(query): Query<HashMap<String, String>>,
) -> Json<Value> {
    if let Some(error) = check_auth(&state, &headers) {
        return error;
    }
    let user = query.get("user").cloned().unwrap_or_default();
    match state.users.lock().unwrap().get(&user).cloned() {
        Some(user) => Json(json!({"ok": true, "user": user})),
        None => Json(json!({"ok": false, "error": "user_not_found"})),
    }
}

async fn post_message(
    State(state): State<MockSlackState>,
    headers: HeaderMap,
    body: String,
) -> Json<Value> {
    if let Some(error) = check_auth(&state, &headers) {
        return error;
    }
    let form = parse_form(&body);
    let channel = form.get("channel").cloned().unwrap_or_default();
    let text = form.get("text").cloned().unwrap_or_default();
    let thread_ts = form.get("thread_ts").cloned();

    let message = SlackMessage {
        ts: "1700000001.000200".to_string(),
        text: text.clone(),
        user: Some("U-BOT".to_string()),
        bot_id: Some("B-BOT".to_string()),
        thread_ts: thread_ts.clone(),
        reply_count: Some(0),
        subtype: None,
    };

    state.posted.lock().unwrap().push(PostedMessage {
        channel: channel.clone(),
        text,
        thread_ts,
    });

    Json(json!({"ok": true, "channel": channel, "message": message}))
}

async fn upload_file(
    State(state): State<MockSlackState>,
    headers: HeaderMap,
    mut multipart: Multipart,
) -> Json<Value> {
    if let Some(error) = check_auth(&state, &headers) {
        return error;
    }

    let mut channel = String::new();
    let mut filename = String::new();
    let mut size = 0usize;

    while let Ok(Some(field)) = multipart.next_field().await {
        let name = field.name().unwrap_or_default().to_string();
        if name == "channels" {
            channel = field.text().await.unwrap_or_default();
        } else if name == "file" {
            filename = field.file_name().unwrap_or("upload.bin").to_string();
            let data = field.bytes().await.unwrap_or_default();
            size = data.len();
        }
    }

    state.uploaded.lock().unwrap().push(UploadedFile {
        channel: channel.clone(),
        filename: filename.clone(),
        size,
    });

    Json(json!({
        "ok": true,
        "file": {"id": "F100", "name": filename, "title": filename, "size": size}
    }))
}

async fn oauth_access(State(state): State<MockSlackState>, body: String) -> Json<Value> {
    let form = parse_form(&body);
    let code = form.get("code").cloned().unwrap_or_default();
    let token = state.oauth_codes.lock().unwrap().get(&code).cloned();

    match token {
        Some(token) => Json(json!({
            "ok": true,
            "app_id": "A-MOCK",
            "access_token": token,
            "token_type": "bot",
            "scope": "channels:read,channels:history,users:read,team:read",
            "bot_user_id": "U-BOT",
            "team": {"id": "T-MOCK", "name": "Mock Workspace"},
            "authed_user": {"id": "U-OWNER", "scope": "channels:read,channels:history,users:read,team:read"},
            "is_enterprise_install": false
        })),
        None => Json(json!({"ok": false, "error": "invalid_code"})),
    }
}

async fn auth_revoke(State(state): State<MockSlackState>, headers: HeaderMap) -> Json<Value> {
    let token = headers
        .get("authorization")
        .and_then(|v| v.to_str().ok())
        .unwrap_or("")
        .trim_start_matches("Bearer ")
        .to_string();
    state.revoked.lock().unwrap().push(token);
    Json(json!({"ok": true, "revoked": true}))
}

/// Parse an `application/x-www-form-urlencoded` body.
fn parse_form(body: &str) -> HashMap<String, String> {
    body.split('&')
        .filter(|pair| !pair.is_empty())
        .filter_map(|pair| {
            let mut parts = pair.splitn(2, '=');
            let key = parts.next()?;
            let value = parts.next().unwrap_or_default();
            Some((url_decode(key), url_decode(value)))
        })
        .collect()
}

/// Decode a percent-encoded form value.
fn url_decode(value: &str) -> String {
    let bytes = value.as_bytes();
    let mut out: Vec<u8> = Vec::with_capacity(bytes.len());
    let mut index = 0;
    while index < bytes.len() {
        match bytes[index] {
            b'+' => {
                out.push(b' ');
                index += 1;
            }
            b'%' if index + 2 < bytes.len() => {
                let hex = std::str::from_utf8(&bytes[index + 1..index + 3]).unwrap_or("");
                match u8::from_str_radix(hex, 16) {
                    Ok(byte) => {
                        out.push(byte);
                        index += 3;
                    }
                    Err(_) => {
                        out.push(bytes[index]);
                        index += 1;
                    }
                }
            }
            byte => {
                out.push(byte);
                index += 1;
            }
        }
    }
    String::from_utf8_lossy(&out).to_string()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn form_parsing_handles_encoded_values() {
        let form = parse_form("channel=C123&text=hello%20world&empty=");
        assert_eq!(form.get("channel").unwrap(), "C123");
        assert_eq!(form.get("text").unwrap(), "hello world");
        assert_eq!(form.get("empty").unwrap(), "");
    }

    #[test]
    fn url_decode_handles_plus_and_percent() {
        assert_eq!(url_decode("a+b"), "a b");
        assert_eq!(url_decode("a%2Fb"), "a/b");
        assert_eq!(url_decode("plain"), "plain");
    }
}
