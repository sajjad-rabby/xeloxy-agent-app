//! Child-agent inventory, transcript, and stop routes.
//!
//! XELOXY owns the canonical conversation. The OpenCode engine owns the
//! session that serves it and the child sessions beneath it. This module is
//! the boundary between the two: a child is exposed only after its ancestry
//! and location have been checked against the recorded parent session.
//!
//! The traversal is deliberately bounded. A sidecar can have a very large
//! session graph, and the composer rail is not a database browser. Only a
//! fixed number of descendants and a fixed depth are considered, and every
//! list uses OpenCode's exact `parentID` filter.

use std::collections::{HashMap, HashSet, VecDeque};

use axum::extract::{Path, State};
use axum::http::StatusCode;
use axum::response::{IntoResponse, Response};
use axum::Json;
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use xeloxy_engine::client::{EngineClient, Location, Session};
use xeloxy_tasks::automation::RunStatus;
use xeloxy_tasks::EngineSession;

use crate::state::SharedState;

/// The engine whose sessions can have children.
const ENGINE_OPENCODE: &str = "opencode";

/// The largest number of descendants one inventory may contain.
const MAX_CHILDREN: usize = 48;

/// The deepest descendant that may be reached from the recorded parent.
const MAX_DEPTH: usize = 3;

/// The largest transcript page returned for one child.
const MAX_MESSAGES: u32 = 50;

/// The largest id accepted from a route.
const MAX_ID_CHARS: usize = 256;

/// A child session as the composer rail reads it.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ChildView {
    pub id: String,
    pub parent_id: String,
    pub agent: String,
    pub title: String,
    pub status: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub attention: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub outcome: Option<String>,
    pub created_at: u64,
    pub updated_at: u64,
    pub current_turn: bool,
    pub can_stop: bool,
    pub message_count: u64,
}

/// One readable message from a child transcript.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ChildMessage {
    pub role: String,
    pub content: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub created_at: Option<u64>,
}

/// The route parameter for a conversation.
#[derive(Debug, Clone, Deserialize)]
pub(crate) struct ConversationPath {
    conversation: String,
}

/// The route parameters for one child.
#[derive(Debug, Clone, Deserialize)]
pub(crate) struct ChildPath {
    conversation: String,
    child: String,
}

/// A verified parent conversation and its recorded engine session.
struct ParentContext {
    workspace: String,
    engine_session: EngineSession,
    latest_run_started_at_ms: Option<u64>,
    parent_run_is_running: bool,
}

/// The descendants found below one verified parent session.
struct Descendants {
    sessions: Vec<Session>,
    truncated: bool,
}

/// A failure that can be shown without leaking an engine secret.
#[derive(Debug)]
enum ChildApiError {
    BadRequest(String),
    NotFound(String),
    Engine(String),
}

impl IntoResponse for ChildApiError {
    fn into_response(self) -> Response {
        let (status, error) = match self {
            Self::BadRequest(message) => (StatusCode::BAD_REQUEST, message),
            Self::NotFound(message) => (StatusCode::NOT_FOUND, message),
            Self::Engine(message) => (StatusCode::BAD_GATEWAY, message),
        };
        (
            status,
            Json(json!({
                "ok": false,
                "error": error,
            })),
        )
            .into_response()
    }
}

/// List the child agents that belong to a canonical conversation.
pub(crate) async fn list(
    State(state): State<SharedState>,
    Path(path): Path<ConversationPath>,
) -> Response {
    match list_children(&state, &path.conversation).await {
        Ok((children, truncated)) => (
            StatusCode::OK,
            Json(json!({
                "ok": true,
                "children": children,
                "truncated": truncated,
            })),
        )
            .into_response(),
        Err(err) => err.into_response(),
    }
}

/// Read one owned child's transcript.
pub(crate) async fn detail(
    State(state): State<SharedState>,
    Path(path): Path<ChildPath>,
) -> Response {
    match child_detail(&state, &path.conversation, &path.child).await {
        Ok((child, messages)) => (
            StatusCode::OK,
            Json(json!({
                "ok": true,
                "child": child,
                "messages": messages,
            })),
        )
            .into_response(),
        Err(err) => err.into_response(),
    }
}

/// Stop one owned child through OpenCode's own interrupt contract.
///
/// This deliberately does not use the parent conversation's cancellation
/// path. The browser may stop a child while the parent run is still active,
/// and those are two different sessions on the engine.
pub(crate) async fn stop(
    State(state): State<SharedState>,
    Path(path): Path<ChildPath>,
) -> Response {
    match stop_child(&state, &path.conversation, &path.child).await {
        Ok(stopped) => (
            StatusCode::OK,
            Json(json!({
                "ok": true,
                "stopped": stopped,
            })),
        )
            .into_response(),
        Err(err) => err.into_response(),
    }
}

/// List the visible children of a conversation.
async fn list_children(
    state: &SharedState,
    conversation_id: &str,
) -> Result<(Vec<ChildView>, bool), ChildApiError> {
    validate_id(conversation_id)?;
    let parent = match resolve_parent(state, conversation_id).await? {
        Some(parent) => parent,
        None => return Ok((Vec::new(), false)),
    };
    let client = engine_client(state)?;
    let descendants = collect_descendants(&client, &parent).await?;
    let active = client
        .active_sessions()
        .await
        .map_err(|err| ChildApiError::Engine(engine_message("the active sessions", err)))?;
    let pending = pending_attention(&client, &descendants.sessions, &parent).await?;
    let views = child_views(
        &descendants.sessions,
        &active,
        &pending,
        parent.latest_run_started_at_ms,
        parent.parent_run_is_running,
    );
    let (visible, hidden_earlier) = partition_visible(views);
    Ok((visible, descendants.truncated || hidden_earlier))
}

/// Read one verified child's details and transcript.
async fn child_detail(
    state: &SharedState,
    conversation_id: &str,
    child_id: &str,
) -> Result<(ChildView, Vec<ChildMessage>), ChildApiError> {
    validate_id(conversation_id)?;
    validate_id(child_id)?;
    let parent = resolve_parent(state, conversation_id)
        .await?
        .ok_or_else(|| ChildApiError::NotFound("that child agent does not exist".to_string()))?;
    let client = engine_client(state)?;
    let descendants = collect_descendants(&client, &parent).await?;
    let owned = descendants
        .sessions
        .iter()
        .find(|session| session.id == child_id)
        .ok_or_else(|| ChildApiError::NotFound("that child agent does not exist".to_string()))?;

    let active = client
        .active_sessions()
        .await
        .map_err(|err| ChildApiError::Engine(engine_message("the active sessions", err)))?;
    let pending = pending_attention(&client, &descendants.sessions, &parent).await?;
    let views = child_views(
        &descendants.sessions,
        &active,
        &pending,
        parent.latest_run_started_at_ms,
        parent.parent_run_is_running,
    );
    let child = views
        .into_iter()
        .find(|view| view.id == child_id)
        .ok_or_else(|| ChildApiError::NotFound("that child agent does not exist".to_string()))?;

    let page = client
        .session_messages(owned.id.as_str(), Some(MAX_MESSAGES), None)
        .await
        .map_err(|err| ChildApiError::Engine(engine_message("the child transcript", err)))?;
    let messages = page
        .data
        .iter()
        .filter_map(normalize_message)
        .collect::<Vec<_>>();
    Ok((child, messages))
}

/// Stop one verified child.
async fn stop_child(
    state: &SharedState,
    conversation_id: &str,
    child_id: &str,
) -> Result<bool, ChildApiError> {
    validate_id(conversation_id)?;
    validate_id(child_id)?;
    let parent = resolve_parent(state, conversation_id)
        .await?
        .ok_or_else(|| ChildApiError::NotFound("that child agent does not exist".to_string()))?;
    let client = engine_client(state)?;
    let descendants = collect_descendants(&client, &parent).await?;
    if !descendants
        .sessions
        .iter()
        .any(|session| session.id == child_id)
    {
        return Err(ChildApiError::NotFound(
            "that child agent does not exist".to_string(),
        ));
    }

    client
        .interrupt(child_id)
        .await
        .map_err(|err| ChildApiError::Engine(engine_message("the child agent", err)))
}

/// Resolve a canonical conversation to its recorded OpenCode session.
async fn resolve_parent(
    state: &SharedState,
    conversation_id: &str,
) -> Result<Option<ParentContext>, ChildApiError> {
    let (workspace, engine_session) = {
        let sessions = state.sessions.read().await;
        let conversation = sessions.get(conversation_id).ok_or_else(|| {
            ChildApiError::NotFound("that conversation does not exist".to_string())
        })?;
        let engine_session = sessions.engine_session(conversation_id, ENGINE_OPENCODE);
        (conversation.workspace, engine_session)
    };
    let Some(engine_session) = engine_session else {
        return Ok(None);
    };

    let mut runs = state
        .store
        .runs_for_conversation(conversation_id)
        .map_err(|err| {
            ChildApiError::Engine(format!("the child-agent history is unavailable: {err}"))
        })?;
    runs.retain(|run| run.engine == ENGINE_OPENCODE);
    let latest = runs.last();
    Ok(Some(ParentContext {
        workspace,
        engine_session,
        latest_run_started_at_ms: latest.map(|run| run.started_at_ms),
        parent_run_is_running: latest
            .map(|run| run.status == RunStatus::Running)
            .unwrap_or(false),
    }))
}

/// Build an authenticated client for the local sidecar.
fn engine_client(state: &SharedState) -> Result<EngineClient, ChildApiError> {
    let dispatcher = xeloxy_engine::dispatcher_for(&state.engine).map_err(|err| {
        ChildApiError::Engine(format!("the OpenCode sidecar is unavailable: {err}"))
    })?;
    Ok(dispatcher.client().clone())
}

/// Walk the exact descendants of the recorded parent session.
async fn collect_descendants(
    client: &EngineClient,
    parent: &ParentContext,
) -> Result<Descendants, ChildApiError> {
    let root_id = parent.engine_session.session_id.as_str();
    let root = client
        .session(root_id)
        .await
        .map_err(|err| ChildApiError::Engine(engine_message("the parent agent session", err)))?;
    let Some(root) = root else {
        return Ok(Descendants {
            sessions: Vec::new(),
            truncated: false,
        });
    };

    let mut found = Vec::new();
    let mut seen = HashSet::from([root.id.clone()]);
    let mut queue = VecDeque::from([(root.id.clone(), 0usize)]);
    let mut truncated = false;

    while let Some((parent_id, depth)) = queue.pop_front() {
        let page = client
            .list_sessions_page(Some(parent_id.as_str()), Some(MAX_CHILDREN as u32), None)
            .await
            .map_err(|err| {
                ChildApiError::Engine(engine_message("the child-agent inventory", err))
            })?;
        if page.cursor.next.is_some() {
            truncated = true;
        }

        for child in page.data {
            if found.len() >= MAX_CHILDREN {
                truncated = true;
                break;
            }
            if seen.contains(&child.id) {
                continue;
            }
            /* The query is an exact filter, but the response is still checked.
            A server that ignored the filter must not be able to place an
            unrelated session below this conversation. */
            if child.parent_id.as_deref() != Some(parent_id.as_str()) {
                continue;
            }
            if !location_verified(root.location.as_ref(), child.location.as_ref()) {
                continue;
            }
            seen.insert(child.id.clone());
            found.push(child.clone());
            if depth < MAX_DEPTH {
                queue.push_back((child.id, depth + 1));
            }
        }
        if found.len() >= MAX_CHILDREN {
            truncated = true;
            break;
        }
    }

    Ok(Descendants {
        sessions: found,
        truncated,
    })
}

/// Check that a child was resolved in the same location as its parent.
///
/// A shared location key is required. If the parent has no location at all,
/// the exact parent id remains the ownership proof; if it has one, a child
/// with no comparable location is not accepted.
fn location_verified(parent: Option<&Location>, child: Option<&Location>) -> bool {
    let Some(parent) = parent else {
        return true;
    };
    let Some(child) = child else {
        return false;
    };

    let mut compared = false;
    if let (Some(parent), Some(child)) = (parent.directory.as_deref(), child.directory.as_deref()) {
        if !same_windows_path(parent, child) {
            return false;
        }
        compared = true;
    }
    if let (Some(parent), Some(child)) = (
        parent.workspace_id.as_deref(),
        child.workspace_id.as_deref(),
    ) {
        if parent != child {
            return false;
        }
        compared = true;
    }
    if let (Some(parent), Some(child)) = (
        parent.project.as_ref().map(|project| project.id.as_str()),
        child.project.as_ref().map(|project| project.id.as_str()),
    ) {
        if parent != child {
            return false;
        }
        compared = true;
    }
    compared
}

/// Compare two Windows paths without making case an accidental difference.
fn same_windows_path(left: &str, right: &str) -> bool {
    left.trim_end_matches(['\\', '/'])
        .eq_ignore_ascii_case(right.trim_end_matches(['\\', '/']))
}

/// Find the pending permission or form that belongs to each child.
async fn pending_attention(
    client: &EngineClient,
    sessions: &[Session],
    parent: &ParentContext,
) -> Result<HashMap<String, String>, ChildApiError> {
    let location = parent.workspace.trim();
    if !location.is_empty() {
        let permissions = client
            .permission_requests(location)
            .await
            .map_err(|err| ChildApiError::Engine(engine_message("the pending permissions", err)))?;
        let forms = client
            .question_requests(Some(location))
            .await
            .map_err(|err| ChildApiError::Engine(engine_message("the pending questions", err)))?;
        let mut pending = HashMap::new();
        for request in permissions {
            if let Some(session_id) = request.session_id {
                pending
                    .entry(session_id)
                    .or_insert_with(|| "permission".to_string());
            }
        }
        for request in forms {
            if let Some(session_id) = request.session_id {
                pending
                    .entry(session_id)
                    .or_insert_with(|| "answer".to_string());
            }
        }
        return Ok(pending);
    }

    /* A conversation without a workspace has no directory with which to ask
    for the global queues. Its own sessions are checked individually; the
    graph is still bounded by MAX_CHILDREN. */
    let mut pending = HashMap::new();
    for session in sessions.iter().filter(|session| session.outcome.is_none()) {
        let permissions = client
            .session_permissions(session.id.as_str())
            .await
            .map_err(|err| ChildApiError::Engine(engine_message("the pending permissions", err)))?;
        if permissions
            .iter()
            .any(|request| request.session_id.as_deref() == Some(session.id.as_str()))
        {
            pending.insert(session.id.clone(), "permission".to_string());
            continue;
        }
        let forms = client
            .session_forms(session.id.as_str())
            .await
            .map_err(|err| ChildApiError::Engine(engine_message("the pending questions", err)))?;
        if forms
            .iter()
            .any(|request| request.session_id.as_deref() == Some(session.id.as_str()))
        {
            pending.insert(session.id.clone(), "answer".to_string());
        }
    }
    Ok(pending)
}

/// Turn engine sessions into the rail's status model.
fn child_views(
    sessions: &[Session],
    active: &[String],
    pending: &HashMap<String, String>,
    latest_run_started_at_ms: Option<u64>,
    parent_run_is_running: bool,
) -> Vec<ChildView> {
    let active = active.iter().cloned().collect::<HashSet<_>>();
    sessions
        .iter()
        .map(|session| {
            let created_at = session_created_at_ms(session);
            let updated_at = session_updated_at_ms(session);
            let current_turn = latest_run_started_at_ms
                .map(|started| created_at >= started && created_at != 0)
                .unwrap_or(false);
            let outcome = session
                .outcome
                .as_deref()
                .map(str::trim)
                .filter(|outcome| !outcome.is_empty())
                .map(str::to_lowercase);
            let attention = pending.get(session.id.as_str()).cloned();
            let is_active = active.contains(&session.id);
            let status = if outcome.as_deref() == Some("failed") {
                "error"
            } else if outcome.as_deref() == Some("interrupted") {
                "stopped"
            } else if outcome.as_deref() == Some("succeeded") {
                "done"
            } else if attention.is_some() {
                "attention"
            } else if is_active || (current_turn && parent_run_is_running) {
                "working"
            } else {
                "done"
            };
            let can_stop = status == "working" || status == "attention";

            ChildView {
                id: session.id.clone(),
                parent_id: session.parent_id.clone().unwrap_or_default(),
                agent: session
                    .agent
                    .as_deref()
                    .map(str::trim)
                    .filter(|agent| !agent.is_empty())
                    .unwrap_or("Agent")
                    .to_string(),
                title: session
                    .title
                    .as_deref()
                    .map(str::trim)
                    .filter(|title| !title.is_empty())
                    .unwrap_or("Sub-agent task")
                    .to_string(),
                status: status.to_string(),
                attention,
                outcome,
                created_at,
                updated_at,
                current_turn,
                can_stop,
                message_count: 0,
            }
        })
        .collect()
}

/// Keep current-turn children first and hide settled earlier work.
fn partition_visible(views: Vec<ChildView>) -> (Vec<ChildView>, bool) {
    let mut current = Vec::new();
    let mut earlier = Vec::new();
    let mut hidden_earlier = false;
    for view in views {
        if view.current_turn {
            current.push(view);
        } else if view.status == "working" || view.status == "attention" {
            earlier.push(view);
        } else {
            hidden_earlier = true;
        }
    }
    current.extend(earlier);
    (current, hidden_earlier)
}

/// The creation time of an engine session, in milliseconds.
fn session_created_at_ms(session: &Session) -> u64 {
    session
        .time
        .as_ref()
        .map(|time| time.created.max(0.0) as u64)
        .unwrap_or(0)
}

/// The last update time of an engine session, in milliseconds.
fn session_updated_at_ms(session: &Session) -> u64 {
    session
        .time
        .as_ref()
        .map(|time| time.updated.max(0.0) as u64)
        .unwrap_or(0)
}

/// Normalize one of OpenCode's message shapes into readable transcript text.
fn normalize_message(value: &Value) -> Option<ChildMessage> {
    let role = value
        .get("role")
        .and_then(Value::as_str)
        .or_else(|| value.pointer("/info/role").and_then(Value::as_str))
        .or_else(|| value.pointer("/message/role").and_then(Value::as_str))
        .or_else(|| value.get("type").and_then(Value::as_str))
        .map(|role| match role {
            "user" => "user".to_string(),
            "assistant" => "assistant".to_string(),
            other => other.to_string(),
        })
        .unwrap_or_else(|| "event".to_string());

    let mut texts = Vec::new();
    if let Some(parts) = value.get("parts").and_then(Value::as_array) {
        for part in parts {
            let kind = part.get("type").and_then(Value::as_str).unwrap_or("text");
            if kind == "text" {
                if let Some(text) = part.get("text").and_then(Value::as_str) {
                    if !text.is_empty() {
                        texts.push(text.to_string());
                    }
                }
            }
        }
    }
    if texts.is_empty() {
        if let Some(content) = value.get("content").and_then(Value::as_array) {
            for part in content {
                if let Some(text) = part.get("text").and_then(Value::as_str) {
                    if !text.is_empty() {
                        texts.push(text.to_string());
                    }
                }
            }
        }
    }
    if texts.is_empty() {
        if let Some(text) = value
            .pointer("/message/parts/0/text")
            .and_then(Value::as_str)
            .or_else(|| value.pointer("/info/parts/0/text").and_then(Value::as_str))
            .or_else(|| value.get("text").and_then(Value::as_str))
        {
            if !text.is_empty() {
                texts.push(text.to_string());
            }
        }
    }
    if texts.is_empty() {
        return None;
    }

    let created_at = value
        .pointer("/time/created")
        .and_then(Value::as_f64)
        .or_else(|| value.get("created").and_then(Value::as_f64))
        .map(|created| created.max(0.0) as u64);
    Some(ChildMessage {
        role,
        content: texts.join("\n"),
        created_at,
    })
}

/// Reject an id that could not have come from either store.
fn validate_id(id: &str) -> Result<(), ChildApiError> {
    let id = id.trim();
    if id.is_empty() || id.len() > MAX_ID_CHARS {
        return Err(ChildApiError::BadRequest(
            "that agent id is not valid".to_string(),
        ));
    }
    if id
        .chars()
        .any(|character| character.is_control() || character.is_whitespace())
    {
        return Err(ChildApiError::BadRequest(
            "that agent id is not valid".to_string(),
        ));
    }
    Ok(())
}

/// Keep an engine error useful without exposing a credential or a stack.
fn engine_message(subject: &str, error: xeloxy_core::XeloxyError) -> String {
    format!("{subject} could not be read: {error}")
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn session(id: &str, parent_id: &str, created: u64, outcome: Option<&str>) -> Session {
        Session {
            id: id.to_string(),
            parent_id: Some(parent_id.to_string()),
            project_id: None,
            agent: Some("Reviewer".to_string()),
            model: None,
            cost: 0.0,
            title: Some("Review the change".to_string()),
            location: Some(Location {
                directory: Some(r"E:\work".to_string()),
                workspace_id: None,
                project: None,
            }),
            outcome: outcome.map(str::to_string),
            time: Some(xeloxy_engine::client::SessionTime {
                created: created as f64,
                updated: created as f64,
                idle: None,
                viewed: None,
                archived: None,
            }),
        }
    }

    #[test]
    fn current_turn_children_come_before_live_earlier_children() {
        let sessions = vec![
            session("old-live", "root", 10, None),
            session("old-done", "root", 20, Some("succeeded")),
            session("current", "root", 100, Some("succeeded")),
        ];
        let active = vec!["old-live".to_string()];
        let views = child_views(&sessions, &active, &HashMap::new(), Some(50), false);
        let (visible, hidden) = partition_visible(views);
        assert_eq!(
            visible
                .iter()
                .map(|view| view.id.as_str())
                .collect::<Vec<_>>(),
            vec!["current", "old-live"]
        );
        assert!(hidden, "the settled earlier child was hidden");
    }

    #[test]
    fn a_failed_outcome_is_an_error_and_a_pending_form_needs_attention() {
        let sessions = vec![
            session("failed", "root", 10, Some("failed")),
            session("waiting", "root", 20, None),
        ];
        let pending = HashMap::from([("waiting".to_string(), "answer".to_string())]);
        let views = child_views(&sessions, &[], &pending, None, false);
        assert_eq!(views[0].status, "error");
        assert_eq!(views[1].status, "attention");
        assert_eq!(views[1].attention.as_deref(), Some("answer"));
        assert!(views[1].can_stop);
    }

    #[test]
    fn a_child_in_another_location_is_not_owned() {
        let parent = Location {
            directory: Some(r"E:\work".to_string()),
            workspace_id: None,
            project: None,
        };
        let child = Location {
            directory: Some(r"E:\other".to_string()),
            workspace_id: None,
            project: None,
        };
        assert!(!location_verified(Some(&parent), Some(&child)));
        assert!(location_verified(Some(&parent), Some(&parent)));
    }

    #[test]
    fn transcript_parts_become_readable_messages() {
        let value = json!({
            "role": "assistant",
            "time": { "created": 42 },
            "parts": [
                { "type": "reasoning", "text": "private" },
                { "type": "text", "text": "hello" },
                { "type": "text", "text": "world" }
            ]
        });
        let message = normalize_message(&value).expect("the message is readable");
        assert_eq!(message.role, "assistant");
        assert_eq!(message.content, "hello\nworld");
        assert_eq!(message.created_at, Some(42));
    }
}
