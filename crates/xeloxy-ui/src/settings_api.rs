//! The settings and the workspace registry.
//!
//! The settings live in the profile directory, so they belong to this
//! machine and travel with it. The workspaces are here too: a workspace is
//! a folder the person has named, and the conversations are bound to that
//! folder.
//!
//! Nothing here is a secret. The provider keys and the local password live
//! in the OS vault.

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
}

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

impl Default for AppSettings {
    fn default() -> Self {
        Self {
            theme: default_theme(),
            accent: default_accent(),
            voice_id: None,
            avatar_enabled: default_true(),
            default_request_policy: default_policy(),
            speak_replies: false,
            workspaces: Vec::new(),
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
    let path = state.paths.config_dir().join("settings.json");
    std::fs::read_to_string(&path)
        .ok()
        .and_then(|raw| serde_json::from_str(&raw).ok())
        .unwrap_or_default()
}

/// Write the settings to the profile directory.
pub fn save(state: &AppState, settings: &AppSettings) -> std::io::Result<()> {
    let path = state.paths.config_dir().join("settings.json");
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
    Ok(())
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

/// Add a workspace.
pub async fn add_workspace(
    State(state): State<SharedState>,
    Json(request): Json<AddWorkspaceRequest>,
) -> Response {
    let name = request.name.trim().to_string();
    let folder = request.folder.trim().to_string();
    if name.is_empty() || folder.is_empty() {
        return (
            StatusCode::BAD_REQUEST,
            Json(json!({ "error": "A workspace needs a name and a folder." })),
        )
            .into_response();
    }

    let mut settings = load(&state);
    if settings
        .workspaces
        .iter()
        .any(|entry| entry.folder.eq_ignore_ascii_case(&folder))
    {
        return (
            StatusCode::BAD_REQUEST,
            Json(json!({ "error": "That folder is already a workspace." })),
        )
            .into_response();
    }

    let entry = WorkspaceEntry {
        id: format!("ws-{}", uuid::Uuid::new_v4()),
        name: name.clone(),
        folder: folder.clone(),
    };
    settings.workspaces.push(entry.clone());
    if let Err(err) = save(&state, &settings) {
        return (
            StatusCode::INTERNAL_SERVER_ERROR,
            Json(json!({ "error": format!("The workspace could not be saved: {err}") })),
        )
            .into_response();
    }

    (
        StatusCode::CREATED,
        Json(json!({ "ok": true, "workspace": entry, "message": format!("{name} was added.") })),
    )
        .into_response()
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
    settings.workspaces.retain(|entry| entry.id != request.id);
    if settings.workspaces.len() == before {
        return (
            StatusCode::NOT_FOUND,
            Json(json!({ "error": "There is no workspace with that id." })),
        )
            .into_response();
    }
    if let Err(err) = save(&state, &settings) {
        return (
            StatusCode::INTERNAL_SERVER_ERROR,
            Json(json!({ "error": format!("The workspace could not be saved: {err}") })),
        )
            .into_response();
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
