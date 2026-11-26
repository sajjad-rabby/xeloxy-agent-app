//! The settings and the workspace registry.
//!
//! The settings live in the profile directory, so they belong to this
//! machine and travel with it. The workspaces are here too: a workspace is
//! a folder the person has named, and the conversations are bound to that
//! folder.
//!
//! Nothing here is a secret. The provider keys and the local password live
//! in the OS vault.

use std::path::Path;

use axum::extract::State;
use axum::http::StatusCode;
use axum::response::{IntoResponse, Response};
use axum::Json;
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};

use crate::state::{AppState, SharedState};

/// One named folder.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct WorkspaceEntry {
    /// The stable id.
    pub id: String,
    /// The name the person gave it.
    pub name: String,
    /// The folder on this machine.
    pub folder: String,
}

/// One task on the dashboard's to-do list.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct TodoEntry {
    /// The text of the task.
    pub text: String,
    /// Whether the task is done.
    #[serde(default)]
    pub done: bool,
    /// When the reminder is due, in milliseconds since the epoch.
    #[serde(default)]
    pub due: Option<i64>,
    /// What the reminder does: `note` or `alarm`.
    #[serde(default)]
    pub kind: String,
    /// The reminder's own id.
    ///
    /// A task without one is given one when it is saved, so a reminder can
    /// be dismissed or snoozed by name rather than by its position.
    #[serde(default)]
    pub id: String,
    /// Whether the reminder has already fired.
    ///
    /// A reminder that has fired waits for the person to dismiss it or to
    /// snooze it. It does not fire again on every tick.
    #[serde(default)]
    pub fired: bool,
    /// When a snoozed reminder comes back, in milliseconds since the epoch.
    #[serde(default)]
    pub snoozed_until: Option<i64>,
}

/// Everything the person can set.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct AppSettings {
    /// `system`, `light` or `dark`.
    #[serde(default = "default_theme")]
    pub theme: String,
    /// The accent colour.
    #[serde(default = "default_accent")]
    pub accent: String,
    /// The voice the app speaks with.
    #[serde(default)]
    pub voice_id: Option<String>,
    /// Whether the avatar is shown at all.
    #[serde(default = "default_true")]
    pub avatar_enabled: bool,
    /// The default for new tool requests.
    #[serde(default = "default_policy")]
    pub default_request_policy: String,
    /// Whether a reply is spoken out loud.
    ///
    /// The mouth follows the sound, so the face and the voice stay in step.
    #[serde(default)]
    pub speak_replies: bool,
    /// The named folders.
    #[serde(default)]
    pub workspaces: Vec<WorkspaceEntry>,
    /// The workspaces whose conversations are shown open in the rail.
    ///
    /// The rail has no storage of its own, so the state of the tree is
    /// kept here, in the profile, and comes back when the app opens.
    #[serde(default)]
    pub expanded_workspaces: Vec<String>,
    /// Whether the conversations that had no workspace have been moved.
    ///
    /// The move happens once. The flag is what says it has been done, so
    /// it is not done again on the next start.
    #[serde(default)]
    pub workspaces_migrated: bool,
    /// The models the person pinned in the model picker.
    ///
    /// The pins are a personal shortcut, so they are kept in the profile
    /// and come back when the app opens.
    #[serde(default)]
    pub pinned_models: Vec<String>,
    /// The key that switches to each model.
    ///
    /// The keys are the person's own shortcut, so they are kept in the
    /// profile and come back when the app opens. The map runs from the model
    /// to the key, so a model has one key and a key belongs to one model.
    #[serde(default)]
    pub model_shortcuts: std::collections::BTreeMap<String, String>,
    /// Whether the avatar stage is minimized to its small tile.
    ///
    /// The stage is part of the room, so it comes back the way it was
    /// left rather than the way it was first seen.
    #[serde(default)]
    pub stage_collapsed: bool,
    /// The project that was open last.
    #[serde(default)]
    pub last_project: Option<String>,
    /// Whether camera frames must stay on this machine.
    ///
    /// When this is on, only a model that runs here may see a frame. A
    /// frame that would leave the machine is not sent, and the reply says
    /// so rather than pretending the agent looked.
    #[serde(default)]
    pub keep_frames_on_device: bool,
    /// The tasks on the dashboard's to-do list.
    ///
    /// The list belongs to the profile, so it is on this machine and comes
    /// back when the app opens.
    #[serde(default)]
    pub todos: Vec<TodoEntry>,
    /// The width of the left sidebar, in pixels.
    ///
    /// The sidebar can be dragged wider or narrower. The width belongs to
    /// the profile, so it comes back the way it was left.
    #[serde(default = "default_sidebar_width")]
    pub sidebar_width: u32,
    /// Whether to expand a reasoning trace a model exposed before its answer.
    ///
    /// The trace is kept with the message either way; this only decides
    /// whether the transcript shows it.
    #[serde(default)]
    pub show_reasoning: bool,
    /// The other interface toggles, by their key in `state.t`.
    ///
    /// A map keeps a new toggle from needing a new field in this struct, the
    /// save request and every test. The keys are the ones the interface
    /// already uses; the values are on or off.
    #[serde(default)]
    pub toggles: std::collections::BTreeMap<String, bool>,
    /// How long the app waits before it locks itself, in minutes.
    ///
    /// Zero means it never locks itself. The other choices are five and
    /// thirty minutes. A profile with no password cannot be locked, so the
    /// setting only matters once one is set.
    #[serde(default)]
    pub auto_lock_minutes: u32,
}

/// The times the app may lock itself after.
pub const AUTO_LOCK_CHOICES: [u32; 3] = [0, 5, 30];

/// The narrowest the left sidebar may be dragged.
pub const MIN_SIDEBAR_WIDTH: u32 = 180;
/// The widest the left sidebar may be dragged.
pub const MAX_SIDEBAR_WIDTH: u32 = 480;

fn default_theme() -> String {
    "dark".to_string()
}
fn default_accent() -> String {
    "teal".to_string()
}
fn default_true() -> bool {
    true
}
fn default_policy() -> String {
    "ask_every_time".to_string()
}
fn default_sidebar_width() -> u32 {
    248
}

impl Default for AppSettings {
    fn default() -> Self {
        Self {
            theme: default_theme(),
            accent: default_accent(),
            voice_id: None,
            avatar_enabled: true,
            default_request_policy: "ask_every_time".to_string(),
            speak_replies: false,
            workspaces: Vec::new(),
            expanded_workspaces: Vec::new(),
            workspaces_migrated: false,
            pinned_models: Vec::new(),
            model_shortcuts: std::collections::BTreeMap::new(),
            stage_collapsed: false,
            last_project: None,
            keep_frames_on_device: false,
            todos: Vec::new(),
            sidebar_width: default_sidebar_width(),
            show_reasoning: false,
            toggles: std::collections::BTreeMap::new(),
            auto_lock_minutes: 0,
        }
    }
}

impl AppSettings {
    /// The request policies the interface offers.
    pub fn policies() -> Vec<(&'static str, &'static str)> {
        vec![
            ("ask_every_time", "Ask every time"),
            ("ask_for_writes_and_shell", "Ask for writes and shell"),
            ("read_only", "Read-only"),
        ]
    }
}

/// Read the settings from the profile directory.
pub fn load(state: &AppState) -> AppSettings {
    load_from(&state.paths)
}

/// Read the settings from a profile directory.
///
/// The state is not always there: the migration runs while the state is
/// still being built, and it reads the same file.
pub fn load_from(paths: &xeloxy_core::XeloxyPaths) -> AppSettings {
    let path = paths.config_dir().join("settings.json");
    std::fs::read_to_string(&path)
        .ok()
        .and_then(|raw| serde_json::from_str(&raw).ok())
        .unwrap_or_default()
}

/// Write the settings to the profile directory.
pub fn save(state: &AppState, settings: &AppSettings) -> std::io::Result<()> {
    save_to(&state.paths, settings)
}

/// Write the settings to a profile directory.
pub fn save_to(paths: &xeloxy_core::XeloxyPaths, settings: &AppSettings) -> std::io::Result<()> {
    let path = paths.config_dir().join("settings.json");
    let raw = serde_json::to_string_pretty(settings)
        .map_err(|err| std::io::Error::new(std::io::ErrorKind::InvalidData, err))?;
    std::fs::write(path, raw)
}

/// The settings, as the interface sees them.
pub async fn show(State(state): State<SharedState>) -> Json<Value> {
    let settings = load(&state);
    Json(json!({
        "ok": true,
        "settings": settings,
        "policies": AppSettings::policies()
            .into_iter()
            .map(|(id, label)| json!({ "id": id, "label": label }))
            .collect::<Vec<_>>(),
    }))
}

/// What the person sends to change the settings.
#[derive(Debug, Deserialize)]
pub struct SaveSettingsRequest {
    /// The theme.
    #[serde(default)]
    pub theme: Option<String>,
    /// The accent colour.
    #[serde(default)]
    pub accent: Option<String>,
    /// The voice.
    #[serde(default)]
    pub voice_id: Option<String>,
    /// Whether the avatar is shown.
    #[serde(default)]
    pub avatar_enabled: Option<bool>,
    /// The default for new tool requests.
    #[serde(default)]
    pub default_request_policy: Option<String>,
    /// Whether a reply is spoken out loud.
    #[serde(default)]
    pub speak_replies: Option<bool>,
    /// Whether the avatar stage is minimized.
    #[serde(default)]
    pub stage_collapsed: Option<bool>,
    /// The project that was open last.
    #[serde(default)]
    pub last_project: Option<String>,
    /// Whether camera frames must stay on this machine.
    #[serde(default)]
    pub keep_frames_on_device: Option<bool>,
    /// The workspaces whose conversations are shown open in the rail.
    #[serde(default)]
    pub expanded_workspaces: Option<Vec<String>>,
    /// The models the person pinned in the model picker.
    #[serde(default)]
    pub pinned_models: Option<Vec<String>>,
    /// The key that switches to each model.
    #[serde(default)]
    pub model_shortcuts: Option<std::collections::BTreeMap<String, String>>,
    /// The tasks on the dashboard's to-do list.
    #[serde(default)]
    pub todos: Option<Vec<TodoEntry>>,
    /// The width of the left sidebar, in pixels.
    #[serde(default)]
    pub sidebar_width: Option<u32>,
    /// Whether to expand a reasoning trace a model exposed.
    #[serde(default)]
    pub show_reasoning: Option<bool>,
    /// One or more interface toggles by key.
    #[serde(default)]
    pub toggles: Option<std::collections::BTreeMap<String, bool>>,
    /// How long the app waits before it locks itself, in minutes.
    #[serde(default)]
    pub auto_lock_minutes: Option<u32>,
}

fn apply(settings: &mut AppSettings, request: SaveSettingsRequest) -> Result<(), String> {
    if let Some(theme) = request.theme {
        if !["system", "light", "dark"].contains(&theme.as_str()) {
            return Err(format!(
                "`{theme}` is not a theme. Use system, light or dark."
            ));
        }
        settings.theme = theme;
    }
    if let Some(accent) = request.accent {
        if !["teal"].contains(&accent.as_str()) {
            return Err(format!("`{accent}` is not an accent."));
        }
        settings.accent = accent;
    }
    if let Some(voice) = request.voice_id {
        settings.voice_id = if voice.trim().is_empty() {
            None
        } else {
            Some(voice)
        };
    }
    if let Some(enabled) = request.avatar_enabled {
        settings.avatar_enabled = enabled;
    }
    if let Some(speak) = request.speak_replies {
        settings.speak_replies = speak;
    }
    if let Some(policy) = request.default_request_policy {
        if !AppSettings::policies().iter().any(|(id, _)| *id == policy) {
            return Err(format!("`{policy}` is not a request policy."));
        }
        settings.default_request_policy = policy;
    }
    if let Some(collapsed) = request.stage_collapsed {
        settings.stage_collapsed = collapsed;
    }
    if let Some(project) = request.last_project {
        // An empty name means "no project", which is a real answer and
        // not a missing one.
        let project = project.trim().to_string();
        settings.last_project = if project.is_empty() {
            None
        } else {
            Some(project)
        };
    }
    if let Some(keep) = request.keep_frames_on_device {
        settings.keep_frames_on_device = keep;
    }
    if let Some(expanded) = request.expanded_workspaces {
        settings.expanded_workspaces = expanded;
    }
    if let Some(pinned) = request.pinned_models {
        settings.pinned_models = pinned;
    }
    if let Some(shortcuts) = request.model_shortcuts {
        settings.model_shortcuts = validate_shortcuts(shortcuts)?;
    }
    if let Some(todos) = request.todos {
        /* The list itself belongs to the interface, but the reminder
        bookkeeping belongs to the backend. A reminder that has fired must
        not fire again because the interface saved the list from a copy it
        made before the reminder came due, so the fired flag and the
        snooze are carried over from the stored entry. */
        let previous = std::mem::take(&mut settings.todos);
        settings.todos = todos
            .into_iter()
            .map(|mut entry| {
                if let Some(old) = previous.iter().find(|old| old.id == entry.id) {
                    entry.fired = old.fired;
                    entry.snoozed_until = old.snoozed_until;
                }
                entry
            })
            .collect();
    }
    if let Some(width) = request.sidebar_width {
        /* The width is clamped rather than refused: a drag that goes past
        the end of the window is still a width the person can use. */
        settings.sidebar_width = width.clamp(MIN_SIDEBAR_WIDTH, MAX_SIDEBAR_WIDTH);
    }
    if let Some(show) = request.show_reasoning {
        settings.show_reasoning = show;
    }
    if let Some(toggles) = request.toggles {
        for (key, value) in toggles {
            settings.toggles.insert(key, value);
        }
    }
    if let Some(minutes) = request.auto_lock_minutes {
        if !AUTO_LOCK_CHOICES.contains(&minutes) {
            return Err(format!(
                "`{minutes}` is not a time to lock after. Use 0, 5 or 30 minutes."
            ));
        }
        settings.auto_lock_minutes = minutes;
    }
    Ok(())
}

/// The keys a model shortcut may use.
///
/// Ctrl and a number is the scheme every editor uses for this, and it does
/// not collide with the keys the app already takes.
pub const SHORTCUT_KEYS: [&str; 9] = [
    "ctrl+1", "ctrl+2", "ctrl+3", "ctrl+4", "ctrl+5", "ctrl+6", "ctrl+7", "ctrl+8", "ctrl+9",
];

/// Check a set of model shortcuts and put them in the shape the app stores.
///
/// The key has to be one the app knows, two models may not share a key, and
/// a model has to be named. A shortcut that breaks one of these rules is
/// refused rather than stored, so the profile never holds a key that cannot
/// be pressed.
fn validate_shortcuts(
    shortcuts: std::collections::BTreeMap<String, String>,
) -> Result<std::collections::BTreeMap<String, String>, String> {
    let mut clean = std::collections::BTreeMap::new();
    let mut taken: std::collections::BTreeMap<String, String> = std::collections::BTreeMap::new();
    for (model, key) in shortcuts {
        let model = model.trim().to_string();
        if model.is_empty() {
            return Err("A model shortcut needs a model.".to_string());
        }
        let key = key.trim().to_lowercase();
        if !SHORTCUT_KEYS.contains(&key.as_str()) {
            return Err(format!(
                "`{key}` is not a model shortcut. Use Ctrl and a number from 1 to 9."
            ));
        }
        if let Some(other) = taken.get(&key) {
            return Err(format!("`{key}` is already used by {other}."));
        }
        taken.insert(key.clone(), model.clone());
        clean.insert(model, key);
    }
    Ok(clean)
}

/// Change the settings.
pub async fn save_settings(
    State(state): State<SharedState>,
    Json(request): Json<SaveSettingsRequest>,
) -> Response {
    let mut settings = load(&state);
    if let Err(message) = apply(&mut settings, request) {
        return (StatusCode::BAD_REQUEST, Json(json!({ "error": message }))).into_response();
    }
    if let Err(err) = save(&state, &settings) {
        return (
            StatusCode::INTERNAL_SERVER_ERROR,
            Json(json!({ "error": format!("The settings could not be saved: {err}") })),
        )
            .into_response();
    }
    (
        StatusCode::OK,
        Json(json!({ "ok": true, "settings": settings })),
    )
        .into_response()
}

/// What the person sends to add a workspace.
#[derive(Debug, Deserialize)]
pub struct AddWorkspaceRequest {
    /// The name the person gave it.
    pub name: String,
    /// The folder it points at.
    pub folder: String,
}

/// The older path-only request used by the first desktop build.
#[derive(Debug, Deserialize)]
pub struct LegacyAddWorkspaceRequest {
    /// The folder it points at.
    pub path: String,
}

/// The canonical path of a folder that exists on this machine.
fn canonical_folder(folder: &str) -> Option<String> {
    let canonical = std::fs::canonicalize(folder).ok()?;
    let canonical = canonical.to_string_lossy();
    Some(
        canonical
            .strip_prefix(r"\\?\")
            .unwrap_or(&canonical)
            .to_string(),
    )
}

/// Whether two paths name the same folder.
fn same_folder(left: &str, right: &str) -> bool {
    match (canonical_folder(left), canonical_folder(right)) {
        (Some(left), Some(right)) => left.eq_ignore_ascii_case(&right),
        _ => left.trim().eq_ignore_ascii_case(right.trim()),
    }
}

/// A useful name when the older request did not carry one.
fn default_workspace_name(folder: &str) -> String {
    Path::new(folder)
        .file_name()
        .and_then(|name| name.to_str())
        .filter(|name| !name.trim().is_empty())
        .unwrap_or("Workspace")
        .to_string()
}

/// Register one real folder in both workspace stores.
///
/// The settings registry owns the stable id and display name. The canonical
/// store owns the path used by conversations and file authorization. Both
/// are written here so a workspace cannot appear in one place without
/// appearing in the other.
async fn register_workspace(state: &SharedState, name: &str, folder: &str) -> Response {
    let name = name.trim().to_string();
    let folder = folder.trim().to_string();
    if name.is_empty() || folder.is_empty() {
        return (
            StatusCode::BAD_REQUEST,
            Json(json!({ "error": "A workspace needs a name and a folder." })),
        )
            .into_response();
    }

    let Some(canonical) = canonical_folder(&folder) else {
        return (
            StatusCode::BAD_REQUEST,
            Json(json!({ "error": "That folder is not on this machine." })),
        )
            .into_response();
    };

    let mut settings = load(state);
    if settings
        .workspaces
        .iter()
        .any(|entry| same_folder(&entry.folder, &canonical))
    {
        return (
            StatusCode::BAD_REQUEST,
            Json(json!({ "error": "That folder is already a workspace." })),
        )
            .into_response();
    }

    /* Add the canonical folder first. If the settings cannot be written, the
    new canonical entry is removed again so the two stores stay in step. */
    let (canonical, was_known) = {
        let store = state.sessions.read().await;
        let was_known = store
            .workspace_list()
            .iter()
            .any(|known| known.eq_ignore_ascii_case(&canonical));
        match store.add_workspace(&folder) {
            Ok(path) => (path, was_known),
            Err(err) => {
                return (
                    StatusCode::BAD_REQUEST,
                    Json(json!({ "error": err.to_string() })),
                )
                    .into_response()
            }
        }
    };

    let entry = WorkspaceEntry {
        id: format!("ws-{}", uuid::Uuid::new_v4()),
        name: name.clone(),
        folder: canonical.clone(),
    };
    settings.workspaces.push(entry.clone());
    if let Err(err) = save(state, &settings) {
        if !was_known {
            let store = state.sessions.read().await;
            let _ = store.remove_workspace(&canonical);
        }
        return (
            StatusCode::INTERNAL_SERVER_ERROR,
            Json(json!({ "error": format!("The workspace could not be saved: {err}") })),
        )
            .into_response();
    }

    (
        StatusCode::CREATED,
        Json(json!({
            "ok": true,
            "workspace": entry,
            "id": entry.id,
            "name": entry.name,
            "path": entry.folder,
            "message": format!("{name} was added."),
        })),
    )
        .into_response()
}

/// Add a named workspace.
pub async fn add_workspace(
    State(state): State<SharedState>,
    Json(request): Json<AddWorkspaceRequest>,
) -> Response {
    register_workspace(&state, &request.name, &request.folder).await
}

/// Add a workspace through the older path-only route.
///
/// The route remains available for the first desktop build, but it uses the
/// same registration path as the named workspace route.
pub async fn add_legacy_workspace(
    State(state): State<SharedState>,
    Json(request): Json<LegacyAddWorkspaceRequest>,
) -> Response {
    let name = default_workspace_name(&request.path);
    register_workspace(&state, &name, &request.path).await
}

/// What the person sends to rename or remove a workspace.
#[derive(Debug, Deserialize)]
pub struct WorkspaceRequest {
    /// The workspace to change.
    pub id: String,
    /// The new name, when renaming.
    #[serde(default)]
    pub name: Option<String>,
}

/// Rename a workspace.
pub async fn rename_workspace(
    State(state): State<SharedState>,
    Json(request): Json<WorkspaceRequest>,
) -> Response {
    let name = request.name.unwrap_or_default().trim().to_string();
    if name.is_empty() {
        return (
            StatusCode::BAD_REQUEST,
            Json(json!({ "error": "Give the workspace a name." })),
        )
            .into_response();
    }
    let mut settings = load(&state);
    let Some(entry) = settings
        .workspaces
        .iter_mut()
        .find(|entry| entry.id == request.id)
    else {
        return (
            StatusCode::NOT_FOUND,
            Json(json!({ "error": "There is no workspace with that id." })),
        )
            .into_response();
    };
    entry.name = name.clone();
    if let Err(err) = save(&state, &settings) {
        return (
            StatusCode::INTERNAL_SERVER_ERROR,
            Json(json!({ "error": format!("The workspace could not be saved: {err}") })),
        )
            .into_response();
    }
    (
        StatusCode::OK,
        Json(json!({ "ok": true, "message": format!("It is now called {name}.") })),
    )
        .into_response()
}

/// Remove a workspace.
///
/// The conversations bound to the folder are kept: the folder is still there
/// and the history in it is not thrown away by renaming a label.
pub async fn remove_workspace(
    State(state): State<SharedState>,
    Json(request): Json<WorkspaceRequest>,
) -> Response {
    let mut settings = load(&state);
    let before = settings.workspaces.len();
    let removed = settings
        .workspaces
        .iter()
        .find(|entry| entry.id == request.id)
        .map(|entry| entry.folder.clone());
    settings.workspaces.retain(|entry| entry.id != request.id);
    if settings.workspaces.len() == before {
        return (
            StatusCode::NOT_FOUND,
            Json(json!({ "error": "There is no workspace with that id." })),
        )
            .into_response();
    }
    /* A project that is no longer there is not remembered as the one that
    was open last. */
    if let Some(folder) = &removed {
        if settings.last_project.as_deref() == Some(folder.as_str()) {
            settings.last_project = None;
        }
    }
    if let Err(err) = save(&state, &settings) {
        return (
            StatusCode::INTERNAL_SERVER_ERROR,
            Json(json!({ "error": format!("The workspace could not be saved: {err}") })),
        )
            .into_response();
    }
    /* The canonical store forgets the folder as well, so the rail stops
    offering it. The conversations bound to it are kept. */
    if let Some(folder) = removed {
        let store = state.sessions.read().await;
        let _ = store.remove_workspace(&folder);
    }
    (
        StatusCode::OK,
        Json(json!({
            "ok": true,
            "message": "The workspace was removed. Its conversations were kept.",
        })),
    )
        .into_response()
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The stage and the last project are remembered, so the room comes
    /// back the way it was left.
    #[test]
    fn the_stage_and_the_last_project_are_remembered() {
        let mut settings = AppSettings::default();
        assert!(!settings.stage_collapsed);
        assert!(settings.last_project.is_none());

        apply(
            &mut settings,
            SaveSettingsRequest {
                theme: None,
                accent: None,
                voice_id: None,
                avatar_enabled: None,
                default_request_policy: None,
                speak_replies: None,
                stage_collapsed: Some(true),
                last_project: Some("E:\\Xeloxy Agent APP".to_string()),
                keep_frames_on_device: None,
                expanded_workspaces: None,
                pinned_models: None,
                model_shortcuts: None,
                todos: None,
                sidebar_width: None,
                show_reasoning: None,
                toggles: None,
                auto_lock_minutes: None,
            },
        )
        .expect("the stage and the project are ordinary settings");

        assert!(settings.stage_collapsed);
        assert_eq!(
            settings.last_project.as_deref(),
            Some("E:\\Xeloxy Agent APP")
        );
    }

    /// An empty project name means "no project", not a missing value.
    #[test]
    fn an_empty_project_name_clears_the_last_project() {
        let mut settings = AppSettings {
            last_project: Some("E:\\Xeloxy".to_string()),
            ..AppSettings::default()
        };

        apply(
            &mut settings,
            SaveSettingsRequest {
                theme: None,
                accent: None,
                voice_id: None,
                avatar_enabled: None,
                default_request_policy: None,
                speak_replies: None,
                stage_collapsed: None,
                last_project: Some("   ".to_string()),
                keep_frames_on_device: None,
                expanded_workspaces: None,
                pinned_models: None,
                model_shortcuts: None,
                todos: None,
                sidebar_width: None,
                show_reasoning: None,
                toggles: None,
                auto_lock_minutes: None,
            },
        )
        .expect("an empty name is allowed");

        assert!(settings.last_project.is_none());
    }

    /// The setting that keeps the frames on this machine is ordinary.
    #[test]
    fn the_frames_can_be_kept_on_this_machine() {
        let mut settings = AppSettings::default();
        assert!(!settings.keep_frames_on_device);

        apply(
            &mut settings,
            SaveSettingsRequest {
                theme: None,
                accent: None,
                voice_id: None,
                avatar_enabled: None,
                default_request_policy: None,
                speak_replies: None,
                stage_collapsed: None,
                last_project: None,
                keep_frames_on_device: Some(true),
                expanded_workspaces: None,
                pinned_models: None,
                model_shortcuts: None,
                todos: None,
                sidebar_width: None,
                show_reasoning: None,
                toggles: None,
                auto_lock_minutes: None,
            },
        )
        .expect("the setting is allowed");

        assert!(settings.keep_frames_on_device);
    }

    /// A settings file written before these fields existed still loads.
    #[test]
    fn an_older_settings_file_still_loads() {
        let older = r#"{"theme":"dark","accent":"teal"}"#;
        let settings: AppSettings = serde_json::from_str(older).expect("the old file parses");
        assert!(!settings.stage_collapsed);
        assert!(settings.last_project.is_none());
        assert!(settings.expanded_workspaces.is_empty());
        assert!(settings.pinned_models.is_empty());
    }

    /// The open workspaces and the pinned models are kept in the profile.
    #[test]
    fn the_open_workspaces_and_the_pinned_models_are_remembered() {
        let mut settings = AppSettings::default();
        apply(
            &mut settings,
            SaveSettingsRequest {
                theme: None,
                accent: None,
                voice_id: None,
                avatar_enabled: None,
                default_request_policy: None,
                speak_replies: None,
                stage_collapsed: None,
                last_project: None,
                keep_frames_on_device: None,
                expanded_workspaces: Some(vec!["E:\\work".to_string()]),
                pinned_models: Some(vec!["nvidia-nim/nemotron".to_string()]),
                model_shortcuts: None,
                todos: None,
                sidebar_width: None,
                show_reasoning: None,
                toggles: None,
                auto_lock_minutes: None,
            },
        )
        .expect("the rail state is ordinary settings");

        assert_eq!(settings.expanded_workspaces, vec!["E:\\work".to_string()]);
        assert_eq!(
            settings.pinned_models,
            vec!["nvidia-nim/nemotron".to_string()]
        );
    }

    /// The to-do list belongs to the profile, so it comes back when the app
    /// opens.
    #[test]
    fn the_to_do_list_is_remembered() {
        let mut settings = AppSettings::default();
        assert!(settings.todos.is_empty());

        apply(
            &mut settings,
            SaveSettingsRequest {
                theme: None,
                accent: None,
                voice_id: None,
                avatar_enabled: None,
                default_request_policy: None,
                speak_replies: None,
                stage_collapsed: None,
                last_project: None,
                keep_frames_on_device: None,
                expanded_workspaces: None,
                pinned_models: None,
                model_shortcuts: None,
                todos: Some(vec![TodoEntry {
                    text: "Review the weekly report".to_string(),
                    done: false,
                    due: Some(1_800_000_000_000),
                    kind: "note".to_string(),
                    id: "rem_test".to_string(),
                    fired: false,
                    snoozed_until: None,
                }]),
                sidebar_width: None,
                show_reasoning: None,
                toggles: None,
                auto_lock_minutes: None,
            },
        )
        .expect("the to-do list is ordinary settings");

        assert_eq!(settings.todos.len(), 1);
        assert_eq!(settings.todos[0].text, "Review the weekly report");
        assert!(!settings.todos[0].done);
        assert_eq!(settings.todos[0].due, Some(1_800_000_000_000));
        assert_eq!(settings.todos[0].kind, "note");
    }

    /// A settings file written before the to-do list existed still loads.
    #[test]
    fn an_older_settings_file_has_no_to_do_list() {
        let older = r#"{"theme":"dark","accent":"teal"}"#;
        let settings: AppSettings = serde_json::from_str(older).expect("the old file parses");
        assert!(settings.todos.is_empty());
    }

    /// A reminder that has fired does not fire again because the interface
    /// saved the list from a copy it made before the reminder came due.
    #[test]
    fn saving_the_list_keeps_the_reminder_that_has_fired() {
        let mut settings = AppSettings {
            todos: vec![TodoEntry {
                text: "Call the workshop".to_string(),
                done: false,
                due: Some(1_800_000_000_000),
                kind: "alarm".to_string(),
                id: "rem_one".to_string(),
                fired: true,
                snoozed_until: None,
            }],
            ..AppSettings::default()
        };

        apply(
            &mut settings,
            SaveSettingsRequest {
                theme: None,
                accent: None,
                voice_id: None,
                avatar_enabled: None,
                default_request_policy: None,
                speak_replies: None,
                stage_collapsed: None,
                last_project: None,
                keep_frames_on_device: None,
                expanded_workspaces: None,
                pinned_models: None,
                model_shortcuts: None,
                todos: Some(vec![TodoEntry {
                    text: "Call the workshop".to_string(),
                    done: false,
                    due: Some(1_800_000_000_000),
                    kind: "alarm".to_string(),
                    id: "rem_one".to_string(),
                    fired: false,
                    snoozed_until: None,
                }]),
                sidebar_width: None,
                show_reasoning: None,
                toggles: None,
                auto_lock_minutes: None,
            },
        )
        .expect("the list is ordinary settings");

        assert!(settings.todos[0].fired);
    }

    /// A snooze belongs to the backend, so it survives a save of the list.
    #[test]
    fn saving_the_list_keeps_the_snooze() {
        let mut settings = AppSettings {
            todos: vec![TodoEntry {
                text: "Call the workshop".to_string(),
                done: false,
                due: Some(1_800_000_000_000),
                kind: "alarm".to_string(),
                id: "rem_one".to_string(),
                fired: false,
                snoozed_until: Some(1_800_000_300_000),
            }],
            ..AppSettings::default()
        };

        apply(
            &mut settings,
            SaveSettingsRequest {
                theme: None,
                accent: None,
                voice_id: None,
                avatar_enabled: None,
                default_request_policy: None,
                speak_replies: None,
                stage_collapsed: None,
                last_project: None,
                keep_frames_on_device: None,
                expanded_workspaces: None,
                pinned_models: None,
                model_shortcuts: None,
                todos: Some(vec![TodoEntry {
                    text: "Call the workshop".to_string(),
                    done: false,
                    due: Some(1_800_000_000_000),
                    kind: "alarm".to_string(),
                    id: "rem_one".to_string(),
                    fired: false,
                    snoozed_until: None,
                }]),
                sidebar_width: None,
                show_reasoning: None,
                toggles: None,
                auto_lock_minutes: None,
            },
        )
        .expect("the list is ordinary settings");

        assert_eq!(settings.todos[0].snoozed_until, Some(1_800_000_300_000));
    }

    /// The reasoning preference belongs to the profile, so a restart does
    /// not turn it back off.
    #[test]
    fn showing_reasoning_is_remembered() {
        let mut settings = AppSettings::default();
        assert!(!settings.show_reasoning);

        apply(
            &mut settings,
            SaveSettingsRequest {
                theme: None,
                accent: None,
                voice_id: None,
                avatar_enabled: None,
                default_request_policy: None,
                speak_replies: None,
                stage_collapsed: None,
                last_project: None,
                keep_frames_on_device: None,
                expanded_workspaces: None,
                pinned_models: None,
                model_shortcuts: None,
                todos: None,
                sidebar_width: None,
                show_reasoning: Some(true),
                toggles: None,
                auto_lock_minutes: None,
            },
        )
        .expect("the preference is ordinary settings");

        assert!(settings.show_reasoning);
    }

    /// The sidebar width belongs to the profile, so it comes back the way it
    /// was left.
    #[test]
    fn the_sidebar_width_is_remembered() {
        let mut settings = AppSettings::default();
        assert_eq!(settings.sidebar_width, 248);

        apply(
            &mut settings,
            SaveSettingsRequest {
                theme: None,
                accent: None,
                voice_id: None,
                avatar_enabled: None,
                default_request_policy: None,
                speak_replies: None,
                stage_collapsed: None,
                last_project: None,
                keep_frames_on_device: None,
                expanded_workspaces: None,
                pinned_models: None,
                model_shortcuts: None,
                todos: None,
                sidebar_width: Some(360),
                show_reasoning: None,
                toggles: None,
                auto_lock_minutes: None,
            },
        )
        .expect("the sidebar width is ordinary settings");

        assert_eq!(settings.sidebar_width, 360);
    }

    /// A drag that goes past the end of the window is still a width the
    /// person can use, so it is clamped rather than refused.
    #[test]
    fn the_sidebar_width_is_clamped() {
        let mut settings = AppSettings::default();

        apply(
            &mut settings,
            SaveSettingsRequest {
                theme: None,
                accent: None,
                voice_id: None,
                avatar_enabled: None,
                default_request_policy: None,
                speak_replies: None,
                stage_collapsed: None,
                last_project: None,
                keep_frames_on_device: None,
                expanded_workspaces: None,
                pinned_models: None,
                model_shortcuts: None,
                todos: None,
                sidebar_width: Some(9_000),
                show_reasoning: None,
                toggles: None,
                auto_lock_minutes: None,
            },
        )
        .expect("a wide drag is clamped, not refused");
        assert_eq!(settings.sidebar_width, MAX_SIDEBAR_WIDTH);

        apply(
            &mut settings,
            SaveSettingsRequest {
                theme: None,
                accent: None,
                voice_id: None,
                avatar_enabled: None,
                default_request_policy: None,
                speak_replies: None,
                stage_collapsed: None,
                last_project: None,
                keep_frames_on_device: None,
                expanded_workspaces: None,
                pinned_models: None,
                model_shortcuts: None,
                todos: None,
                sidebar_width: Some(10),
                show_reasoning: None,
                toggles: None,
                auto_lock_minutes: None,
            },
        )
        .expect("a narrow drag is clamped, not refused");
        assert_eq!(settings.sidebar_width, MIN_SIDEBAR_WIDTH);
    }

    /// A settings file written before the sidebar could be resized still
    /// loads, with the reference's width.
    #[test]
    fn an_older_settings_file_has_the_reference_sidebar_width() {
        let older = r#"{"theme":"dark","accent":"teal"}"#;
        let settings: AppSettings = serde_json::from_str(older).expect("the old file parses");
        assert_eq!(settings.sidebar_width, 248);
    }

    /// A shortcut is kept, so the key comes back when the app opens again.
    #[test]
    fn a_model_shortcut_is_kept() {
        let mut settings = AppSettings::default();

        apply(
            &mut settings,
            SaveSettingsRequest {
                theme: None,
                accent: None,
                voice_id: None,
                avatar_enabled: None,
                default_request_policy: None,
                speak_replies: None,
                stage_collapsed: None,
                last_project: None,
                keep_frames_on_device: None,
                expanded_workspaces: None,
                pinned_models: None,
                model_shortcuts: Some(
                    [("nvidia-nim/nemotron".to_string(), "ctrl+1".to_string())]
                        .into_iter()
                        .collect(),
                ),
                todos: None,
                sidebar_width: None,
                show_reasoning: None,
                toggles: None,
                auto_lock_minutes: None,
            },
        )
        .expect("a shortcut is ordinary settings");

        assert_eq!(
            settings.model_shortcuts.get("nvidia-nim/nemotron"),
            Some(&"ctrl+1".to_string())
        );
    }

    /// The key is written the way the app reads it, so a key that arrives in
    /// a different case still works.
    #[test]
    fn a_shortcut_key_is_stored_in_one_shape() {
        let mut settings = AppSettings::default();

        apply(
            &mut settings,
            SaveSettingsRequest {
                theme: None,
                accent: None,
                voice_id: None,
                avatar_enabled: None,
                default_request_policy: None,
                speak_replies: None,
                stage_collapsed: None,
                last_project: None,
                keep_frames_on_device: None,
                expanded_workspaces: None,
                pinned_models: None,
                model_shortcuts: Some(
                    [("local/llama".to_string(), " Ctrl+3 ".to_string())]
                        .into_iter()
                        .collect(),
                ),
                todos: None,
                sidebar_width: None,
                show_reasoning: None,
                toggles: None,
                auto_lock_minutes: None,
            },
        )
        .expect("a key with spaces around it is still a key");

        assert_eq!(
            settings.model_shortcuts.get("local/llama"),
            Some(&"ctrl+3".to_string())
        );
    }

    /// Two models may not share a key, because the key could only answer to
    /// one of them.
    #[test]
    fn two_models_may_not_share_a_key() {
        let mut settings = AppSettings::default();

        let answer = apply(
            &mut settings,
            SaveSettingsRequest {
                theme: None,
                accent: None,
                voice_id: None,
                avatar_enabled: None,
                default_request_policy: None,
                speak_replies: None,
                stage_collapsed: None,
                last_project: None,
                keep_frames_on_device: None,
                expanded_workspaces: None,
                pinned_models: None,
                model_shortcuts: Some(
                    [
                        ("nvidia-nim/nemotron".to_string(), "ctrl+1".to_string()),
                        ("local/llama".to_string(), "ctrl+1".to_string()),
                    ]
                    .into_iter()
                    .collect(),
                ),
                todos: None,
                sidebar_width: None,
                show_reasoning: None,
                toggles: None,
                auto_lock_minutes: None,
            },
        );

        assert!(answer.is_err(), "a key can only belong to one model");
        assert!(settings.model_shortcuts.is_empty());
    }

    /// A key the app does not know is refused rather than stored.
    #[test]
    fn an_unknown_key_is_refused() {
        let mut settings = AppSettings::default();

        let answer = apply(
            &mut settings,
            SaveSettingsRequest {
                theme: None,
                accent: None,
                voice_id: None,
                avatar_enabled: None,
                default_request_policy: None,
                speak_replies: None,
                stage_collapsed: None,
                last_project: None,
                keep_frames_on_device: None,
                expanded_workspaces: None,
                pinned_models: None,
                model_shortcuts: Some(
                    [("nvidia-nim/nemotron".to_string(), "ctrl+0".to_string())]
                        .into_iter()
                        .collect(),
                ),
                todos: None,
                sidebar_width: None,
                show_reasoning: None,
                toggles: None,
                auto_lock_minutes: None,
            },
        );

        assert!(answer.is_err(), "ctrl+0 is not a shortcut");
        assert!(settings.model_shortcuts.is_empty());
    }

    /// A shortcut without a model is refused, because there would be nothing
    /// for the key to answer to.
    #[test]
    fn a_shortcut_without_a_model_is_refused() {
        let mut settings = AppSettings::default();

        let answer = apply(
            &mut settings,
            SaveSettingsRequest {
                theme: None,
                accent: None,
                voice_id: None,
                avatar_enabled: None,
                default_request_policy: None,
                speak_replies: None,
                stage_collapsed: None,
                last_project: None,
                keep_frames_on_device: None,
                expanded_workspaces: None,
                pinned_models: None,
                model_shortcuts: Some(
                    [("  ".to_string(), "ctrl+1".to_string())]
                        .into_iter()
                        .collect(),
                ),
                todos: None,
                sidebar_width: None,
                show_reasoning: None,
                toggles: None,
                auto_lock_minutes: None,
            },
        );

        assert!(answer.is_err(), "a shortcut needs a model");
        assert!(settings.model_shortcuts.is_empty());
    }

    /// An empty map clears the shortcuts, so a person can take them all back.
    #[test]
    fn an_empty_map_clears_the_shortcuts() {
        let mut settings = AppSettings::default();
        settings
            .model_shortcuts
            .insert("nvidia-nim/nemotron".to_string(), "ctrl+1".to_string());

        apply(
            &mut settings,
            SaveSettingsRequest {
                theme: None,
                accent: None,
                voice_id: None,
                avatar_enabled: None,
                default_request_policy: None,
                speak_replies: None,
                stage_collapsed: None,
                last_project: None,
                keep_frames_on_device: None,
                expanded_workspaces: None,
                pinned_models: None,
                model_shortcuts: Some(std::collections::BTreeMap::new()),
                todos: None,
                sidebar_width: None,
                show_reasoning: None,
                toggles: None,
                auto_lock_minutes: None,
            },
        )
        .expect("an empty map is a real answer");

        assert!(settings.model_shortcuts.is_empty());
    }

    /// A settings file written before the shortcuts existed still loads.
    #[test]
    fn an_older_settings_file_has_no_shortcuts() {
        let older = r#"{"theme":"dark","accent":"teal"}"#;
        let settings: AppSettings = serde_json::from_str(older).expect("the old file parses");
        assert!(settings.model_shortcuts.is_empty());
    }

    /// The time to lock after is one of the three the app offers.
    #[test]
    fn the_time_to_lock_after_is_one_of_the_three() {
        let mut settings = AppSettings::default();

        apply(
            &mut settings,
            SaveSettingsRequest {
                theme: None,
                accent: None,
                voice_id: None,
                avatar_enabled: None,
                default_request_policy: None,
                speak_replies: None,
                stage_collapsed: None,
                last_project: None,
                keep_frames_on_device: None,
                expanded_workspaces: None,
                pinned_models: None,
                model_shortcuts: None,
                todos: None,
                sidebar_width: None,
                show_reasoning: None,
                toggles: None,
                auto_lock_minutes: Some(5),
            },
        )
        .expect("five minutes is one of the choices");

        assert_eq!(settings.auto_lock_minutes, 5);
    }

    /// A time the app does not offer is refused rather than stored.
    #[test]
    fn a_time_the_app_does_not_offer_is_refused() {
        let mut settings = AppSettings::default();

        let answer = apply(
            &mut settings,
            SaveSettingsRequest {
                theme: None,
                accent: None,
                voice_id: None,
                avatar_enabled: None,
                default_request_policy: None,
                speak_replies: None,
                stage_collapsed: None,
                last_project: None,
                keep_frames_on_device: None,
                expanded_workspaces: None,
                pinned_models: None,
                model_shortcuts: None,
                todos: None,
                sidebar_width: None,
                show_reasoning: None,
                toggles: None,
                auto_lock_minutes: Some(7),
            },
        );

        assert!(answer.is_err(), "seven minutes is not a choice");
        assert_eq!(settings.auto_lock_minutes, 0);
    }

    /// A settings file written before the lock time existed still loads.
    #[test]
    fn an_older_settings_file_has_no_lock_time() {
        let older = r#"{"theme":"dark","accent":"teal"}"#;
        let settings: AppSettings = serde_json::from_str(older).expect("the old file parses");
        assert_eq!(settings.auto_lock_minutes, 0);
    }
}
