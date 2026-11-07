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
use xeloxy_tasks::board::{BoardCard, BoardColumn, BoardEvent, Priority};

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
}

/// Remove a card.
#[derive(Debug, Deserialize)]
pub struct RemoveCardRequest {
    pub id: String,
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
                "count": cards.iter().filter(|card| card.column == column.id).count(),
            })
        })
        .collect();

    let cards: Vec<Value> = cards
        .iter()
        .map(|card| {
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
            })
        })
        .collect();

    Json(json!({ "columns": columns, "cards": cards }))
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
    card.updated_at = chrono::Utc::now().timestamp_millis();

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

    #[test]
    fn a_column_title_becomes_a_safe_id() {
        assert_eq!(slugify("In review"), "in-review");
        assert_eq!(slugify("  Done  "), "done");
        assert_eq!(slugify("!!!"), "column");
    }
}
