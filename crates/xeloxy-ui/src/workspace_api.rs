//! The file explorer and the file viewer.
//!
//! A workspace is a folder the person has bound to XELOXY. The explorer
//! walks one of those folders and the viewer opens a file inside it.
//!
//! Two rules hold everywhere in this module. The folder has to be one the
//! person bound, because a path that was never bound is not a workspace.
//! And the file has to be inside that folder: the file service resolves
//! the path against the root and refuses anything that climbs out of it,
//! so a request for `..\..\Windows\System32` never reaches a file.

use std::path::PathBuf;

use axum::extract::{Query, State};
use axum::Json;
use serde::Deserialize;
use serde_json::json;

use xeloxy_security::permissions::PermissionSet;
use xeloxy_workspace::files::FileService;
use xeloxy_workspace::tree::{build_tree, TreeOptions};

use crate::state::SharedState;

/// How deep the explorer walks and how much it shows.
const MAX_DEPTH: usize = 4;
const MAX_ENTRIES: usize = 500;

/// The largest file the viewer opens in full.
const MAX_VIEW_BYTES: u64 = 512 * 1024;

/// The query for the tree.
#[derive(Debug, Deserialize)]
pub struct TreeQuery {
    /// The folder to walk.
    pub folder: String,
}

/// The query for one file.
#[derive(Debug, Deserialize)]
pub struct FileQuery {
    /// The folder the file is in.
    pub folder: String,
    /// The file, relative to that folder.
    pub path: String,
}

/// The folder the person bound, if it is one of them.
///
/// A folder that was never bound is not a workspace, and the explorer does
/// not walk it. The comparison is on the canonical path, so a folder named
/// with a different spelling of the same place is still the same folder.
pub(crate) fn authorised_folder(state: &SharedState, folder: &str) -> Option<PathBuf> {
    let wanted = std::fs::canonicalize(folder).ok()?;
    let settings = crate::settings_api::load(state);
    settings.workspaces.iter().find_map(|entry| {
        let bound = std::fs::canonicalize(&entry.folder).ok()?;
        (bound == wanted).then(|| wanted.clone())
    })
}

/// The file tree of a workspace.
pub async fn tree(
    State(state): State<SharedState>,
    Query(query): Query<TreeQuery>,
) -> Json<serde_json::Value> {
    let Some(root) = authorised_folder(&state, &query.folder) else {
        return Json(json!({
            "error": "That folder is not a workspace on this machine.",
        }));
    };
    let options = TreeOptions {
        max_depth: MAX_DEPTH,
        max_entries: MAX_ENTRIES,
        include_hidden: false,
        ..TreeOptions::default()
    };
    match build_tree(&root, &options) {
        Ok(tree) => Json(json!({ "ok": true, "tree": tree })),
        Err(err) => Json(json!({ "error": format!("The folder could not be read: {err}") })),
    }
}

/// One file from a workspace.
pub async fn file(
    State(state): State<SharedState>,
    Query(query): Query<FileQuery>,
) -> Json<serde_json::Value> {
    let Some(root) = authorised_folder(&state, &query.folder) else {
        return Json(json!({
            "error": "That folder is not a workspace on this machine.",
        }));
    };
    let service = FileService::new(&root, PermissionSet::read_only());
    match service.read(&query.path) {
        Ok(content) => {
            let truncated = content.size > MAX_VIEW_BYTES;
            let shown = if truncated {
                content
                    .content
                    .chars()
                    .take(MAX_VIEW_BYTES as usize)
                    .collect()
            } else {
                content.content.clone()
            };
            Json(json!({
                "ok": true,
                "path": content.path,
                "content": shown,
                "is_binary": content.is_binary,
                "size": content.size,
                "modified_ms": content.modified_ms,
                "truncated": truncated,
            }))
        }
        Err(err) => Json(json!({ "error": format!("The file could not be read: {err}") })),
    }
}

/// The folder to open in the file manager.
#[derive(Debug, Deserialize)]
pub struct RevealRequest {
    /// The workspace folder.
    pub folder: String,
}

/// Open a workspace folder in the file manager.
///
/// Only a folder the person bound can be opened, so this cannot be used to
/// point the file manager at an arbitrary place on the machine.
pub async fn reveal(
    State(state): State<SharedState>,
    Json(request): Json<RevealRequest>,
) -> Json<serde_json::Value> {
    let Some(root) = authorised_folder(&state, &request.folder) else {
        return Json(json!({
            "error": "That folder is not a workspace on this machine.",
        }));
    };
    #[cfg(target_os = "windows")]
    {
        match std::process::Command::new("explorer.exe")
            .arg(&root)
            .spawn()
        {
            Ok(_) => Json(json!({ "ok": true, "folder": root.to_string_lossy() })),
            Err(err) => Json(json!({
                "error": format!("The folder could not be opened: {err}"),
            })),
        }
    }
    #[cfg(not(target_os = "windows"))]
    {
        let _ = root;
        Json(json!({
            "error": "Opening a folder in the file manager is only done on Windows.",
        }))
    }
}

/// Open the folder browser and return the folder the person chose.
///
/// The person closes the dialog without choosing anything, the answer is
/// `cancelled` and not an error: saying no is an ordinary answer.
pub async fn pick_folder(State(state): State<SharedState>) -> Json<serde_json::Value> {
    let chosen = state.picker.read().await.clone();
    let folder = match chosen {
        Some(picker) => picker(),
        None => {
            let parent = *state.window.read().await;
            crate::picker::pick_folder(parent.as_ref()).await
        }
    };
    match folder {
        Some(folder) => Json(json!({
            "ok": true,
            "cancelled": false,
            "folder": folder.to_string_lossy(),
        })),
        None => Json(json!({ "ok": true, "cancelled": true })),
    }
}
