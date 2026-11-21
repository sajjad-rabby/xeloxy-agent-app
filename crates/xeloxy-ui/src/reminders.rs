//! The reminders.
//!
//! A reminder is a task on the dashboard with a time on it. When the time
//! arrives the backend fires it: the interface shows the alarm box, the
//! desktop shell shows a Windows notification, and an alarm sounds. The
//! list belongs to the profile, so a reminder survives a restart.
//!
//! A reminder that was due while the app was closed is fired when the app
//! opens, because the person asked for it and it is still due. A reminder
//! that was dismissed is done and never fires again.

use std::time::Duration;

use axum::extract::{Path, State};
use axum::http::StatusCode;
use axum::response::{IntoResponse, Response};
use axum::Json;
use serde::Deserialize;
use serde_json::{json, Value};

use xeloxy_core::{now_ms, AppEvent};

use crate::settings_api::{self, AppSettings, TodoEntry};
use crate::state::SharedState;

/// How often the watcher looks for a reminder that is due.
const TICK: Duration = Duration::from_secs(1);

/// How long a snooze lasts.
pub const SNOOZE_MINUTES: i64 = 5;

/// How long the test reminder waits before it fires.
const TEST_DELAY_MS: i64 = 5_000;

/// Whether one reminder is due now.
///
/// A reminder is due when it has a time, that time has passed, it has not
/// fired yet, and it is not snoozed past now.
pub fn is_due(entry: &TodoEntry, now: i64) -> bool {
    if entry.done || entry.fired {
        return false;
    }
    let Some(due) = entry.due else {
        return false;
    };
    if due > now {
        return false;
    }
    !matches!(entry.snoozed_until, Some(until) if until > now)
}

/// The reminders that are due now.
pub fn due(settings: &AppSettings, now: i64) -> Vec<&TodoEntry> {
    settings
        .todos
        .iter()
        .filter(|entry| is_due(entry, now))
        .collect()
}

/// Give every task an id when it does not have one.
///
/// The id is what a dismissal and a snooze name, so a task that was made
/// before the ids existed can still be answered.
pub fn ensure_ids(settings: &mut AppSettings) {
    for entry in settings.todos.iter_mut() {
        if entry.id.trim().is_empty() {
            entry.id = format!("rem_{}", uuid::Uuid::new_v4().simple());
        }
    }
}

/// Snooze a reminder for a number of minutes.
///
/// A snoozed reminder comes back later. It is not fired again until then.
pub fn snooze(entry: &mut TodoEntry, minutes: i64, now: i64) {
    let until = now + minutes * 60_000;
    entry.snoozed_until = Some(until);
    entry.due = Some(until);
    entry.fired = false;
}

/// Dismiss a reminder.
///
/// A dismissed reminder is done. It does not fire again.
pub fn dismiss(entry: &mut TodoEntry) {
    entry.done = true;
    entry.fired = true;
    entry.snoozed_until = None;
}

/// The reminders, as the interface sees them.
///
/// A task with no time is only a task, so it is not a reminder and is not
/// on this list.
pub async fn list(State(state): State<SharedState>) -> Json<Value> {
    let settings = settings_api::load(&state);
    let reminders: Vec<&TodoEntry> = settings
        .todos
        .iter()
        .filter(|entry| entry.due.is_some())
        .collect();
    Json(json!({
        "ok": true,
        "reminders": reminders,
    }))
}

/// What the person sends to add a reminder.
#[derive(Debug, Deserialize)]
pub struct CreateReminderRequest {
    /// The text of the reminder.
    pub text: String,
    /// When it is due, in milliseconds since the epoch.
    #[serde(default)]
    pub due: Option<i64>,
    /// What it does: `note` or `alarm`.
    #[serde(default)]
    pub kind: Option<String>,
}

/// Add a reminder.
pub async fn create(
    State(state): State<SharedState>,
    Json(request): Json<CreateReminderRequest>,
) -> Response {
    let text = request.text.trim();
    if text.is_empty() {
        return (
            StatusCode::BAD_REQUEST,
            Json(json!({ "error": "Write something before adding the reminder." })),
        )
            .into_response();
    }
    let kind = match request.kind.as_deref().unwrap_or("note") {
        "note" | "alarm" => request.kind.clone().unwrap_or_else(|| "note".to_string()),
        other => return (
            StatusCode::BAD_REQUEST,
            Json(
                json!({ "error": format!("`{other}` is not a reminder kind. Use note or alarm.") }),
            ),
        )
            .into_response(),
    };

    let mut settings = settings_api::load(&state);
    ensure_ids(&mut settings);
    let entry = TodoEntry {
        id: format!("rem_{}", uuid::Uuid::new_v4().simple()),
        text: text.to_string(),
        done: false,
        due: request.due,
        kind,
        fired: false,
        snoozed_until: None,
    };
    let id = entry.id.clone();
    settings.todos.push(entry);
    if let Err(err) = settings_api::save(&state, &settings) {
        return (
            StatusCode::INTERNAL_SERVER_ERROR,
            Json(json!({ "error": format!("The reminder could not be saved: {err}") })),
        )
            .into_response();
    }
    (
        StatusCode::CREATED,
        Json(json!({ "ok": true, "id": id, "reminder": settings.todos.last() })),
    )
        .into_response()
}

/// Dismiss a reminder.
pub async fn dismiss_reminder(
    State(state): State<SharedState>,
    Path(id): Path<String>,
) -> Response {
    let mut settings = settings_api::load(&state);
    ensure_ids(&mut settings);
    let Some(entry) = settings.todos.iter_mut().find(|entry| entry.id == id) else {
        return (
            StatusCode::NOT_FOUND,
            Json(json!({ "error": "That reminder is not on the list." })),
        )
            .into_response();
    };
    dismiss(entry);
    if let Err(err) = settings_api::save(&state, &settings) {
        return (
            StatusCode::INTERNAL_SERVER_ERROR,
            Json(json!({ "error": format!("The reminder could not be saved: {err}") })),
        )
            .into_response();
    }
    (
        StatusCode::OK,
        Json(json!({ "ok": true, "message": "The reminder was dismissed." })),
    )
        .into_response()
}

/// Snooze a reminder.
pub async fn snooze_reminder(State(state): State<SharedState>, Path(id): Path<String>) -> Response {
    let now = now_ms() as i64;
    let mut settings = settings_api::load(&state);
    ensure_ids(&mut settings);
    let Some(entry) = settings.todos.iter_mut().find(|entry| entry.id == id) else {
        return (
            StatusCode::NOT_FOUND,
            Json(json!({ "error": "That reminder is not on the list." })),
        )
            .into_response();
    };
    snooze(entry, SNOOZE_MINUTES, now);
    let snoozed_until = entry.snoozed_until;
    if let Err(err) = settings_api::save(&state, &settings) {
        return (
            StatusCode::INTERNAL_SERVER_ERROR,
            Json(json!({ "error": format!("The reminder could not be saved: {err}") })),
        )
            .into_response();
    }
    (
        StatusCode::OK,
        Json(json!({
            "ok": true,
            "message": format!("The reminder will come back in {SNOOZE_MINUTES} minutes."),
            "snoozed_until": snoozed_until,
        })),
    )
        .into_response()
}

/// Fire a test reminder in five seconds.
///
/// The test is a real reminder on the real list, so it goes through the
/// same path as any other and the person sees exactly what they will see.
pub async fn test(State(state): State<SharedState>) -> Response {
    let now = now_ms() as i64;
    let mut settings = settings_api::load(&state);
    ensure_ids(&mut settings);
    let entry = TodoEntry {
        id: format!("rem_{}", uuid::Uuid::new_v4().simple()),
        text: "Test reminder".to_string(),
        done: false,
        due: Some(now + TEST_DELAY_MS),
        kind: "alarm".to_string(),
        fired: false,
        snoozed_until: None,
    };
    let id = entry.id.clone();
    settings.todos.push(entry);
    if let Err(err) = settings_api::save(&state, &settings) {
        return (
            StatusCode::INTERNAL_SERVER_ERROR,
            Json(json!({ "error": format!("The test reminder could not be saved: {err}") })),
        )
            .into_response();
    }
    (
        StatusCode::OK,
        Json(json!({
            "ok": true,
            "id": id,
            "message": "The test reminder will fire in five seconds.",
        })),
    )
        .into_response()
}

/// Look for reminders that are due and fire each one.
///
/// A reminder is marked as fired before it is announced, so a slow tick
/// cannot announce the same reminder twice.
pub async fn scan_due(state: &SharedState) {
    let now = now_ms() as i64;
    let mut settings = settings_api::load(state);
    ensure_ids(&mut settings);
    let due_ids: Vec<String> = due(&settings, now)
        .iter()
        .map(|entry| entry.id.clone())
        .collect();
    if due_ids.is_empty() {
        return;
    }

    let mut fired: Vec<(String, String, String, i64)> = Vec::new();
    for entry in settings.todos.iter_mut() {
        if !due_ids.contains(&entry.id) {
            continue;
        }
        entry.fired = true;
        fired.push((
            entry.id.clone(),
            entry.text.clone(),
            entry.kind.clone(),
            entry.due.unwrap_or(now),
        ));
    }
    if let Err(err) = settings_api::save(state, &settings) {
        tracing::warn!(target: "xeloxy::reminders", "a reminder could not be saved: {err}");
        return;
    }
    for (id, title, kind, due_at) in fired {
        state.bus.publish(AppEvent::Reminder {
            id,
            title,
            kind,
            due_at,
        });
    }
}

/// Start the reminder watcher in the background.
pub fn spawn(state: SharedState) {
    tokio::spawn(async move {
        let mut ticker = tokio::time::interval(TICK);
        ticker.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Skip);
        loop {
            ticker.tick().await;
            scan_due(&state).await;
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    fn entry(text: &str, due: Option<i64>, kind: &str) -> TodoEntry {
        TodoEntry {
            id: "rem_test".to_string(),
            text: text.to_string(),
            done: false,
            due,
            kind: kind.to_string(),
            fired: false,
            snoozed_until: None,
        }
    }

    fn settings_with(todos: Vec<TodoEntry>) -> AppSettings {
        AppSettings {
            todos,
            ..AppSettings::default()
        }
    }

    #[test]
    fn a_reminder_without_a_time_is_never_due() {
        assert!(!is_due(&entry("No time", None, "note"), 10_000));
    }

    #[test]
    fn a_reminder_is_due_once_its_time_has_passed() {
        assert!(!is_due(&entry("Later", Some(20_000), "note"), 10_000));
        assert!(is_due(&entry("Now", Some(10_000), "note"), 10_000));
        assert!(is_due(&entry("Past", Some(5_000), "note"), 10_000));
    }

    #[test]
    fn a_reminder_that_fired_does_not_fire_again() {
        let mut item = entry("Once", Some(5_000), "note");
        item.fired = true;
        assert!(!is_due(&item, 10_000));
    }

    #[test]
    fn a_done_reminder_is_never_due() {
        let mut item = entry("Done", Some(5_000), "note");
        item.done = true;
        assert!(!is_due(&item, 10_000));
    }

    #[test]
    fn a_snoozed_reminder_waits_for_its_time() {
        let mut item = entry("Snoozed", Some(5_000), "note");
        snooze(&mut item, 5, 10_000);
        assert!(!is_due(&item, 10_000));
        assert!(is_due(&item, 10_000 + 5 * 60_000));
    }

    #[test]
    fn a_dismissed_reminder_is_done_and_never_fires() {
        let mut item = entry("Dismissed", Some(5_000), "note");
        dismiss(&mut item);
        assert!(item.done);
        assert!(!is_due(&item, 10_000));
    }

    #[test]
    fn only_the_due_reminders_are_listed() {
        let settings = settings_with(vec![
            entry("Due", Some(5_000), "note"),
            entry("Later", Some(50_000), "note"),
            entry("No time", None, "note"),
        ]);
        let due = due(&settings, 10_000);
        assert_eq!(due.len(), 1);
        assert_eq!(due[0].text, "Due");
    }

    #[test]
    fn a_task_without_an_id_is_given_one() {
        let mut settings = settings_with(vec![TodoEntry {
            id: String::new(),
            text: "Old task".to_string(),
            done: false,
            due: None,
            kind: "note".to_string(),
            fired: false,
            snoozed_until: None,
        }]);
        ensure_ids(&mut settings);
        assert!(!settings.todos[0].id.is_empty());
        assert!(settings.todos[0].id.starts_with("rem_"));
    }

    #[test]
    fn a_task_that_already_has_an_id_keeps_it() {
        let mut settings = settings_with(vec![entry("Kept", None, "note")]);
        ensure_ids(&mut settings);
        assert_eq!(settings.todos[0].id, "rem_test");
    }
}
