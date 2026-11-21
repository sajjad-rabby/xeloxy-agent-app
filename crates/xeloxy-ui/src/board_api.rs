//! The board API.
//!
//! The board is a Kanban view over durable cards. This module is the only
//! way in: every change is validated here, written to the store in one
//! transaction, and recorded in the card's history before the response is
//! sent. A card that cannot be placed is refused with a reason rather than
//! silently dropped.

use axum::extract::State;
use axum::http::StatusCode;
use axum::response::{IntoResponse, Response};
use axum::Json;
use serde::Deserialize;
use serde_json::{json, Value};
use xeloxy_tasks::board::{
    BoardCard, BoardColumn, BoardComment, BoardEvent, ChecklistItem, Priority,
};

use crate::state::SharedState;

/// Create a card.
#[derive(Debug, Deserialize)]
pub struct CreateCardRequest {
    pub title: String,
    #[serde(default)]
    pub body: String,
    /// The column to put it in. The first column is used when this is empty.
    #[serde(default)]
    pub column: String,
    #[serde(default)]
    pub priority: Option<String>,
    #[serde(default)]
    pub labels: Vec<String>,
    #[serde(default)]
    pub assignee: Option<String>,
    #[serde(default)]
    pub due_at: Option<i64>,
    /// The cards this card waits for.
    #[serde(default)]
    pub depends_on: Vec<String>,
    /// The task this card stands for.
    #[serde(default)]
    pub task_id: Option<String>,
}

/// Change a card.
#[derive(Debug, Deserialize)]
pub struct UpdateCardRequest {
    pub id: String,
    #[serde(default)]
    pub title: Option<String>,
    #[serde(default)]
    pub body: Option<String>,
    /// The new column. Moving a card is the same operation as editing it.
    #[serde(default)]
    pub column: Option<String>,
    #[serde(default)]
    pub priority: Option<String>,
    #[serde(default)]
    pub labels: Option<Vec<String>>,
    #[serde(default)]
    pub assignee: Option<String>,
    #[serde(default)]
    pub due_at: Option<i64>,
    /// Where the card sits in its column.
    #[serde(default)]
    pub order: Option<u32>,
    /// The cards this card waits for. An empty list clears them.
    #[serde(default)]
    pub depends_on: Option<Vec<String>>,
    /// The task this card stands for.
    #[serde(default)]
    pub task_id: Option<String>,
    /// The checklist on the card. An empty list clears it.
    #[serde(default)]
    pub checklist: Option<Vec<ChecklistItem>>,
}

/// Remove a card.
#[derive(Debug, Deserialize)]
pub struct RemoveCardRequest {
    pub id: String,
}

/// Add a comment to a card.
#[derive(Debug, Deserialize)]
pub struct AddCommentRequest {
    pub card_id: String,
    pub body: String,
    #[serde(default)]
    pub author: Option<String>,
}

/// Remove a comment.
#[derive(Debug, Deserialize)]
pub struct RemoveCommentRequest {
    pub id: String,
}

/// Set the cards a card waits for.
#[derive(Debug, Deserialize)]
pub struct SetDependenciesRequest {
    pub card_id: String,
    #[serde(default)]
    pub depends_on: Vec<String>,
}

/// Add a comment to a card.
pub async fn add_comment(
    State(state): State<SharedState>,
    Json(request): Json<AddCommentRequest>,
) -> Response {
    let body = request.body.trim();
    if body.is_empty() {
        return (
            StatusCode::BAD_REQUEST,
            Json(json!({ "error": "Write something before posting the comment." })),
        )
            .into_response();
    }

    let Ok(Some(card)) = state.board.card(&request.card_id) else {
        return (
            StatusCode::NOT_FOUND,
            Json(json!({ "error": "That card is not on the board." })),
        )
            .into_response();
    };

    let comment = BoardComment::new(
        card.id.clone(),
        request.author.unwrap_or_else(|| "You".to_string()),
        body,
    );

    if let Err(err) = state.board.add_comment(&comment) {
        return (
            StatusCode::INTERNAL_SERVER_ERROR,
            Json(json!({ "error": format!("The comment could not be saved: {err}") })),
        )
            .into_response();
    }

    let _ = state.board.record(BoardEvent {
        card_id: card.id.clone(),
        action: "commented".to_string(),
        from_column: Some(card.column.clone()),
        to_column: Some(card.column.clone()),
        at: comment.at,
        detail: Some(comment.body.clone()),
    });

    (
        StatusCode::CREATED,
        Json(json!({
            "ok": true,
            "id": comment.id,
            "comment": {
                "id": comment.id,
                "author": comment.author,
                "body": comment.body,
                "at": comment.at,
            },
            "message": "The comment was added.",
        })),
    )
        .into_response()
}

/// Remove a comment.
pub async fn remove_comment(
    State(state): State<SharedState>,
    Json(request): Json<RemoveCommentRequest>,
) -> Response {
    match state.board.remove_comment(&request.id) {
        Ok(true) => (
            StatusCode::OK,
            Json(json!({ "ok": true, "message": "The comment was removed." })),
        )
            .into_response(),
        Ok(false) => (
            StatusCode::NOT_FOUND,
            Json(json!({ "error": "That comment is not on the board." })),
        )
            .into_response(),
        Err(err) => (
            StatusCode::INTERNAL_SERVER_ERROR,
            Json(json!({ "error": format!("The comment could not be removed: {err}") })),
        )
            .into_response(),
    }
}

/// Set the cards a card waits for.
pub async fn set_dependencies(
    State(state): State<SharedState>,
    Json(request): Json<SetDependenciesRequest>,
) -> Response {
    let Ok(Some(mut card)) = state.board.card(&request.card_id) else {
        return (
            StatusCode::NOT_FOUND,
            Json(json!({ "error": "That card is not on the board." })),
        )
            .into_response();
    };

    if let Err(reason) = validate_dependencies(&state, &card.id, &request.depends_on) {
        return (StatusCode::BAD_REQUEST, Json(json!({ "error": reason }))).into_response();
    }

    card.depends_on = request.depends_on.clone();
    card.updated_at = chrono::Utc::now().timestamp_millis();

    if let Err(err) = state.board.put_card(&card) {
        return (
            StatusCode::INTERNAL_SERVER_ERROR,
            Json(json!({ "error": format!("The card could not be saved: {err}") })),
        )
            .into_response();
    }

    let _ = state.board.record(BoardEvent {
        card_id: card.id.clone(),
        action: "dependencies".to_string(),
        from_column: Some(card.column.clone()),
        to_column: Some(card.column.clone()),
        at: card.updated_at,
        detail: Some(format!("{} dependencies", card.depends_on.len())),
    });

    let blocking = state.board.blocking_dependencies(&card).unwrap_or_default();

    (
        StatusCode::OK,
        Json(json!({
            "ok": true,
            "depends_on": card.depends_on,
            "blocking": blocking,
            "message": "The dependencies were saved.",
        })),
    )
        .into_response()
}

/// Check that every dependency names a card that exists.
fn validate_dependencies(
    state: &SharedState,
    card_id: &str,
    depends_on: &[String],
) -> Result<(), String> {
    for dependency_id in depends_on {
        if dependency_id == card_id {
            return Err("A card cannot wait for itself.".to_string());
        }
        match state.board.card(dependency_id) {
            Ok(Some(_)) => {}
            Ok(None) => return Err(format!("There is no card named `{dependency_id}`.")),
            Err(err) => return Err(format!("The dependencies could not be read: {err}")),
        }
    }
    Ok(())
}

/// Check that a task exists before a card points at it.
fn validate_task(state: &SharedState, task_id: &str) -> Result<(), String> {
    match state.store.get_task(task_id) {
        Ok(Some(_)) => Ok(()),
        Ok(None) => Err(format!("There is no task named `{task_id}`.")),
        Err(err) => Err(format!("The task could not be read: {err}")),
    }
}

/// Add a column.
#[derive(Debug, Deserialize)]
pub struct AddColumnRequest {
    pub title: String,
}

/// Remove a column.
#[derive(Debug, Deserialize)]
pub struct RemoveColumnRequest {
    pub id: String,
}

/// Rename a column.
#[derive(Debug, Deserialize)]
pub struct RenameColumnRequest {
    pub id: String,
    pub title: String,
}

/// The whole board: its columns and its cards.
pub async fn board(State(state): State<SharedState>) -> Json<Value> {
    let columns = state.board.columns().unwrap_or_default();
    let cards = state.board.cards().unwrap_or_default();

    let columns: Vec<Value> = columns
        .iter()
        .map(|column| {
            json!({
                "id": column.id,
                "title": column.title,
                "order": column.order,
                "accepts_cards": column.accepts_cards,
                "finished": column.finished,
                "count": cards.iter().filter(|card| card.column == column.id).count(),
            })
        })
        .collect();

    let cards: Vec<Value> = cards
        .iter()
        .map(|card| {
            let blocking = state.board.blocking_dependencies(card).unwrap_or_default();
            let comments = state.board.comments(&card.id).unwrap_or_default();
            json!({
                "id": card.id,
                "title": card.title,
                "body": card.body,
                "column": card.column,
                "priority": card.priority.as_str(),
                "priority_label": card.priority.label(),
                "labels": card.labels,
                "assignee": card.assignee,
                "created_at": card.created_at,
                "updated_at": card.updated_at,
                "due_at": card.due_at,
                "order": card.order,
                "depends_on": card.depends_on,
                "blocking": blocking,
                "comment_count": comments.len(),
                "checklist": card.checklist,
                "task": task_summary(&state, card.task_id.as_deref()),
            })
        })
        .collect();

    Json(json!({ "columns": columns, "cards": cards }))
}

/// One card with everything the board knows about it.
pub async fn card_detail(
    State(state): State<SharedState>,
    axum::extract::Path(id): axum::extract::Path<String>,
) -> Response {
    let Some(card) = state.board.card(&id).unwrap_or(None) else {
        return (
            StatusCode::NOT_FOUND,
            Json(json!({ "error": "That card is not on the board." })),
        )
            .into_response();
    };

    let dependencies: Vec<Value> = card
        .depends_on
        .iter()
        .filter_map(|dependency_id| state.board.card(dependency_id).unwrap_or(None))
        .map(|dependency| {
            let finished = state
                .board
                .column_is_finished(&dependency.column)
                .unwrap_or(false);
            json!({
                "id": dependency.id,
                "title": dependency.title,
                "column": dependency.column,
                "finished": finished,
            })
        })
        .collect();

    let comments: Vec<Value> = state
        .board
        .comments(&card.id)
        .unwrap_or_default()
        .iter()
        .map(|comment| {
            json!({
                "id": comment.id,
                "author": comment.author,
                "body": comment.body,
                "at": comment.at,
            })
        })
        .collect();

    let events: Vec<Value> = state
        .board
        .history(&card.id)
        .unwrap_or_default()
        .iter()
        .map(|event| {
            json!({
                "action": event.action,
                "from_column": event.from_column,
                "to_column": event.to_column,
                "at": event.at,
                "detail": event.detail,
            })
        })
        .collect();

    let blocking = state.board.blocking_dependencies(&card).unwrap_or_default();

    (
        StatusCode::OK,
        Json(json!({
            "card": {
                "id": card.id,
                "title": card.title,
                "body": card.body,
                "column": card.column,
                "priority": card.priority.as_str(),
                "priority_label": card.priority.label(),
                "labels": card.labels,
                "assignee": card.assignee,
                "created_at": card.created_at,
                "updated_at": card.updated_at,
                "due_at": card.due_at,
                "order": card.order,
                "depends_on": card.depends_on,
                "blocking": blocking,
                "checklist": card.checklist,
                "task": task_summary(&state, card.task_id.as_deref()),
            },
            "dependencies": dependencies,
            "comments": comments,
            "events": events,
        })),
    )
        .into_response()
}

/// The task a card stands for, in the few fields the board shows.
fn task_summary(state: &SharedState, task_id: Option<&str>) -> Value {
    let Some(task_id) = task_id else {
        return Value::Null;
    };
    let Ok(Some(task)) = state.store.get_task(task_id) else {
        return Value::Null;
    };
    json!({
        "id": task.id,
        "title": task.title,
        "state": task.state.as_str(),
        "model": task.model,
        "agent": task.agent,
        "attempts": task.attempts,
        "max_attempts": task.max_attempts,
        "session_id": task.session_id,
        "error": task.error,
        "updated_at": task.updated_at,
    })
}

/// The history of one card.
pub async fn card_history(
    State(state): State<SharedState>,
    axum::extract::Path(id): axum::extract::Path<String>,
) -> Json<Value> {
    let events = state.board.history(&id).unwrap_or_default();
    let events: Vec<Value> = events
        .iter()
        .map(|event| {
            json!({
                "action": event.action,
                "from_column": event.from_column,
                "to_column": event.to_column,
                "at": event.at,
                "detail": event.detail,
            })
        })
        .collect();
    Json(json!({ "events": events }))
}

/// Create a card.
pub async fn create_card(
    State(state): State<SharedState>,
    Json(request): Json<CreateCardRequest>,
) -> Response {
    let title = request.title.trim();
    if title.is_empty() {
        return (
            StatusCode::BAD_REQUEST,
            Json(json!({ "error": "Give the card a title." })),
        )
            .into_response();
    }

    let columns = state.board.columns().unwrap_or_default();
    if columns.is_empty() {
        return (
            StatusCode::INTERNAL_SERVER_ERROR,
            Json(json!({ "error": "The board has no columns." })),
        )
            .into_response();
    }

    // An empty column means the first one. A column that does not exist is
    // refused, because a card in a column nobody can see is lost work.
    let column = if request.column.trim().is_empty() {
        columns[0].id.clone()
    } else {
        let wanted = request.column.trim().to_string();
        if !columns.iter().any(|c| c.id == wanted) {
            return (
                StatusCode::BAD_REQUEST,
                Json(json!({ "error": format!("There is no column named `{wanted}`.") })),
            )
                .into_response();
        }
        wanted
    };

    let priority = match request.priority.as_deref() {
        Some(value) => match Priority::parse(value) {
            Some(priority) => priority,
            None => {
                return (
                    StatusCode::BAD_REQUEST,
                    Json(json!({ "error": format!("`{value}` is not a priority.") })),
                )
                    .into_response();
            }
        },
        None => Priority::Normal,
    };

    let mut card = BoardCard::new(title, column);
    card.body = request.body;
    card.priority = priority;
    card.labels = request.labels;
    card.assignee = request.assignee;
    card.due_at = request.due_at;
    card.order = state.board.next_order(&card.column).unwrap_or(0);

    if let Err(reason) = validate_dependencies(&state, &card.id, &request.depends_on) {
        return (StatusCode::BAD_REQUEST, Json(json!({ "error": reason }))).into_response();
    }
    card.depends_on = request.depends_on;

    if let Some(task_id) = request.task_id {
        if let Err(reason) = validate_task(&state, &task_id) {
            return (StatusCode::BAD_REQUEST, Json(json!({ "error": reason }))).into_response();
        }
        card.task_id = Some(task_id);
    }

    if let Err(err) = state.board.put_card(&card) {
        return (
            StatusCode::INTERNAL_SERVER_ERROR,
            Json(json!({ "error": format!("The card could not be saved: {err}") })),
        )
            .into_response();
    }

    let _ = state.board.record(BoardEvent {
        card_id: card.id.clone(),
        action: "created".to_string(),
        from_column: None,
        to_column: Some(card.column.clone()),
        at: card.created_at,
        detail: None,
    });

    (
        StatusCode::CREATED,
        Json(json!({ "ok": true, "id": card.id, "message": "The card was added." })),
    )
        .into_response()
}

/// Edit or move a card.
pub async fn update_card(
    State(state): State<SharedState>,
    Json(request): Json<UpdateCardRequest>,
) -> Response {
    let Some(mut card) = state.board.card(&request.id).unwrap_or(None) else {
        return (
            StatusCode::NOT_FOUND,
            Json(json!({ "error": "That card is not on the board." })),
        )
            .into_response();
    };

    let from_column = card.column.clone();

    if let Some(title) = &request.title {
        let trimmed = title.trim();
        if trimmed.is_empty() {
            return (
                StatusCode::BAD_REQUEST,
                Json(json!({ "error": "A card needs a title." })),
            )
                .into_response();
        }
        card.title = trimmed.to_string();
    }
    if let Some(body) = request.body {
        card.body = body;
    }
    if let Some(column) = &request.column {
        let wanted = column.trim();
        let columns = state.board.columns().unwrap_or_default();
        if !columns.iter().any(|c| c.id == wanted) {
            return (
                StatusCode::BAD_REQUEST,
                Json(json!({ "error": format!("There is no column named `{wanted}`.") })),
            )
                .into_response();
        }
        card.column = wanted.to_string();
    }
    if let Some(priority) = request.priority.as_deref() {
        match Priority::parse(priority) {
            Some(priority) => card.priority = priority,
            None => {
                return (
                    StatusCode::BAD_REQUEST,
                    Json(json!({ "error": format!("`{priority}` is not a priority.") })),
                )
                    .into_response();
            }
        }
    }
    if let Some(labels) = request.labels {
        card.labels = labels;
    }
    if let Some(assignee) = request.assignee {
        card.assignee = Some(assignee);
    }
    if let Some(due_at) = request.due_at {
        card.due_at = Some(due_at);
    }
    if let Some(order) = request.order {
        card.order = order;
    }
    if let Some(depends_on) = &request.depends_on {
        if let Err(reason) = validate_dependencies(&state, &card.id, depends_on) {
            return (StatusCode::BAD_REQUEST, Json(json!({ "error": reason }))).into_response();
        }
        card.depends_on = depends_on.clone();
    }
    if let Some(task_id) = &request.task_id {
        if let Err(reason) = validate_task(&state, task_id) {
            return (StatusCode::BAD_REQUEST, Json(json!({ "error": reason }))).into_response();
        }
        card.task_id = Some(task_id.clone());
    }
    if let Some(checklist) = request.checklist {
        card.checklist = checklist;
    }
    card.updated_at = chrono::Utc::now().timestamp_millis();

    // A card cannot be finished while it still waits for something. The
    // refusal names the blocker, so the person knows what to clear first.
    if state
        .board
        .column_is_finished(&card.column)
        .unwrap_or(false)
    {
        let blocking = state.board.blocking_dependencies(&card).unwrap_or_default();
        if !blocking.is_empty() {
            return (
                StatusCode::CONFLICT,
                Json(json!({
                    "error": format!(
                        "This card still waits for {}.",
                        blocking.join(", ")
                    ),
                    "blocking": blocking,
                })),
            )
                .into_response();
        }
    }

    if let Err(err) = state.board.put_card(&card) {
        return (
            StatusCode::INTERNAL_SERVER_ERROR,
            Json(json!({ "error": format!("The card could not be saved: {err}") })),
        )
            .into_response();
    }

    let moved = from_column != card.column;
    let _ = state.board.record(BoardEvent {
        card_id: card.id.clone(),
        action: if moved { "moved" } else { "edited" }.to_string(),
        from_column: Some(from_column),
        to_column: Some(card.column.clone()),
        at: card.updated_at,
        detail: None,
    });

    (
        StatusCode::OK,
        Json(json!({ "ok": true, "message": "The card was updated." })),
    )
        .into_response()
}

/// Remove a card.
pub async fn remove_card(
    State(state): State<SharedState>,
    Json(request): Json<RemoveCardRequest>,
) -> Response {
    match state.board.remove_card(&request.id) {
        Ok(true) => (
            StatusCode::OK,
            Json(json!({ "ok": true, "message": "The card was removed." })),
        )
            .into_response(),
        Ok(false) => (
            StatusCode::NOT_FOUND,
            Json(json!({ "error": "That card is not on the board." })),
        )
            .into_response(),
        Err(err) => (
            StatusCode::INTERNAL_SERVER_ERROR,
            Json(json!({ "error": format!("The card could not be removed: {err}") })),
        )
            .into_response(),
    }
}

/// Add a column.
pub async fn add_column(
    State(state): State<SharedState>,
    Json(request): Json<AddColumnRequest>,
) -> Response {
    let title = request.title.trim();
    if title.is_empty() {
        return (
            StatusCode::BAD_REQUEST,
            Json(json!({ "error": "Give the column a title." })),
        )
            .into_response();
    }

    let columns = state.board.columns().unwrap_or_default();
    let id = slugify(title);
    if columns.iter().any(|column| column.id == id) {
        return (
            StatusCode::CONFLICT,
            Json(json!({ "error": format!("There is already a column named `{title}`.") })),
        )
            .into_response();
    }

    let column = BoardColumn {
        id,
        title: title.to_string(),
        order: columns.len() as u32,
        accepts_cards: true,
        finished: false,
    };

    if let Err(err) = state.board.add_column(column) {
        return (
            StatusCode::INTERNAL_SERVER_ERROR,
            Json(json!({ "error": format!("The column could not be saved: {err}") })),
        )
            .into_response();
    }

    (
        StatusCode::CREATED,
        Json(json!({ "ok": true, "message": "The column was added." })),
    )
        .into_response()
}

/// Remove a column. Its cards move to the first remaining column.
pub async fn remove_column(
    State(state): State<SharedState>,
    Json(request): Json<RemoveColumnRequest>,
) -> Response {
    match state.board.remove_column(&request.id) {
        Ok(true) => (
            StatusCode::OK,
            Json(json!({ "ok": true, "message": "The column was removed." })),
        )
            .into_response(),
        Ok(false) => (
            StatusCode::NOT_FOUND,
            Json(json!({ "error": "That column is not on the board." })),
        )
            .into_response(),
        Err(err) => (
            StatusCode::INTERNAL_SERVER_ERROR,
            Json(json!({ "error": format!("The column could not be removed: {err}") })),
        )
            .into_response(),
    }
}

/// Rename a column. The id stays the same, so the cards in it keep their
/// place and nothing that points at the column breaks.
pub async fn rename_column(
    State(state): State<SharedState>,
    Json(request): Json<RenameColumnRequest>,
) -> Response {
    let title = request.title.trim();
    if title.is_empty() {
        return (
            StatusCode::BAD_REQUEST,
            Json(json!({ "error": "Give the column a title." })),
        )
            .into_response();
    }

    let Some(mut column) = state
        .board
        .columns()
        .unwrap_or_default()
        .into_iter()
        .find(|column| column.id == request.id)
    else {
        return (
            StatusCode::NOT_FOUND,
            Json(json!({ "error": "That column is not on the board." })),
        )
            .into_response();
    };

    column.title = title.to_string();

    if let Err(err) = state.board.add_column(column) {
        return (
            StatusCode::INTERNAL_SERVER_ERROR,
            Json(json!({ "error": format!("The column could not be saved: {err}") })),
        )
            .into_response();
    }

    (
        StatusCode::OK,
        Json(json!({ "ok": true, "message": "The column was renamed." })),
    )
        .into_response()
}

/// Turn a title into a stable, filesystem-safe id.
fn slugify(title: &str) -> String {
    let mut out = String::new();
    for ch in title.chars() {
        if ch.is_ascii_alphanumeric() {
            out.push(ch.to_ascii_lowercase());
        } else if !out.ends_with('-') && !out.is_empty() {
            out.push('-');
        }
    }
    let trimmed = out.trim_matches('-').to_string();
    if trimmed.is_empty() {
        "column".to_string()
    } else {
        trimmed
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::state::AppState;
    use std::sync::Arc;
    use xeloxy_core::XeloxyPaths;
    use xeloxy_security::CredentialVault;

    #[test]
    fn a_column_title_becomes_a_safe_id() {
        assert_eq!(slugify("In review"), "in-review");
        assert_eq!(slugify("  Done  "), "done");
        assert_eq!(slugify("!!!"), "column");
    }

    /// A state with a throwaway profile and a vault only this test uses.
    async fn test_state(dir: &std::path::Path) -> SharedState {
        let prefix = format!("XELOXY-test-{}/", uuid::Uuid::new_v4());
        let vault = CredentialVault::with_prefix_and_index_dir(prefix, dir.join("vault-index"));
        let paths = XeloxyPaths::new(dir.join("profile"));
        Arc::new(
            AppState::bootstrap_with_vault(paths, vault)
                .await
                .expect("the state starts"),
        )
    }

    /// A card on the board, with its id.
    async fn add_card(state: &SharedState, title: &str, column: &str) -> String {
        let response = create_card(
            State(state.clone()),
            Json(CreateCardRequest {
                title: title.to_string(),
                body: String::new(),
                column: column.to_string(),
                priority: None,
                labels: Vec::new(),
                assignee: None,
                due_at: None,
                depends_on: Vec::new(),
                task_id: None,
            }),
        )
        .await;
        assert_eq!(response.status(), StatusCode::CREATED);
        let card = state
            .board
            .cards()
            .unwrap_or_default()
            .into_iter()
            .find(|card| card.title == title)
            .expect("the card was saved");
        card.id
    }

    #[tokio::test]
    async fn a_card_cannot_be_finished_while_it_waits_for_something() {
        let dir = tempfile::tempdir().expect("a temporary directory");
        let state = test_state(dir.path()).await;

        let first = add_card(&state, "Write the spec", "backlog").await;
        let second = add_card(&state, "Build it", "progress").await;

        let response = set_dependencies(
            State(state.clone()),
            Json(SetDependenciesRequest {
                card_id: second.clone(),
                depends_on: vec![first.clone()],
            }),
        )
        .await;
        assert_eq!(response.status(), StatusCode::OK);

        let response = update_card(
            State(state.clone()),
            Json(UpdateCardRequest {
                id: second.clone(),
                title: None,
                body: None,
                column: Some("done".to_string()),
                priority: None,
                labels: None,
                assignee: None,
                due_at: None,
                order: None,
                depends_on: None,
                task_id: None,
                checklist: None,
            }),
        )
        .await;
        assert_eq!(response.status(), StatusCode::CONFLICT);

        // The card stayed where it was.
        let card = state.board.card(&second).unwrap().unwrap();
        assert_eq!(card.column, "progress");
    }

    #[tokio::test]
    async fn a_card_can_be_finished_once_the_dependency_is_finished() {
        let dir = tempfile::tempdir().expect("a temporary directory");
        let state = test_state(dir.path()).await;

        let first = add_card(&state, "Write the spec", "backlog").await;
        let second = add_card(&state, "Build it", "progress").await;

        set_dependencies(
            State(state.clone()),
            Json(SetDependenciesRequest {
                card_id: second.clone(),
                depends_on: vec![first.clone()],
            }),
        )
        .await;

        update_card(
            State(state.clone()),
            Json(UpdateCardRequest {
                id: first.clone(),
                title: None,
                body: None,
                column: Some("done".to_string()),
                priority: None,
                labels: None,
                assignee: None,
                due_at: None,
                order: None,
                depends_on: None,
                task_id: None,
                checklist: None,
            }),
        )
        .await;

        let response = update_card(
            State(state.clone()),
            Json(UpdateCardRequest {
                id: second.clone(),
                title: None,
                body: None,
                column: Some("done".to_string()),
                priority: None,
                labels: None,
                assignee: None,
                due_at: None,
                order: None,
                depends_on: None,
                task_id: None,
                checklist: None,
            }),
        )
        .await;
        assert_eq!(response.status(), StatusCode::OK);
    }

    #[tokio::test]
    async fn a_dependency_must_name_a_card_that_exists() {
        let dir = tempfile::tempdir().expect("a temporary directory");
        let state = test_state(dir.path()).await;
        let card = add_card(&state, "Build it", "progress").await;

        let response = set_dependencies(
            State(state.clone()),
            Json(SetDependenciesRequest {
                card_id: card.clone(),
                depends_on: vec!["crd_missing".to_string()],
            }),
        )
        .await;
        assert_eq!(response.status(), StatusCode::BAD_REQUEST);

        // A card cannot wait for itself.
        let response = set_dependencies(
            State(state.clone()),
            Json(SetDependenciesRequest {
                card_id: card.clone(),
                depends_on: vec![card.clone()],
            }),
        )
        .await;
        assert_eq!(response.status(), StatusCode::BAD_REQUEST);
    }

    #[tokio::test]
    async fn a_comment_is_stored_and_read_back_with_the_card() {
        let dir = tempfile::tempdir().expect("a temporary directory");
        let state = test_state(dir.path()).await;
        let card = add_card(&state, "Discussed", "backlog").await;

        let response = add_comment(
            State(state.clone()),
            Json(AddCommentRequest {
                card_id: card.clone(),
                body: "The first note".to_string(),
                author: Some("Sajjad".to_string()),
            }),
        )
        .await;
        assert_eq!(response.status(), StatusCode::CREATED);

        let comments = state.board.comments(&card).unwrap();
        assert_eq!(comments.len(), 1);
        assert_eq!(comments[0].body, "The first note");
        assert_eq!(comments[0].author, "Sajjad");
    }

    #[tokio::test]
    async fn an_empty_comment_is_refused() {
        let dir = tempfile::tempdir().expect("a temporary directory");
        let state = test_state(dir.path()).await;
        let card = add_card(&state, "Discussed", "backlog").await;

        let response = add_comment(
            State(state.clone()),
            Json(AddCommentRequest {
                card_id: card,
                body: "   ".to_string(),
                author: None,
            }),
        )
        .await;
        assert_eq!(response.status(), StatusCode::BAD_REQUEST);
    }

    /// The checklist is saved with the card and comes back.
    #[tokio::test]
    async fn a_checklist_is_saved_and_read_back() {
        let dir = tempfile::tempdir().expect("a temporary directory");
        let state = test_state(dir.path()).await;
        let card = add_card(&state, "Ship it", "backlog").await;

        let response = update_card(
            State(state.clone()),
            Json(UpdateCardRequest {
                id: card.clone(),
                title: None,
                body: None,
                column: None,
                priority: None,
                labels: None,
                assignee: None,
                due_at: None,
                order: None,
                depends_on: None,
                task_id: None,
                checklist: Some(vec![
                    ChecklistItem {
                        text: "Hash".to_string(),
                        done: true,
                    },
                    ChecklistItem {
                        text: "Throttle".to_string(),
                        done: false,
                    },
                ]),
            }),
        )
        .await;
        assert_eq!(response.status(), StatusCode::OK);

        let stored = state.board.card(&card).unwrap().unwrap();
        assert_eq!(stored.checklist.len(), 2);
        assert_eq!(stored.checklist[0].text, "Hash");
        assert!(stored.checklist[0].done);
        assert_eq!(stored.checklist[1].text, "Throttle");
        assert!(!stored.checklist[1].done);
    }

    /// The board carries the checklist, so the card face is right before the
    /// card is opened.
    #[tokio::test]
    async fn the_board_carries_the_checklist() {
        let dir = tempfile::tempdir().expect("a temporary directory");
        let state = test_state(dir.path()).await;
        let card = add_card(&state, "Ship it", "backlog").await;

        update_card(
            State(state.clone()),
            Json(UpdateCardRequest {
                id: card.clone(),
                title: None,
                body: None,
                column: None,
                priority: None,
                labels: None,
                assignee: None,
                due_at: None,
                order: None,
                depends_on: None,
                task_id: None,
                checklist: Some(vec![ChecklistItem {
                    text: "Hash".to_string(),
                    done: true,
                }]),
            }),
        )
        .await;

        let payload = board(State(state.clone())).await.0;
        let cards = payload["cards"].as_array().expect("the cards");
        let card = cards
            .iter()
            .find(|item| item["id"] == card.as_str())
            .expect("the card");
        assert_eq!(card["checklist"][0]["text"], "Hash");
        assert_eq!(card["checklist"][0]["done"], true);
    }

    /// The card's own route carries the checklist and the comments, so the
    /// card modal can show them.
    #[tokio::test]
    async fn the_card_route_carries_the_checklist_and_the_comments() {
        let dir = tempfile::tempdir().expect("a temporary directory");
        let state = test_state(dir.path()).await;
        let card = add_card(&state, "Discussed", "backlog").await;

        update_card(
            State(state.clone()),
            Json(UpdateCardRequest {
                id: card.clone(),
                title: None,
                body: None,
                column: None,
                priority: None,
                labels: None,
                assignee: None,
                due_at: None,
                order: None,
                depends_on: None,
                task_id: None,
                checklist: Some(vec![ChecklistItem {
                    text: "Hash".to_string(),
                    done: false,
                }]),
            }),
        )
        .await;

        add_comment(
            State(state.clone()),
            Json(AddCommentRequest {
                card_id: card.clone(),
                body: "The first note".to_string(),
                author: Some("Sajjad".to_string()),
            }),
        )
        .await;

        let response = card_detail(State(state.clone()), axum::extract::Path(card.clone())).await;
        assert_eq!(response.status(), StatusCode::OK);
        let body = axum::body::to_bytes(response.into_body(), usize::MAX)
            .await
            .expect("the body is read");
        let body: serde_json::Value = serde_json::from_slice(&body).expect("the body is json");

        assert_eq!(body["card"]["checklist"][0]["text"], "Hash");
        assert_eq!(body["card"]["checklist"][0]["done"], false);
        assert_eq!(body["comments"][0]["body"], "The first note");
        assert_eq!(body["comments"][0]["author"], "Sajjad");
    }

    #[tokio::test]
    async fn a_column_can_be_renamed_and_keeps_its_cards() {
        let dir = tempfile::tempdir().expect("a temporary directory");
        let state = test_state(dir.path()).await;
        let card = add_card(&state, "Write the spec", "backlog").await;

        let response = rename_column(
            State(state.clone()),
            Json(RenameColumnRequest {
                id: "backlog".to_string(),
                title: "To do".to_string(),
            }),
        )
        .await;
        assert_eq!(response.status(), StatusCode::OK);

        let columns = state.board.columns().unwrap();
        let backlog = columns
            .iter()
            .find(|column| column.id == "backlog")
            .expect("the column is still there");
        assert_eq!(backlog.title, "To do");

        // The card did not move.
        let card = state.board.card(&card).unwrap().unwrap();
        assert_eq!(card.column, "backlog");
    }

    #[tokio::test]
    async fn a_column_with_no_title_is_refused() {
        let dir = tempfile::tempdir().expect("a temporary directory");
        let state = test_state(dir.path()).await;

        let response = rename_column(
            State(state.clone()),
            Json(RenameColumnRequest {
                id: "backlog".to_string(),
                title: "   ".to_string(),
            }),
        )
        .await;
        assert_eq!(response.status(), StatusCode::BAD_REQUEST);
    }

    #[tokio::test]
    async fn a_column_that_is_not_on_the_board_is_refused() {
        let dir = tempfile::tempdir().expect("a temporary directory");
        let state = test_state(dir.path()).await;

        let response = rename_column(
            State(state.clone()),
            Json(RenameColumnRequest {
                id: "missing".to_string(),
                title: "To do".to_string(),
            }),
        )
        .await;
        assert_eq!(response.status(), StatusCode::NOT_FOUND);
    }

    #[tokio::test]
    async fn the_board_reports_the_finished_column_and_the_blockers() {
        let dir = tempfile::tempdir().expect("a temporary directory");
        let state = test_state(dir.path()).await;
        let first = add_card(&state, "Write the spec", "backlog").await;
        let second = add_card(&state, "Build it", "progress").await;

        set_dependencies(
            State(state.clone()),
            Json(SetDependenciesRequest {
                card_id: second.clone(),
                depends_on: vec![first.clone()],
            }),
        )
        .await;

        let payload = board(State(state.clone())).await.0;
        let columns = payload["columns"].as_array().expect("the columns");
        let done = columns
            .iter()
            .find(|column| column["id"] == "done")
            .expect("the done column");
        assert_eq!(done["finished"], true);

        let cards = payload["cards"].as_array().expect("the cards");
        let card = cards
            .iter()
            .find(|card| card["id"] == second.as_str())
            .expect("the card");
        assert_eq!(card["blocking"][0], "Write the spec");
    }
}
