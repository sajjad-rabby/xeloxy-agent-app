//! The profile's own data: the other profiles on this machine, the export
//! and the removal.
//!
//! A profile is a folder. The profiles on this machine sit beside each
//! other, so the folder the active profile is in is where the others are
//! looked for. Nothing is written down about them: the folders themselves
//! are the list, so a profile copied by hand is a profile the app knows.

use std::path::{Path, PathBuf};

use axum::extract::State;
use axum::http::StatusCode;
use axum::response::{IntoResponse, Response};
use axum::Json;
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use xeloxy_core::XeloxyPaths;

use crate::state::SharedState;
use crate::zip::ZipWriter;

/// The file that says a profile is to be removed at the next start.
///
/// The profile cannot be removed while the app is using it, so the request
/// is left in a marker and the shell carries it out at the next start.
pub const DELETE_MARKER: &str = "profile-delete.pending";

/// Where the marker for one profile is written.
///
/// The marker sits beside the profile rather than inside it. A marker
/// inside the profile is taken away with the profile it asks to remove, and
/// it travels with an export, so the copy that was imported somewhere else
/// would ask for its own removal. The profile's own folder name is in the
/// file name, so two profiles can be waiting at the same time.
pub fn delete_marker_path(paths: &XeloxyPaths) -> PathBuf {
    let folder = paths
        .root()
        .file_name()
        .map(|name| name.to_string_lossy().to_string())
        .unwrap_or_else(|| "profile".to_string());
    let parent = match paths.root().parent() {
        Some(parent) if !parent.as_os_str().is_empty() => parent.to_path_buf(),
        _ => paths.root().to_path_buf(),
    };
    parent.join(format!("{DELETE_MARKER}.{folder}"))
}

/// Whether the marker names the profile that is being opened.
///
/// The marker is a request to remove one profile. If it names another one,
/// the profile that is open is not the one that was asked for, so nothing
/// is removed.
fn marker_names_this_profile(raw: &str, root: &Path) -> bool {
    let named = PathBuf::from(raw.trim());
    let named = std::fs::canonicalize(&named).unwrap_or(named);
    let root = std::fs::canonicalize(root).unwrap_or_else(|_| root.to_path_buf());
    named == root
}

/// The folders of a profile that are never part of an export.
///
/// The logs are transient, the backups are copies of the profile itself,
/// and the Python environment is built again when it is needed.
const SKIPPED_FOLDERS: [&str; 3] = ["logs", "backups", "python"];

/// The folders inside the configuration that are never part of an export.
///
/// The sidecar's cache holds the models it downloaded, which are large and
/// are fetched again when they are needed. Its home holds a copy of the
/// profile's own skills, which is made again at every start.
const SKIPPED_CONFIG_FOLDERS: [&str; 2] = ["config/engine/cache", "config/engine/home"];

/// One profile on this machine.
#[derive(Debug, Clone, Serialize)]
pub struct ProfileEntry {
    /// The name the person gave it.
    pub name: String,
    /// Where it lives.
    pub path: String,
    /// Whether this is the profile the app is using now.
    pub active: bool,
}

/// The folder the profiles live in.
///
/// A profile is a folder, and the profiles sit beside each other, so the
/// folder the active profile is in is where the others are looked for.
pub fn profiles_folder(paths: &XeloxyPaths) -> Option<PathBuf> {
    let parent = paths.root().parent()?;
    if parent.as_os_str().is_empty() {
        return None;
    }
    Some(parent.to_path_buf())
}

/// Whether a folder holds a profile.
fn is_a_profile(folder: &Path) -> bool {
    folder.join("config").join("xeloxy.json").is_file()
        || folder.join("config").join("profile.json").is_file()
}

/// Whether two paths point at the same folder.
fn same_folder(left: &Path, right: &Path) -> bool {
    let normalise = |path: &Path| {
        std::fs::canonicalize(path)
            .unwrap_or_else(|_| path.to_path_buf())
            .to_string_lossy()
            .to_lowercase()
    };
    normalise(left) == normalise(right)
}

/// The name a profile goes by.
///
/// The name the person chose is in the profile record. A folder that has
/// no record yet is named after the folder itself.
pub fn profile_name(folder: &Path) -> String {
    let record = folder.join("config").join("profile.json");
    if let Ok(raw) = std::fs::read_to_string(&record) {
        if let Ok(profile) = serde_json::from_str::<serde_json::Value>(&raw) {
            if let Some(name) = profile.get("name").and_then(|value| value.as_str()) {
                let name = name.trim();
                if !name.is_empty() {
                    return name.to_string();
                }
            }
        }
    }
    folder
        .file_name()
        .map(|name| name.to_string_lossy().to_string())
        .unwrap_or_else(|| "Profile".to_string())
}

/// The profiles on this machine.
pub fn list(paths: &XeloxyPaths) -> Vec<ProfileEntry> {
    let mut entries: Vec<ProfileEntry> = Vec::new();
    if let Some(parent) = profiles_folder(paths) {
        if let Ok(read) = std::fs::read_dir(&parent) {
            for item in read.flatten() {
                let folder = item.path();
                if !folder.is_dir() || !is_a_profile(&folder) {
                    continue;
                }
                entries.push(ProfileEntry {
                    name: profile_name(&folder),
                    path: folder.to_string_lossy().to_string(),
                    active: same_folder(&folder, paths.root()),
                });
            }
        }
    }
    /* The active profile is always in the list, even when its folder is
    not beside the others. */
    if !entries.iter().any(|entry| entry.active) {
        entries.push(ProfileEntry {
            name: profile_name(paths.root()),
            path: paths.root().to_string_lossy().to_string(),
            active: true,
        });
    }
    entries.sort_by(|left, right| {
        right
            .active
            .cmp(&left.active)
            .then_with(|| left.name.to_lowercase().cmp(&right.name.to_lowercase()))
    });
    entries
}

/// The profiles, as the interface sees them.
pub async fn show_profiles(State(state): State<SharedState>) -> Json<Value> {
    Json(json!({
        "ok": true,
        "profiles": list(&state.paths),
        "folder": profiles_folder(&state.paths)
            .map(|folder| folder.to_string_lossy().to_string())
            .unwrap_or_default(),
    }))
}

/// What the person sends to make a new profile.
#[derive(Debug, Deserialize)]
pub struct CreateProfileRequest {
    /// The name to give it.
    pub name: String,
}

/// A folder name made from a profile name.
///
/// The name the person chose is kept in the profile record. The folder is
/// named after it in a way a file system accepts.
fn folder_name(name: &str) -> String {
    let mut slug = String::new();
    for character in name.chars() {
        if character.is_ascii_alphanumeric() {
            slug.push(character.to_ascii_lowercase());
        } else {
            slug.push('-');
        }
    }
    let slug = slug.trim_matches('-').to_string();
    if slug.is_empty() {
        "profile".to_string()
    } else {
        slug
    }
}

/// Make a new profile beside the active one.
pub async fn create_profile(
    State(state): State<SharedState>,
    Json(request): Json<CreateProfileRequest>,
) -> Response {
    let name = request.name.trim().to_string();
    if name.is_empty() {
        return (
            StatusCode::BAD_REQUEST,
            Json(json!({ "error": "Give the profile a name." })),
        )
            .into_response();
    }
    let Some(folder) = profiles_folder(&state.paths) else {
        return (
            StatusCode::BAD_REQUEST,
            Json(json!({ "error": "There is no folder to put a new profile in." })),
        )
            .into_response();
    };

    let mut path = folder.join(folder_name(&name));
    /* Two profiles may not share a folder, so a name that is taken gets a
    number after it. */
    let mut number = 2;
    while path.exists() {
        path = folder.join(format!("{}-{}", folder_name(&name), number));
        number += 1;
    }

    let paths = XeloxyPaths::new(&path);
    if let Err(err) = paths.ensure() {
        return (
            StatusCode::INTERNAL_SERVER_ERROR,
            Json(json!({ "error": format!("The profile could not be made: {err}") })),
        )
            .into_response();
    }
    /* The configuration is written now, so the folder is a profile and the
    app knows about it before it is opened. */
    if let Err(err) = xeloxy_core::AppConfig::load(&paths) {
        tracing::warn!(target: "xeloxy::ui", "the new profile has no configuration: {err}");
    }
    let record = json!({
        "name": name,
        "created_at": xeloxy_core::now_ms().to_string(),
    });
    if let Err(err) = std::fs::write(
        paths.config_dir().join("profile.json"),
        serde_json::to_string_pretty(&record).unwrap_or_default(),
    ) {
        return (
            StatusCode::INTERNAL_SERVER_ERROR,
            Json(json!({ "error": format!("The profile could not be made: {err}") })),
        )
            .into_response();
    }

    (
        StatusCode::CREATED,
        Json(json!({
            "ok": true,
            "profile": ProfileEntry {
                name: name.clone(),
                path: path.to_string_lossy().to_string(),
                active: false,
            },
            "message": format!("{name} was made."),
        })),
    )
        .into_response()
}

/// What the person sends to switch to another profile.
#[derive(Debug, Deserialize)]
pub struct SwitchProfileRequest {
    /// The folder of the profile to open.
    pub path: String,
}

/// Open another profile.
///
/// The app is started again on the profile that was chosen. The pointer
/// next to the program is written as well, so a copy that is opened by
/// hand later opens the same profile.
pub async fn switch_profile(
    State(state): State<SharedState>,
    Json(request): Json<SwitchProfileRequest>,
) -> Response {
    let wanted = PathBuf::from(request.path.trim());
    let known = list(&state.paths);
    let Some(entry) = known
        .iter()
        .find(|entry| same_folder(Path::new(&entry.path), &wanted))
    else {
        return (
            StatusCode::BAD_REQUEST,
            Json(json!({ "error": "That is not a profile on this machine." })),
        )
            .into_response();
    };
    if entry.active {
        return (
            StatusCode::OK,
            Json(json!({ "ok": true, "message": "This profile is already open." })),
        )
            .into_response();
    }

    /* The pointer is a convenience for a copy that is opened by hand. The
    app that is running now is told which profile to open, so the
    pointer is not needed for the switch itself. */
    if let Some(pointer) = xeloxy_core::profile_pointer_path() {
        if let Err(err) = std::fs::write(&pointer, entry.path.as_bytes()) {
            tracing::warn!(
                target: "xeloxy::ui",
                "the profile pointer could not be written: {err}"
            );
        }
    }

    let restarted = state.restart_on(&entry.path).await;
    (
        StatusCode::OK,
        Json(json!({
            "ok": true,
            "restarted": restarted,
            "profile": entry,
            "message": if restarted {
                format!("XELOXY is restarting on {}.", entry.name)
            } else {
                format!("Open XELOXY again to use {}.", entry.name)
            },
        })),
    )
        .into_response()
}

/// The files that go into an export.
fn files_to_export(root: &Path) -> Vec<(String, PathBuf)> {
    let mut found = Vec::new();
    walk(root, root, &mut found);
    found.sort();
    found
}

/// Walk a folder and collect the files that belong in the export.
fn walk(root: &Path, folder: &Path, found: &mut Vec<(String, PathBuf)>) {
    let Ok(entries) = std::fs::read_dir(folder) else {
        return;
    };
    for entry in entries.flatten() {
        let path = entry.path();
        let Ok(kind) = entry.file_type() else {
            continue;
        };
        let name = entry.file_name().to_string_lossy().to_string();
        let relative = path
            .strip_prefix(root)
            .unwrap_or(&path)
            .to_string_lossy()
            .replace('\\', "/");
        if kind.is_dir() {
            if folder == root && SKIPPED_FOLDERS.contains(&name.as_str()) {
                continue;
            }
            if SKIPPED_CONFIG_FOLDERS.contains(&relative.as_str()) {
                continue;
            }
            walk(root, &path, found);
            continue;
        }
        if !kind.is_file() {
            continue;
        }
        // A pending removal never travels with an export: the copy that was
        // imported somewhere else must not ask for its own removal.
        let file_name = relative.rsplit('/').next().unwrap_or("");
        if file_name.starts_with(DELETE_MARKER) {
            continue;
        }
        found.push((relative, path));
    }
}

/// What the export wrote.
#[derive(Debug, Clone, Serialize)]
pub struct ExportReport {
    /// Where the file is.
    pub path: String,
    /// How many files went into it.
    pub files: usize,
    /// How many bytes it holds.
    pub bytes: u64,
}

/// Write the profile to a file.
///
/// The export holds the profile's own data: its configuration, its memory,
/// its skills and its servers. The logs, the earlier backups and the
/// Python environment are left out, because they are either transient or
/// built again when they are needed.
pub async fn export(State(state): State<SharedState>) -> Response {
    let paths = state.paths.clone();
    let files = files_to_export(paths.root());
    let folder = profiles_folder(&paths)
        .unwrap_or_else(|| paths.root().to_path_buf())
        .join("backups");
    let stamp = chrono::Local::now().format("%Y%m%d-%H%M%S").to_string();
    let file = folder.join(format!(
        "{}-{stamp}.zip",
        folder_name(&profile_name(paths.root()))
    ));

    let mut writer = match ZipWriter::create(&file) {
        Ok(writer) => writer,
        Err(err) => {
            return (
                StatusCode::INTERNAL_SERVER_ERROR,
                Json(json!({ "error": format!("The export could not be started: {err}") })),
            )
                .into_response();
        }
    };
    let mut written = 0usize;
    for (name, path) in &files {
        match writer.add_file(name, path) {
            Ok(_) => written += 1,
            Err(err) => {
                tracing::warn!(target: "xeloxy::ui", "the file {name} could not be exported: {err}");
            }
        }
    }
    let bytes = match writer.finish() {
        Ok(bytes) => bytes,
        Err(err) => {
            return (
                StatusCode::INTERNAL_SERVER_ERROR,
                Json(json!({ "error": format!("The export could not be finished: {err}") })),
            )
                .into_response();
        }
    };

    let report = ExportReport {
        path: file.to_string_lossy().to_string(),
        files: written,
        bytes,
    };
    (
        StatusCode::OK,
        Json(json!({
            "ok": true,
            "export": report,
            "message": format!("{written} file(s) were written to {}.", report.path),
        })),
    )
        .into_response()
}

/// What the person sends to remove the profile.
#[derive(Debug, Deserialize)]
pub struct DeleteProfileRequest {
    /// The name of the profile, typed back to confirm.
    pub confirm: String,
}

/// Remove the profile.
///
/// The profile cannot be removed while the app is using it, so the request
/// is left in a marker and the shell carries it out at the next start. The
/// name has to be typed back, so a stray click cannot remove anything.
pub async fn delete_profile(
    State(state): State<SharedState>,
    Json(request): Json<DeleteProfileRequest>,
) -> Response {
    let name = profile_name(state.paths.root());
    if !request.confirm.trim().eq_ignore_ascii_case(&name) {
        return (
            StatusCode::BAD_REQUEST,
            Json(json!({ "error": "Type the name of the profile to confirm." })),
        )
            .into_response();
    }

    let marker = delete_marker_path(&state.paths);
    if let Some(parent) = marker.parent() {
        let _ = std::fs::create_dir_all(parent);
    }
    if let Err(err) = std::fs::write(&marker, state.paths.root().to_string_lossy().as_bytes()) {
        return (
            StatusCode::INTERNAL_SERVER_ERROR,
            Json(json!({ "error": format!("The removal could not be prepared: {err}") })),
        )
            .into_response();
    }

    (
        StatusCode::OK,
        Json(json!({
            "ok": true,
            "message": format!(
                "{name} is removed the next time XELOXY starts. Export it first if you want to keep it."
            ),
        })),
    )
        .into_response()
}

/// Remove the profile when a removal asked for it.
///
/// The marker is read here, before the app opens the profile, and the
/// folder is taken away then. The marker has to name this profile: a
/// marker that names another one is left where it is and nothing is
/// removed, because the profile that is open is not the one that was asked
/// for.
pub fn apply_a_scheduled_delete(paths: &XeloxyPaths) -> bool {
    let marker = delete_marker_path(paths);
    if !marker.is_file() {
        return false;
    }
    let Ok(raw) = std::fs::read_to_string(&marker) else {
        tracing::warn!(
            target: "xeloxy::ui",
            "the removal marker at {} could not be read, so nothing was removed",
            marker.display()
        );
        return false;
    };
    if !marker_names_this_profile(&raw, paths.root()) {
        tracing::warn!(
            target: "xeloxy::ui",
            "the removal marker at {} names another profile, so nothing was removed",
            marker.display()
        );
        return false;
    }
    let root = paths.root().to_path_buf();
    match std::fs::remove_dir_all(&root) {
        Ok(()) => {
            let _ = std::fs::remove_file(&marker);
            tracing::info!(
                target: "xeloxy::ui",
                "the profile at {} was removed because a removal asked for it",
                root.display()
            );
            true
        }
        Err(err) => {
            tracing::warn!(
                target: "xeloxy::ui",
                "the profile at {} could not be removed: {err}",
                root.display()
            );
            false
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn profile(dir: &Path, name: &str) -> PathBuf {
        let folder = dir.join(name);
        std::fs::create_dir_all(folder.join("config")).unwrap();
        std::fs::write(
            folder.join("config").join("profile.json"),
            format!("{{\"name\":\"{name}\"}}"),
        )
        .unwrap();
        folder
    }

    /// The profiles beside the active one are found.
    #[test]
    fn the_profiles_beside_the_active_one_are_found() {
        let dir = tempfile::tempdir().unwrap();
        profile(dir.path(), "work");
        profile(dir.path(), "home");
        std::fs::create_dir_all(dir.path().join("cache")).unwrap();

        let paths = XeloxyPaths::new(dir.path().join("work"));
        let found = list(&paths);
        let names: Vec<&str> = found.iter().map(|entry| entry.name.as_str()).collect();
        assert_eq!(names, vec!["work", "home"]);
        assert!(found[0].active, "the profile in use is marked");
        assert!(!found[1].active);
    }

    /// A folder that is not a profile is not offered.
    #[test]
    fn a_folder_that_is_not_a_profile_is_not_offered() {
        let dir = tempfile::tempdir().unwrap();
        profile(dir.path(), "work");
        std::fs::create_dir_all(dir.path().join("notes")).unwrap();

        let paths = XeloxyPaths::new(dir.path().join("work"));
        assert_eq!(list(&paths).len(), 1);
    }

    /// The active profile is in the list even when it stands alone.
    #[test]
    fn the_active_profile_is_always_in_the_list() {
        let dir = tempfile::tempdir().unwrap();
        let alone = dir.path().join("elsewhere").join("solo");
        std::fs::create_dir_all(alone.join("config")).unwrap();
        std::fs::write(
            alone.join("config").join("profile.json"),
            "{\"name\":\"Solo\"}",
        )
        .unwrap();

        let paths = XeloxyPaths::new(&alone);
        let found = list(&paths);
        assert_eq!(found.len(), 1);
        assert_eq!(found[0].name, "Solo");
        assert!(found[0].active);
    }

    /// A name becomes a folder name a file system accepts.
    #[test]
    fn a_name_becomes_a_folder_name() {
        assert_eq!(folder_name("Work profile"), "work-profile");
        assert_eq!(folder_name("  "), "profile");
        assert_eq!(folder_name("Sajjad's laptop"), "sajjad-s-laptop");
    }

    /// The export holds the profile's data and leaves the rest out.
    #[test]
    fn the_export_holds_the_data_and_leaves_the_rest_out() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path().join("profile");
        std::fs::create_dir_all(root.join("config")).unwrap();
        std::fs::create_dir_all(root.join("memory").join("wiki")).unwrap();
        std::fs::create_dir_all(root.join("logs")).unwrap();
        std::fs::create_dir_all(root.join("backups")).unwrap();
        std::fs::create_dir_all(root.join("python")).unwrap();
        std::fs::create_dir_all(root.join("config").join("engine").join("cache")).unwrap();
        std::fs::create_dir_all(root.join("config").join("engine").join("home")).unwrap();
        std::fs::write(root.join("config").join("profile.json"), "{}").unwrap();
        std::fs::write(root.join("memory").join("wiki").join("note.md"), "# note").unwrap();
        std::fs::write(root.join("logs").join("xeloxy.log"), "noise").unwrap();
        std::fs::write(root.join("backups").join("old.zip"), "old").unwrap();
        std::fs::write(root.join("python").join("venv.txt"), "venv").unwrap();
        std::fs::write(
            root.join("config")
                .join("engine")
                .join("cache")
                .join("model.bin"),
            "big",
        )
        .unwrap();
        std::fs::write(
            root.join("config")
                .join("engine")
                .join("home")
                .join("copy.txt"),
            "copy",
        )
        .unwrap();

        let files = files_to_export(&root);
        let names: Vec<&str> = files.iter().map(|(name, _)| name.as_str()).collect();
        assert!(names.contains(&"config/profile.json"));
        assert!(names.contains(&"memory/wiki/note.md"));
        assert!(!names.iter().any(|name| name.starts_with("logs/")));
        assert!(!names.iter().any(|name| name.starts_with("backups/")));
        assert!(!names.iter().any(|name| name.starts_with("python/")));
        assert!(!names
            .iter()
            .any(|name| name.starts_with("config/engine/cache/")));
        assert!(!names
            .iter()
            .any(|name| name.starts_with("config/engine/home/")));
    }

    /// A removal is carried out at the next start.
    #[test]
    fn a_removal_is_carried_out_at_the_next_start() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path().join("profile");
        std::fs::create_dir_all(root.join("config")).unwrap();
        std::fs::write(root.join("config").join("profile.json"), "{}").unwrap();
        let paths = XeloxyPaths::new(&root);
        std::fs::write(
            delete_marker_path(&paths),
            root.to_string_lossy().as_bytes(),
        )
        .unwrap();

        assert!(apply_a_scheduled_delete(&paths));
        assert!(!root.exists(), "the profile was not removed");
        assert!(
            !delete_marker_path(&paths).is_file(),
            "the marker was taken away with the request"
        );
    }

    /// The marker sits beside the profile, not inside it.
    ///
    /// A marker inside the profile is taken away with the profile it asks
    /// to remove, and it travels with an export.
    #[test]
    fn the_marker_sits_beside_the_profile() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path().join("profile");
        std::fs::create_dir_all(root.join("config")).unwrap();

        let paths = XeloxyPaths::new(&root);
        let marker = delete_marker_path(&paths);
        assert_eq!(marker.parent(), Some(dir.path()));
        assert!(!marker.starts_with(&root));
    }

    /// A marker that names another profile removes nothing.
    ///
    /// The marker is a request about one profile. If it names another one,
    /// the profile that is open is not the one that was asked for.
    #[test]
    fn a_marker_that_names_another_profile_removes_nothing() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path().join("profile");
        let other = dir.path().join("other");
        std::fs::create_dir_all(root.join("config")).unwrap();
        std::fs::create_dir_all(other.join("config")).unwrap();

        let paths = XeloxyPaths::new(&root);
        std::fs::write(
            delete_marker_path(&paths),
            other.to_string_lossy().as_bytes(),
        )
        .unwrap();

        assert!(!apply_a_scheduled_delete(&paths));
        assert!(root.exists(), "the profile was left alone");
        assert!(
            delete_marker_path(&paths).is_file(),
            "the marker was left for the person to look at"
        );
    }

    /// A profile with no removal asked for is left alone.
    #[test]
    fn a_profile_with_no_removal_is_left_alone() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path().join("profile");
        std::fs::create_dir_all(root.join("config")).unwrap();

        let paths = XeloxyPaths::new(&root);
        assert!(!apply_a_scheduled_delete(&paths));
        assert!(root.exists());
    }
}
