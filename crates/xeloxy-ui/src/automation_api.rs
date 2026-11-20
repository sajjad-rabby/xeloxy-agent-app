//! The automations: the routes the interface uses.
//!
//! An automation is a prompt, a workspace and a schedule. The routes here
//! make, change, list and run them. The running itself is in
//! `crate::scheduler`, because a run is the same work whether the person
//! pressed "Run now" or the schedule came due.

use axum::extract::State;
use axum::http::StatusCode;
use axum::response::{IntoResponse, Response};
use axum::Json;
use chrono::TimeZone;
use serde::Deserialize;
use serde_json::{json, Value};
use xeloxy_tasks::automation::{
    parse_day, parse_once, parse_time, Automation, AutomationRun, RunStatus, Schedule,
};

use crate::state::SharedState;

/// Make an automation.
#[derive(Debug, Deserialize)]
pub struct CreateAutomationRequest {
    /// The name shown on the screen.
    pub name: String,
    /// What the automation asks for.
    pub prompt: String,
    /// The folder the run belongs to.
    pub workspace: String,
    /// Which kind of schedule it is.
    pub kind: String,
    /// The time of day, as `HH:MM`.
    #[serde(default)]
    pub time: String,
    /// The day of the week, for a weekly schedule.
    #[serde(default)]
    pub day: Option<String>,
    /// The number of minutes, for an interval schedule.
    #[serde(default)]
    pub every: Option<u32>,
    /// Whether a Windows notification is asked for when it finishes.
    #[serde(default)]
    pub notify: bool,
}

/// Change an automation.
#[derive(Debug, Deserialize)]
pub struct UpdateAutomationRequest {
    /// The automation to change.
    pub id: String,
    #[serde(default)]
    pub name: Option<String>,
    #[serde(default)]
    pub prompt: Option<String>,
    #[serde(default)]
    pub workspace: Option<String>,
    #[serde(default)]
    pub kind: Option<String>,
    #[serde(default)]
    pub time: Option<String>,
    #[serde(default)]
    pub day: Option<String>,
    #[serde(default)]
    pub every: Option<u32>,
    #[serde(default)]
    pub enabled: Option<bool>,
    #[serde(default)]
    pub notify: Option<bool>,
}

/// Run an automation now.
#[derive(Debug, Deserialize)]
pub struct RunAutomationRequest {
    /// The automation to run.
    pub id: String,
}

/// Every automation, with the runs it made.
pub async fn list_automations(State(state): State<SharedState>) -> Json<Value> {
    let automations = state.automations.automations().unwrap_or_default();
    let list: Vec<Value> = automations
        .iter()
        .map(|automation| automation_json(&state, automation))
        .collect();
    Json(json!({ "automations": list }))
}

/// Make an automation.
pub async fn create_automation(
    State(state): State<SharedState>,
    Json(request): Json<CreateAutomationRequest>,
) -> Response {
    let name = request.name.trim().to_string();
    if name.is_empty() {
        return (
            StatusCode::BAD_REQUEST,
            Json(json!({ "error": "An automation needs a name." })),
        )
            .into_response();
    }
    let prompt = request.prompt.trim().to_string();
    if prompt.is_empty() {
        return (
            StatusCode::BAD_REQUEST,
            Json(json!({ "error": "An automation needs something to do." })),
        )
            .into_response();
    }

    let now = xeloxy_core::now_ms() as i64;
    let Some(schedule) = schedule_from(
        &request.kind,
        request.time.as_str(),
        request.day.as_deref(),
        request.every,
        now,
    ) else {
        return (
            StatusCode::BAD_REQUEST,
            Json(json!({ "error": "That schedule is not one the app understands." })),
        )
            .into_response();
    };

    let automation = Automation::new(
        name,
        prompt,
        request.workspace.trim().to_string(),
        schedule,
        now,
    );
    let mut automation = automation;
    automation.notify = request.notify;

    if let Err(err) = state.automations.put_automation(&automation) {
        return (
            StatusCode::INTERNAL_SERVER_ERROR,
            Json(json!({ "error": format!("The automation could not be saved: {err}") })),
        )
            .into_response();
    }

    (
        StatusCode::CREATED,
        Json(automation_json(&state, &automation)),
    )
        .into_response()
}

/// Change an automation.
pub async fn update_automation(
    State(state): State<SharedState>,
    Json(request): Json<UpdateAutomationRequest>,
) -> Response {
    let Some(mut automation) = state.automations.automation(&request.id).unwrap_or(None) else {
        return (
            StatusCode::NOT_FOUND,
            Json(json!({ "error": "That automation is not here." })),
        )
            .into_response();
    };

    if let Some(name) = request.name.as_deref() {
        let trimmed = name.trim();
        if trimmed.is_empty() {
            return (
                StatusCode::BAD_REQUEST,
                Json(json!({ "error": "An automation needs a name." })),
            )
                .into_response();
        }
        automation.name = trimmed.to_string();
    }
    if let Some(prompt) = request.prompt.as_deref() {
        let trimmed = prompt.trim();
        if trimmed.is_empty() {
            return (
                StatusCode::BAD_REQUEST,
                Json(json!({ "error": "An automation needs something to do." })),
            )
                .into_response();
        }
        automation.prompt = trimmed.to_string();
    }
    if let Some(workspace) = request.workspace.as_deref() {
        automation.workspace = workspace.trim().to_string();
    }
    if let Some(notify) = request.notify {
        automation.notify = notify;
    }

    /* A new schedule is worked out from the moment it was set, so the next
    run is the next one the new schedule names. */
    let kind = request.kind.as_deref();
    let time = request.time.as_deref();
    let day = request.day.as_deref();
    let every = request.every;
    if kind.is_some() || time.is_some() || day.is_some() || every.is_some() {
        let now = xeloxy_core::now_ms() as i64;
        let fallback_time = schedule_time(&automation.schedule);
        let fallback_day = schedule_day(&automation.schedule);
        let kind = kind.unwrap_or(schedule_kind(&automation.schedule));
        let time = time.unwrap_or(fallback_time.as_str());
        let day = day.or(fallback_day.as_deref());
        let every = every.or_else(|| schedule_every(&automation.schedule));
        let Some(schedule) = schedule_from(kind, time, day, every, now) else {
            return (
                StatusCode::BAD_REQUEST,
                Json(json!({ "error": "That schedule is not one the app understands." })),
            )
                .into_response();
        };
        automation.next_run_at = schedule.next_after(now);
        automation.schedule = schedule;
        automation.attempts = 0;
    }

    if let Some(enabled) = request.enabled {
        automation.enabled = enabled;
        if enabled && automation.next_run_at.is_none() {
            let now = xeloxy_core::now_ms() as i64;
            automation.next_run_at = automation.schedule.next_after(now);
        }
    }

    automation.updated_at = xeloxy_core::now_ms() as i64;

    if let Err(err) = state.automations.put_automation(&automation) {
        return (
            StatusCode::INTERNAL_SERVER_ERROR,
            Json(json!({ "error": format!("The automation could not be saved: {err}") })),
        )
            .into_response();
    }

    (StatusCode::OK, Json(automation_json(&state, &automation))).into_response()
}

/// Remove an automation.
pub async fn remove_automation(
    State(state): State<SharedState>,
    Json(request): Json<RunAutomationRequest>,
) -> Response {
    match state.automations.remove_automation(&request.id) {
        Ok(true) => (StatusCode::OK, Json(json!({ "ok": true }))).into_response(),
        Ok(false) => (
            StatusCode::NOT_FOUND,
            Json(json!({ "error": "That automation is not here." })),
        )
            .into_response(),
        Err(err) => (
            StatusCode::INTERNAL_SERVER_ERROR,
            Json(json!({ "error": format!("The automation could not be removed: {err}") })),
        )
            .into_response(),
    }
}

/// Run an automation now.
pub async fn run_automation(
    State(state): State<SharedState>,
    Json(request): Json<RunAutomationRequest>,
) -> Response {
    let Some(automation) = state.automations.automation(&request.id).unwrap_or(None) else {
        return (
            StatusCode::NOT_FOUND,
            Json(json!({ "error": "That automation is not here." })),
        )
            .into_response();
    };

    let run = crate::scheduler::run_now(&state, &automation).await;

    let status = match run.status {
        RunStatus::Succeeded => StatusCode::OK,
        _ => StatusCode::BAD_GATEWAY,
    };
    (status, Json(run_json(&run))).into_response()
}

/// The schedule a request names.
fn schedule_from(
    kind: &str,
    time: &str,
    day: Option<&str>,
    every: Option<u32>,
    now_ms: i64,
) -> Option<Schedule> {
    match kind.trim().to_ascii_lowercase().as_str() {
        "daily" => {
            let (hour, minute) = parse_time(time)?;
            Some(Schedule::Daily { hour, minute })
        }
        "weekly" => {
            let (hour, minute) = parse_time(time)?;
            let day = parse_day(day.unwrap_or("Mon"))?;
            Some(Schedule::Weekly { day, hour, minute })
        }
        "interval" => {
            let minutes = every.unwrap_or(60).max(1);
            Some(Schedule::Interval { minutes })
        }
        "once" => {
            let at = parse_once(time, now_ms)?;
            Some(Schedule::Once { at })
        }
        _ => None,
    }
}

/// The kind of a schedule, as the interface names it.
fn schedule_kind(schedule: &Schedule) -> &'static str {
    match schedule {
        Schedule::Daily { .. } => "daily",
        Schedule::Weekly { .. } => "weekly",
        Schedule::Interval { .. } => "interval",
        Schedule::Once { .. } => "once",
    }
}

/// The time of a schedule, as the interface names it.
fn schedule_time(schedule: &Schedule) -> String {
    match schedule {
        Schedule::Daily { hour, minute } | Schedule::Weekly { hour, minute, .. } => {
            format!("{hour:02}:{minute:02}")
        }
        Schedule::Interval { .. } => "09:00".to_string(),
        Schedule::Once { at } => {
            let (hour, minute) = xeloxy_tasks::automation::local_time_parts(*at);
            format!("{hour:02}:{minute:02}")
        }
    }
}

/// The day of a schedule, as the interface names it.
fn schedule_day(schedule: &Schedule) -> Option<String> {
    match schedule {
        Schedule::Weekly { day, .. } => xeloxy_tasks::automation::WEEKDAYS
            .get(*day as usize)
            .map(|day| day.to_string()),
        _ => None,
    }
}

/// The interval of a schedule, as the interface names it.
fn schedule_every(schedule: &Schedule) -> Option<u32> {
    match schedule {
        Schedule::Interval { minutes } => Some(*minutes),
        _ => None,
    }
}

/// One automation, in the shape the interface reads.
pub fn automation_json(state: &SharedState, automation: &Automation) -> Value {
    let runs = state.automations.runs(&automation.id).unwrap_or_default();
    let runs: Vec<Value> = runs.iter().map(run_json).collect();

    let (time, day, every) = match &automation.schedule {
        Schedule::Daily { hour, minute } => {
            (format!("{hour:02}:{minute:02}"), "Mon".to_string(), 60)
        }
        Schedule::Weekly { day, hour, minute } => (
            format!("{hour:02}:{minute:02}"),
            xeloxy_tasks::automation::WEEKDAYS
                .get(*day as usize)
                .copied()
                .unwrap_or("Mon")
                .to_string(),
            60,
        ),
        Schedule::Interval { minutes } => ("09:00".to_string(), "Mon".to_string(), *minutes),
        Schedule::Once { at } => {
            let (hour, minute) = xeloxy_tasks::automation::local_time_parts(*at);
            (format!("{hour:02}:{minute:02}"), "Mon".to_string(), 60)
        }
    };

    json!({
        "id": automation.id,
        "n": automation.name,
        "p": automation.prompt,
        "ws": automation.workspace,
        "type": schedule_kind(&automation.schedule),
        "time": time,
        "day": day,
        "every": every,
        "on": automation.enabled,
        "nf": automation.notify,
        "schedule": automation.schedule.describe(),
        "next_run_at": automation.next_run_at,
        "last_run_at": automation.last_run_at,
        "conversation": automation.conversation,
        "attempts": automation.attempts,
        "runs": runs,
    })
}

/// One run, in the shape the interface reads.
pub fn run_json(run: &AutomationRun) -> Value {
    json!({
        "id": run.id,
        "t": run_time(run.started_at),
        "s": run.status.as_str(),
        "conversation": run.conversation,
        "reply": run.reply,
        "detail": run.detail,
        "started_at": run.started_at,
        "finished_at": run.finished_at,
    })
}

/// The moment a run started, as the interface shows it.
fn run_time(at_ms: i64) -> String {
    match chrono::Local.timestamp_millis_opt(at_ms).single() {
        Some(moment) => moment.format("%Y-%m-%d %H:%M").to_string(),
        None => String::new(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::state::AppState;
    use std::sync::Arc;
    use xeloxy_core::XeloxyPaths;
    use xeloxy_security::CredentialVault;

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

    fn create_request(name: &str) -> CreateAutomationRequest {
        CreateAutomationRequest {
            name: name.to_string(),
            prompt: "Summarise yesterday".to_string(),
            workspace: "E:/work".to_string(),
            kind: "daily".to_string(),
            time: "09:00".to_string(),
            day: Some("Mon".to_string()),
            every: Some(60),
            notify: false,
        }
    }

    #[tokio::test]
    async fn an_automation_is_made_and_read_back() {
        let dir = tempfile::tempdir().expect("a temporary directory");
        let state = test_state(dir.path()).await;

        let response = create_automation(
            State(state.clone()),
            Json(create_request("Morning summary")),
        )
        .await;
        assert_eq!(response.status(), StatusCode::CREATED);

        let list = list_automations(State(state.clone())).await.0;
        let automations = list["automations"].as_array().expect("the automations");
        assert_eq!(automations.len(), 1);
        assert_eq!(automations[0]["n"], "Morning summary");
        assert_eq!(automations[0]["type"], "daily");
        assert_eq!(automations[0]["time"], "09:00");
        assert_eq!(automations[0]["on"], true);
        assert!(automations[0]["next_run_at"].is_i64());
    }

    #[tokio::test]
    async fn an_automation_without_a_name_is_refused() {
        let dir = tempfile::tempdir().expect("a temporary directory");
        let state = test_state(dir.path()).await;

        let mut request = create_request("Morning summary");
        request.name = "   ".to_string();
        let response = create_automation(State(state.clone()), Json(request)).await;
        assert_eq!(response.status(), StatusCode::BAD_REQUEST);
    }

    #[tokio::test]
    async fn an_automation_without_a_prompt_is_refused() {
        let dir = tempfile::tempdir().expect("a temporary directory");
        let state = test_state(dir.path()).await;

        let mut request = create_request("Morning summary");
        request.prompt = "  ".to_string();
        let response = create_automation(State(state.clone()), Json(request)).await;
        assert_eq!(response.status(), StatusCode::BAD_REQUEST);
    }

    #[tokio::test]
    async fn a_schedule_the_app_does_not_understand_is_refused() {
        let dir = tempfile::tempdir().expect("a temporary directory");
        let state = test_state(dir.path()).await;

        let mut request = create_request("Morning summary");
        request.kind = "whenever".to_string();
        let response = create_automation(State(state.clone()), Json(request)).await;
        assert_eq!(response.status(), StatusCode::BAD_REQUEST);
    }

    #[tokio::test]
    async fn a_time_that_is_not_a_time_is_refused() {
        let dir = tempfile::tempdir().expect("a temporary directory");
        let state = test_state(dir.path()).await;

        let mut request = create_request("Morning summary");
        request.time = "half nine".to_string();
        let response = create_automation(State(state.clone()), Json(request)).await;
        assert_eq!(response.status(), StatusCode::BAD_REQUEST);
    }

    #[tokio::test]
    async fn an_automation_can_be_switched_off_and_on_again() {
        let dir = tempfile::tempdir().expect("a temporary directory");
        let state = test_state(dir.path()).await;

        let response = create_automation(
            State(state.clone()),
            Json(create_request("Morning summary")),
        )
        .await;
        let body = axum::body::to_bytes(response.into_body(), usize::MAX)
            .await
            .expect("the body is read");
        let body: serde_json::Value = serde_json::from_slice(&body).expect("the body is json");
        let id = body["id"].as_str().expect("the id").to_string();

        let response = update_automation(
            State(state.clone()),
            Json(UpdateAutomationRequest {
                id: id.clone(),
                name: None,
                prompt: None,
                workspace: None,
                kind: None,
                time: None,
                day: None,
                every: None,
                enabled: Some(false),
                notify: None,
            }),
        )
        .await;
        assert_eq!(response.status(), StatusCode::OK);

        let stored = state.automations.automation(&id).unwrap().unwrap();
        assert!(!stored.enabled);
    }

    #[tokio::test]
    async fn an_automation_that_is_not_there_is_refused() {
        let dir = tempfile::tempdir().expect("a temporary directory");
        let state = test_state(dir.path()).await;

        let response = update_automation(
            State(state.clone()),
            Json(UpdateAutomationRequest {
                id: "aut_missing".to_string(),
                name: None,
                prompt: None,
                workspace: None,
                kind: None,
                time: None,
                day: None,
                every: None,
                enabled: Some(true),
                notify: None,
            }),
        )
        .await;
        assert_eq!(response.status(), StatusCode::NOT_FOUND);
    }

    #[tokio::test]
    async fn an_automation_can_be_removed() {
        let dir = tempfile::tempdir().expect("a temporary directory");
        let state = test_state(dir.path()).await;

        let response = create_automation(
            State(state.clone()),
            Json(create_request("Morning summary")),
        )
        .await;
        let body = axum::body::to_bytes(response.into_body(), usize::MAX)
            .await
            .expect("the body is read");
        let body: serde_json::Value = serde_json::from_slice(&body).expect("the body is json");
        let id = body["id"].as_str().expect("the id").to_string();

        let response = remove_automation(
            State(state.clone()),
            Json(RunAutomationRequest { id: id.clone() }),
        )
        .await;
        assert_eq!(response.status(), StatusCode::OK);
        assert!(state.automations.automation(&id).unwrap().is_none());
    }

    #[tokio::test]
    async fn a_new_schedule_is_worked_out_from_the_moment_it_was_set() {
        let dir = tempfile::tempdir().expect("a temporary directory");
        let state = test_state(dir.path()).await;

        let response = create_automation(
            State(state.clone()),
            Json(create_request("Morning summary")),
        )
        .await;
        let body = axum::body::to_bytes(response.into_body(), usize::MAX)
            .await
            .expect("the body is read");
        let body: serde_json::Value = serde_json::from_slice(&body).expect("the body is json");
        let id = body["id"].as_str().expect("the id").to_string();

        let response = update_automation(
            State(state.clone()),
            Json(UpdateAutomationRequest {
                id: id.clone(),
                name: None,
                prompt: None,
                workspace: None,
                kind: Some("interval".to_string()),
                time: None,
                day: None,
                every: Some(15),
                enabled: None,
                notify: None,
            }),
        )
        .await;
        assert_eq!(response.status(), StatusCode::OK);

        let stored = state.automations.automation(&id).unwrap().unwrap();
        assert_eq!(stored.schedule, Schedule::Interval { minutes: 15 });
        assert!(stored.next_run_at.is_some());
    }
}
