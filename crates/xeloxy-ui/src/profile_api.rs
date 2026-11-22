//! The local profile.
//!
//! XELOXY has no cloud account. The person who uses it has a name and,
//! optionally, a password, and both live on this machine. The name is in
//! the profile directory; the password is in the OS vault, so it is
//! encrypted by the operating system and never written to a file the app
//! owns.
//!
//! The password is not a secret that can be recovered: it is compared with
//! the one in the vault and then forgotten. That is enough to keep a
//! stranger out of a shared machine, and it is honest about what it does.

use axum::extract::State;
use axum::http::StatusCode;
use axum::response::{IntoResponse, Response};
use axum::Json;
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};

use crate::state::{AppState, SharedState};

/// The vault entry that holds the local password.
pub const PASSWORD_ENTRY: &str = "profile/local-password";

/// The profile record on disk.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct LocalProfile {
    /// The name the person chose.
    #[serde(default)]
    pub name: String,
    /// When the profile was created.
    #[serde(default)]
    pub created_at: Option<String>,
}

/// What the interface is told about the profile.
///
/// The password itself is never in here. The interface only learns that one
/// is set.
#[derive(Debug, Clone, Serialize)]
pub struct ProfileView {
    /// The name, empty when the profile has not been set up.
    pub name: String,
    /// Whether a password is set.
    pub has_password: bool,
    /// Whether the profile has been set up at all.
    pub configured: bool,
    /// Whether the profile is locked right now.
    pub locked: bool,
    /// When the profile was created.
    pub created_at: Option<String>,
}

impl ProfileView {
    fn of(profile: &LocalProfile, has_password: bool, locked: bool) -> Self {
        let configured = !profile.name.trim().is_empty();
        Self {
            name: profile.name.clone(),
            has_password,
            configured,
            locked,
            created_at: profile.created_at.clone(),
        }
    }
}

/// Read the profile record from the profile directory.
pub fn load(state: &AppState) -> LocalProfile {
    let path = state.paths.config_dir().join("profile.json");
    std::fs::read_to_string(&path)
        .ok()
        .and_then(|raw| serde_json::from_str(&raw).ok())
        .unwrap_or_default()
}

/// Write the profile record to the profile directory.
fn save(state: &SharedState, profile: &LocalProfile) -> std::io::Result<()> {
    let path = state.paths.config_dir().join("profile.json");
    let raw = serde_json::to_string_pretty(profile)
        .map_err(|err| std::io::Error::new(std::io::ErrorKind::InvalidData, err))?;
    std::fs::write(path, raw)
}

/// Whether a local password is set.
fn has_password(state: &SharedState) -> bool {
    state.vault.load(PASSWORD_ENTRY).is_ok()
}

/// The profile, as the interface sees it.
pub async fn show(State(state): State<SharedState>) -> Json<Value> {
    let profile = load(&state);
    let view = ProfileView::of(&profile, has_password(&state), state.is_locked());
    Json(json!({ "ok": true, "profile": view }))
}

/// What the person sends to set the profile up.
#[derive(Debug, Deserialize)]
pub struct SetupProfileRequest {
    /// The name to show. It may be anything the person likes.
    pub name: String,
    /// The local password. It is optional, and it goes to the vault.
    #[serde(default)]
    pub password: String,
}

/// Set the local profile up.
pub async fn setup(
    State(state): State<SharedState>,
    Json(request): Json<SetupProfileRequest>,
) -> Response {
    let name = request.name.trim().to_string();
    if name.is_empty() {
        return (
            StatusCode::BAD_REQUEST,
            Json(json!({ "error": "Give the profile a name." })),
        )
            .into_response();
    }

    /* The name may be changed later, and the date the profile was made
    stays as it was. */
    let previous = load(&state);
    let profile = LocalProfile {
        name: name.clone(),
        created_at: previous
            .created_at
            .filter(|stamp| !stamp.trim().is_empty())
            .or_else(|| Some(xeloxy_core::now_ms().to_string())),
    };
    if let Err(err) = save(&state, &profile) {
        return (
            StatusCode::INTERNAL_SERVER_ERROR,
            Json(json!({ "error": format!("The profile could not be saved: {err}") })),
        )
            .into_response();
    }

    if !request.password.is_empty() {
        if let Err(err) = state.vault.store(
            PASSWORD_ENTRY,
            &request.password,
            xeloxy_security::CredentialKind::Generic,
        ) {
            return (
                StatusCode::INTERNAL_SERVER_ERROR,
                Json(json!({ "error": format!("The password could not be stored: {err}") })),
            )
                .into_response();
        }
    }

    (
        StatusCode::OK,
        Json(json!({
            "ok": true,
            "profile": ProfileView::of(&profile, has_password(&state), state.is_locked()),
            "message": format!("Welcome, {name}."),
        })),
    )
        .into_response()
}

/// What the person sends to sign in.
#[derive(Debug, Deserialize)]
pub struct SignInRequest {
    /// The local password.
    pub password: String,
}

/// Sign in to the local profile.
///
/// The comparison is done by the vault: the entered password is checked
/// against the stored one and nothing is kept.
pub async fn signin(
    State(state): State<SharedState>,
    Json(request): Json<SignInRequest>,
) -> Response {
    if !has_password(&state) {
        return (
            StatusCode::OK,
            Json(json!({ "ok": true, "message": "This profile has no password." })),
        )
            .into_response();
    }

    let stored = state.vault.load(PASSWORD_ENTRY);
    let entered = request.password;
    let matches = match stored {
        Ok(secret) => secret.expose() == entered,
        Err(_) => false,
    };

    if matches {
        /* The profile is open now. The server stops refusing the API. */
        state.set_locked(false);
        (
            StatusCode::OK,
            Json(json!({ "ok": true, "message": "Signed in." })),
        )
            .into_response()
    } else {
        (
            StatusCode::UNAUTHORIZED,
            Json(json!({ "ok": false, "error": "That password is not right." })),
        )
            .into_response()
    }
}

/// Lock the profile.
///
/// The server stops answering the API until the password is given again.
/// A profile with no password cannot be locked, because there would be no
/// way back in.
pub async fn lock(State(state): State<SharedState>) -> Response {
    if !has_password(&state) {
        return (
            StatusCode::BAD_REQUEST,
            Json(json!({
                "ok": false,
                "error": "This profile has no password, so there is nothing to unlock it with.",
            })),
        )
            .into_response();
    }
    state.set_locked(true);
    (
        StatusCode::OK,
        Json(json!({
            "ok": true,
            "locked": true,
            "message": "XELOXY is locked.",
        })),
    )
        .into_response()
}

/// What the person sends to set or change the password.
#[derive(Debug, Deserialize)]
pub struct SetPasswordRequest {
    /// The new password.
    pub password: String,
    /// The password that is set now, when there is one.
    #[serde(default)]
    pub current: String,
}

/// Set the local password, or change it.
///
/// A password that is already set can only be changed by giving the one
/// that is set now. The new password goes to the vault and is never written
/// to a file the app owns.
pub async fn set_password(
    State(state): State<SharedState>,
    Json(request): Json<SetPasswordRequest>,
) -> Response {
    let password = request.password.trim().to_string();
    if password.is_empty() {
        return (
            StatusCode::BAD_REQUEST,
            Json(json!({ "error": "Give the profile a password." })),
        )
            .into_response();
    }

    if has_password(&state) {
        let stored = state.vault.load(PASSWORD_ENTRY);
        let matches = match stored {
            Ok(secret) => secret.expose() == request.current,
            Err(_) => false,
        };
        if !matches {
            return (
                StatusCode::UNAUTHORIZED,
                Json(json!({
                    "ok": false,
                    "error": "The password that is set now is not right.",
                })),
            )
                .into_response();
        }
    }

    if let Err(err) = state.vault.store(
        PASSWORD_ENTRY,
        &password,
        xeloxy_security::CredentialKind::Generic,
    ) {
        return (
            StatusCode::INTERNAL_SERVER_ERROR,
            Json(json!({ "error": format!("The password could not be stored: {err}") })),
        )
            .into_response();
    }

    /* The person is in, so the profile stays open. */
    state.set_locked(false);
    (
        StatusCode::OK,
        Json(json!({
            "ok": true,
            "profile": ProfileView::of(&load(&state), true, state.is_locked()),
            "message": "The password was set.",
        })),
    )
        .into_response()
}

/// The request that removes the local password.
#[derive(Debug, Deserialize)]
pub struct RemovePasswordRequest {
    /// The password that is set now.
    #[serde(default)]
    pub current: String,
}

/// Remove the local password, so the profile opens without one.
///
/// The password that is set now has to be given first. Without that,
/// anything that could reach the local API could take the lock off the
/// profile, which is the one thing the lock is there to stop.
pub async fn remove_password(
    State(state): State<SharedState>,
    Json(request): Json<RemovePasswordRequest>,
) -> Response {
    if has_password(&state) {
        let stored = state.vault.load(PASSWORD_ENTRY);
        let matches = match stored {
            Ok(secret) => secret.expose() == request.current,
            Err(_) => false,
        };
        if !matches {
            return (
                StatusCode::UNAUTHORIZED,
                Json(json!({
                    "ok": false,
                    "error": "The password that is set now is not right.",
                })),
            )
                .into_response();
        }
    }

    let removed = state.vault.delete(PASSWORD_ENTRY).unwrap_or(false);
    /* A profile with no password cannot be locked, so it is open now. */
    state.set_locked(false);
    (
        StatusCode::OK,
        Json(json!({
            "ok": true,
            "removed": removed,
            "profile": ProfileView::of(&load(&state), has_password(&state), state.is_locked()),
            "message": if removed { "The password was removed." } else { "There was no password." },
        })),
    )
        .into_response()
}
