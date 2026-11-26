//! Local disassembler route, authorization, and audit regressions.

mod common;

use std::sync::atomic::Ordering;

use axum::http::StatusCode;
use xeloxy_ui::settings_api::{self, WorkspaceEntry};

use common::{get_json, post_json, test_state};

const X86: &[u8] = include_bytes!("../../xeloxy-disasm/fixtures/minimal-x86.exe");

async fn bind_workspace(
    state: &std::sync::Arc<xeloxy_ui::state::AppState>,
    folder: &std::path::Path,
) {
    let mut settings = settings_api::load_from(&state.paths);
    settings.workspaces.push(WorkspaceEntry {
        id: "disasm-workspace".to_string(),
        name: "Disassembler workspace".to_string(),
        folder: folder.to_string_lossy().to_string(),
    });
    settings.workspaces_migrated = true;
    settings_api::save_to(&state.paths, &settings).expect("the workspace is saved");
}

#[tokio::test]
async fn the_capabilities_route_describes_the_bounded_pe_support() {
    let _vault_guard = xeloxy_security::test_support::vault_guard();
    let dir = tempfile::tempdir().expect("a temporary directory");
    let state = test_state(dir.path()).await;

    let body = get_json(&state, "/api/disassemble/capabilities").await;
    assert_eq!(body["ok"], true);
    assert_eq!(body["formats"], serde_json::json!(["pe"]));
    assert_eq!(body["architectures"], serde_json::json!(["x86", "x64"]));
    assert_eq!(body["max_bytes"], 32 * 1024 * 1024);
    assert_eq!(body["max_instructions"], 50_000);
}

#[tokio::test]
async fn a_bound_pe_file_is_read_and_disassembled_without_being_executed() {
    let _vault_guard = xeloxy_security::test_support::vault_guard();
    let dir = tempfile::tempdir().expect("a temporary directory");
    let workspace = dir.path().join("workspace");
    std::fs::create_dir_all(&workspace).expect("the workspace exists");
    std::fs::write(workspace.join("sample.exe"), X86).expect("the fixture is written");
    let state = test_state(dir.path()).await;
    bind_workspace(&state, &workspace).await;

    let (status, body) = post_json(
        &state,
        "/api/disassemble",
        serde_json::json!({
            "folder": workspace.to_string_lossy(),
            "path": "sample.exe",
        }),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{body}");
    assert_eq!(body["ok"], true);
    assert_eq!(body["result"]["format"], "pe");
    assert_eq!(body["result"]["architecture"], "x86");
    assert_eq!(body["result"]["header"]["entry_point_rva"], 0x1000);
    assert_eq!(body["result"]["instructions"][0]["mnemonic"], "mov");

    let entries = state.audit.read_all();
    let entry = entries
        .iter()
        .rev()
        .find(|entry| entry.action == "disassemble")
        .expect("the call is audited");
    assert_eq!(entry.capability.as_deref(), Some("fs_read"));
    assert_eq!(entry.outcome.as_deref(), Some("allow"));
    assert_eq!(entry.detail["folder"], "workspace");
    assert_eq!(entry.detail["file_name"], "sample.exe");
    let raw = std::fs::read_to_string(state.audit.path()).expect("the audit log is readable");
    assert!(!raw.contains(&workspace.to_string_lossy().to_string()));
}

#[tokio::test]
async fn a_file_outside_the_bound_workspace_is_refused() {
    let _vault_guard = xeloxy_security::test_support::vault_guard();
    let dir = tempfile::tempdir().expect("a temporary directory");
    let workspace = dir.path().join("workspace");
    std::fs::create_dir_all(&workspace).expect("the workspace exists");
    std::fs::write(dir.path().join("outside.exe"), X86).expect("the outside file is written");
    let state = test_state(dir.path()).await;
    bind_workspace(&state, &workspace).await;

    let (status, body) = post_json(
        &state,
        "/api/disassemble",
        serde_json::json!({
            "folder": workspace.to_string_lossy(),
            "path": "../outside.exe",
        }),
    )
    .await;
    assert_eq!(status, StatusCode::FORBIDDEN, "{body}");
    assert_eq!(body["ok"], false);
}

#[tokio::test]
async fn a_missing_or_non_pe_file_is_a_bad_request() {
    let _vault_guard = xeloxy_security::test_support::vault_guard();
    let dir = tempfile::tempdir().expect("a temporary directory");
    let workspace = dir.path().join("workspace");
    std::fs::create_dir_all(&workspace).expect("the workspace exists");
    std::fs::write(workspace.join("notes.txt"), b"not a PE file")
        .expect("the text file is written");
    let state = test_state(dir.path()).await;
    bind_workspace(&state, &workspace).await;

    let (missing_status, _) = post_json(
        &state,
        "/api/disassemble",
        serde_json::json!({
            "folder": workspace.to_string_lossy(),
            "path": "missing.exe",
        }),
    )
    .await;
    assert_eq!(missing_status, StatusCode::BAD_REQUEST);

    let (text_status, body) = post_json(
        &state,
        "/api/disassemble",
        serde_json::json!({
            "folder": workspace.to_string_lossy(),
            "path": "notes.txt",
        }),
    )
    .await;
    assert_eq!(text_status, StatusCode::BAD_REQUEST, "{body}");
    assert_eq!(body["ok"], false);
}

#[tokio::test]
async fn a_locked_profile_refuses_the_disassembler_route() {
    let _vault_guard = xeloxy_security::test_support::vault_guard();
    let dir = tempfile::tempdir().expect("a temporary directory");
    let state = test_state(dir.path()).await;
    state.locked.store(true, Ordering::SeqCst);

    let (status, body) = post_json(
        &state,
        "/api/disassemble",
        serde_json::json!({
            "folder": dir.path().to_string_lossy(),
            "path": "sample.exe",
        }),
    )
    .await;
    assert_eq!(status, StatusCode::LOCKED, "{body}");
    assert_eq!(body["ok"], false);
}
