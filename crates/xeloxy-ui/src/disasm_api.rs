//! The local, read-only PE disassembler API.
//!
//! A request names a bound workspace and a file inside it. The workspace
//! guard resolves the file, `FileService` reads its exact bytes under the
//! read-only permission set, and the disassembler parses those bytes without
//! executing or changing anything.

use std::path::Path;

use axum::extract::State;
use axum::http::StatusCode;
use axum::response::{IntoResponse, Response};
use axum::Json;
use serde::Deserialize;
use serde_json::json;
use xeloxy_disasm::{disassemble, DisasmError, MAX_FILE_BYTES, MAX_INSTRUCTIONS};
use xeloxy_security::permissions::PermissionSet;
use xeloxy_security::AuditKind;
use xeloxy_workspace::files::{FileDenied, FileService};

use crate::state::SharedState;

/// The workspace and relative file to inspect.
#[derive(Debug, Deserialize)]
pub struct DisassembleRequest {
    /// The bound workspace folder.
    pub folder: String,
    /// The file relative to that folder.
    pub path: String,
}

/// Inspect one PE/COFF file in a bound workspace.
pub async fn disassemble_file(
    State(state): State<SharedState>,
    Json(request): Json<DisassembleRequest>,
) -> Response {
    let folder_label = path_label(&request.folder);
    let file_label = path_label(&request.path);
    let Some(root) = crate::workspace_api::authorised_folder(&state, &request.folder) else {
        audit(
            &state,
            &folder_label,
            &file_label,
            "deny",
            json!({ "reason": "workspace_not_bound" }),
        );
        return error(
            StatusCode::FORBIDDEN,
            "That file is outside your workspace or cannot be read.",
        );
    };

    let service = FileService::new(&root, PermissionSet::read_only());
    let resolved = match service.resolve(&request.path) {
        Ok(path) => path,
        Err(err) => {
            audit(
                &state,
                &folder_label,
                &file_label,
                "deny",
                json!({ "reason": "outside_workspace" }),
            );
            return file_error(&err);
        }
    };
    let metadata = match std::fs::metadata(&resolved) {
        Ok(metadata) => metadata,
        Err(_) => {
            audit(
                &state,
                &folder_label,
                &file_label,
                "deny",
                json!({ "reason": "not_found" }),
            );
            return error(
                StatusCode::BAD_REQUEST,
                "That file could not be found in the workspace.",
            );
        }
    };
    if metadata.len() > MAX_FILE_BYTES {
        audit(
            &state,
            &folder_label,
            &file_label,
            "deny",
            json!({
                "reason": "too_large",
                "file_size": metadata.len(),
                "max_bytes": MAX_FILE_BYTES,
            }),
        );
        return error(
            StatusCode::PAYLOAD_TOO_LARGE,
            "That file is too large to disassemble.",
        );
    }

    let content = match service.read_bytes(&request.path) {
        Ok(content) => content,
        Err(err) => {
            audit(
                &state,
                &folder_label,
                &file_label,
                "deny",
                json!({ "reason": "read_denied" }),
            );
            return file_error(&err);
        }
    };

    match disassemble(&content.bytes) {
        Ok(result) => {
            audit(
                &state,
                &folder_label,
                &file_label,
                "allow",
                json!({
                    "file_size": result.file_size,
                    "sha256": result.sha256,
                    "format": result.format,
                    "architecture": result.architecture,
                    "returned_instructions": result.returned_instructions,
                    "truncated": result.truncated,
                }),
            );
            (
                StatusCode::OK,
                Json(json!({ "ok": true, "result": result })),
            )
                .into_response()
        }
        Err(err) => {
            let (status, message) = disasm_error(&err);
            audit(
                &state,
                &folder_label,
                &file_label,
                "allow",
                json!({ "reason": "not_disassemblable" }),
            );
            error(status, message)
        }
    }
}

/// Report the formats and limits this build supports.
pub async fn capabilities() -> Json<serde_json::Value> {
    Json(json!({
        "ok": true,
        "formats": ["pe"],
        "architectures": ["x86", "x64"],
        "max_bytes": MAX_FILE_BYTES,
        "max_instructions": MAX_INSTRUCTIONS,
    }))
}

/// Record one redacted disassembly attempt.
fn audit(
    state: &SharedState,
    folder: &str,
    file_name: &str,
    outcome: &str,
    mut detail: serde_json::Value,
) {
    if let Some(detail) = detail.as_object_mut() {
        detail.insert("folder".to_string(), json!(folder));
        detail.insert("file_name".to_string(), json!(file_name));
    }
    state.audit.record(
        AuditKind::ToolCall,
        "disassemble",
        None,
        Some("fs_read"),
        Some(outcome),
        detail,
    );
}

/// The last component of a path, without the directory that led to it.
fn path_label(path: &str) -> String {
    Path::new(path)
        .file_name()
        .map(|name| name.to_string_lossy().to_string())
        .unwrap_or_else(|| "workspace".to_string())
}

/// Turn a workspace read failure into a safe HTTP answer.
fn file_error(failure: &FileDenied) -> Response {
    match failure {
        FileDenied::Denied(_) | FileDenied::NeedsApproval(_) | FileDenied::OutsideRoot => error(
            StatusCode::FORBIDDEN,
            "That file is outside your workspace or cannot be read.",
        ),
        FileDenied::NotFound(_) => error(
            StatusCode::BAD_REQUEST,
            "That file could not be found in the workspace.",
        ),
        FileDenied::Io(_) => error(
            StatusCode::INTERNAL_SERVER_ERROR,
            "The local disassembler could not read that file.",
        ),
        _ => error(
            StatusCode::BAD_REQUEST,
            "That file could not be disassembled.",
        ),
    }
}

/// Turn a disassembly failure into a safe HTTP answer.
fn disasm_error(error: &DisasmError) -> (StatusCode, &'static str) {
    match error {
        DisasmError::TooLarge { .. } => (
            StatusCode::PAYLOAD_TOO_LARGE,
            "That file is too large to disassemble.",
        ),
        DisasmError::UnsupportedFormat => (
            StatusCode::BAD_REQUEST,
            "Only PE/COFF files can be disassembled.",
        ),
        DisasmError::UnsupportedArchitecture => (
            StatusCode::BAD_REQUEST,
            "That PE architecture is not supported.",
        ),
        DisasmError::Empty | DisasmError::Malformed(_) => (
            StatusCode::BAD_REQUEST,
            "That file could not be disassembled because it is malformed.",
        ),
    }
}

/// One JSON error with the requested HTTP status.
fn error(status: StatusCode, message: &str) -> Response {
    (status, Json(json!({ "ok": false, "error": message }))).into_response()
}
