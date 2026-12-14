//! Tests for the UI server's wiring.
//!
//! These tests cover the parts of the server that decide what the user sees:
//! which providers are connected, what the readiness ladder reports, and
//! where a conversation is stored.

use std::sync::Arc;

use tower::ServiceExt;

use xeloxy_core::XeloxyPaths;
use xeloxy_security::{CredentialKind, CredentialVault};

use crate::state::AppState;

/// A vault that writes to the real Windows credential manager under a name
/// only this test uses, so the user's own entries are never touched.
///
/// The vault removes every credential it created when the last copy of it
/// is dropped, so the test suite leaves nothing behind in the machine-wide
/// credential store.
fn test_vault(dir: &std::path::Path) -> CredentialVault {
    xeloxy_security::test_support::test_vault("ui", dir.join("vault-index"))
}

/// The paths of a throwaway profile.
fn test_paths(dir: &std::path::Path) -> XeloxyPaths {
    XeloxyPaths::new(dir.join("profile"))
}

#[tokio::test]
async fn a_stored_credential_connects_the_provider_at_startup() {
    let _guard = xeloxy_security::test_support::vault_guard();
    let dir = tempfile::tempdir().expect("a temporary directory");
    let vault = test_vault(dir.path());

    // The user connected the provider in an earlier session.
    let entry = "provider/NVIDIA_API_KEY";
    vault
        .store(
            entry,
            "test-key-not-a-real-secret",
            CredentialKind::ProviderApiKey,
        )
        .expect("the credential is stored");

    let state = AppState::bootstrap_with_vault(test_paths(dir.path()), vault.clone())
        .await
        .expect("the state starts");

    let router = state.router.read().await;
    assert!(
        router.registry().is_connected("nvidia-nim"),
        "the provider with a stored credential is connected at startup"
    );

    // The key is never handed out in the clear.
    let connected = router
        .registry()
        .connected()
        .into_iter()
        .find(|provider| provider.definition.id == "nvidia-nim")
        .expect("the provider is listed");
    assert!(
        !connected
            .masked_key
            .unwrap_or_default()
            .contains("test-key-not-a-real-secret"),
        "the connected view does not carry the raw key"
    );

    vault.delete(entry).expect("the credential is removed");
}

#[tokio::test]
async fn a_provider_without_a_stored_credential_stays_disconnected_at_startup() {
    let _guard = xeloxy_security::test_support::vault_guard();
    let dir = tempfile::tempdir().expect("a temporary directory");
    let vault = test_vault(dir.path());

    let state = AppState::bootstrap_with_vault(test_paths(dir.path()), vault)
        .await
        .expect("the state starts");

    let router = state.router.read().await;
    assert!(
        !router.registry().is_connected("nvidia-nim"),
        "a provider with no stored credential is not connected"
    );
}

#[tokio::test]
async fn the_state_owns_one_approval_hub_that_both_engines_can_use() {
    let dir = tempfile::tempdir().expect("a temporary directory");
    let vault = test_vault(dir.path());
    let state = AppState::bootstrap_with_vault(test_paths(dir.path()), vault)
        .await
        .expect("the state starts");

    // The hub is handed to the engines as a trait object, so the same gate
    // serves OpenCode and Rig.
    let gate: Arc<dyn xeloxy_security::ApprovalGate> = state.approvals.clone();
    assert_eq!(state.approvals.pending_count(), 0);
    drop(gate);
}

#[tokio::test]
async fn a_conversation_survives_a_restart_in_the_canonical_store() {
    let dir = tempfile::tempdir().expect("a temporary directory");
    let vault = test_vault(dir.path());
    let paths = test_paths(dir.path());

    let conversation_id = {
        let state = AppState::bootstrap_with_vault(paths.clone(), vault.clone())
            .await
            .expect("the state starts");
        let conversation = xeloxy_tasks::Conversation::new(
            "hello",
            "E:\\work",
            Some("nvidia/nim/chat".to_string()),
            None,
            xeloxy_core::EngineChoice::Auto,
        );
        state
            .store
            .put_conversation(&conversation)
            .expect("the conversation is stored");
        state
            .store
            .append_message(&conversation.id, "user", "hello")
            .expect("the message is stored");
        conversation.id
    };

    // A second start reads the same store.
    let state = AppState::bootstrap_with_vault(paths, vault)
        .await
        .expect("the state starts");
    let conversation = state
        .store
        .get_conversation(&conversation_id)
        .expect("the store is readable")
        .expect("the conversation is there");
    assert_eq!(conversation.title, "hello");
    assert_eq!(state.store.message_count(&conversation_id).unwrap(), 1);
}

/// Windows refuses to copy a Redb file while the database is open.
///
/// The workspace migration must therefore make its recovery copy before it
/// opens the store. This test keeps the real profile shape and proves that
/// the copy is a readable Redb database with the pre-migration record.
#[cfg(windows)]
#[tokio::test]
async fn the_workspace_migration_backup_is_made_before_the_store_is_opened() {
    let dir = tempfile::tempdir().expect("a temporary directory");
    let vault = test_vault(dir.path());
    let paths = test_paths(dir.path());
    let store_path = paths.config_dir().join("tasks.redb");
    let conversation = xeloxy_tasks::Conversation::new(
        "before migration",
        "",
        None,
        None,
        xeloxy_core::EngineChoice::Auto,
    );

    {
        let store = xeloxy_tasks::store::TaskStore::open(&store_path)
            .expect("the old conversation store opens");
        store
            .put_conversation(&conversation)
            .expect("the old conversation is stored");
    }

    let state = AppState::bootstrap_with_vault(paths.clone(), vault)
        .await
        .expect("the state starts");
    let migrated = state
        .store
        .get_conversation(&conversation.id)
        .expect("the migrated store is readable")
        .expect("the conversation is still there");
    assert!(
        !migrated.workspace.trim().is_empty(),
        "the live store was migrated into General"
    );
    drop(state);

    let backups = paths.config_dir().join("backups");
    let backup = std::fs::read_dir(backups)
        .expect("the backup folder is readable")
        .filter_map(|entry| entry.ok())
        .map(|entry| entry.path())
        .find(|path| {
            path.file_name()
                .and_then(|name| name.to_str())
                .map(|name| name.starts_with("tasks-") && name.ends_with(".redb"))
                .unwrap_or(false)
        })
        .expect("the closed store was copied before it was opened");
    assert!(backup.is_file(), "the migration backup is a file");

    let backup_store = xeloxy_tasks::store::TaskStore::open(&backup)
        .expect("the migration backup is a readable Redb database");
    let backed_up = backup_store
        .get_conversation(&conversation.id)
        .expect("the backup is readable")
        .expect("the old conversation is in the backup");
    assert_eq!(backed_up.title, "before migration");
    assert!(
        backed_up.workspace.trim().is_empty(),
        "the backup holds the pre-migration record"
    );
}

#[tokio::test]
async fn an_empty_synthetic_general_workspace_is_removed_at_startup() {
    let dir = tempfile::tempdir().expect("a temporary directory");
    let vault = test_vault(dir.path());
    let paths = test_paths(dir.path());
    paths.ensure().expect("the profile paths are ready");
    let general = paths.root().join("workspaces").join("general");
    std::fs::create_dir_all(&general).expect("the old General folder is made");

    {
        let store = xeloxy_tasks::store::TaskStore::open(paths.config_dir().join("tasks.redb"))
            .expect("the old conversation store opens");
        store
            .add_workspace(&general.to_string_lossy())
            .expect("the old General workspace is registered");
    }

    let state = AppState::bootstrap_with_vault(paths.clone(), vault)
        .await
        .expect("the state starts");
    assert!(
        !general.exists(),
        "the empty synthetic General folder was removed"
    );
    assert!(
        !state
            .store
            .workspaces()
            .expect("the workspaces are readable")
            .iter()
            .any(|workspace| workspace.to_lowercase().contains("general")),
        "the empty synthetic General registry entry was removed"
    );
}

#[tokio::test]
async fn a_general_workspace_with_a_file_is_kept_at_startup() {
    let dir = tempfile::tempdir().expect("a temporary directory");
    let vault = test_vault(dir.path());
    let paths = test_paths(dir.path());
    paths.ensure().expect("the profile paths are ready");
    let general = paths.root().join("workspaces").join("general");
    std::fs::create_dir_all(&general).expect("the General folder is made");
    std::fs::write(general.join("keep.txt"), "mine").expect("the file is written");
    {
        let store = xeloxy_tasks::store::TaskStore::open(paths.config_dir().join("tasks.redb"))
            .expect("the old conversation store opens");
        store
            .add_workspace(&general.to_string_lossy())
            .expect("the General workspace is registered");
    }

    let state = AppState::bootstrap_with_vault(paths.clone(), vault)
        .await
        .expect("the state starts");
    assert!(general.join("keep.txt").is_file());
    assert!(
        state
            .store
            .workspaces()
            .expect("the workspaces are readable")
            .iter()
            .any(|workspace| workspace.to_lowercase().contains("general")),
        "a General folder with content stays registered"
    );
}

#[test]
fn a_new_remote_server_gets_the_safe_defaults() {
    use xeloxy_mcp::permissions::NetworkPolicy;
    use xeloxy_mcp::transport::TransportKind;

    let remote = TransportKind::Http {
        url: "https://mcp.example.com/v1".to_string(),
    };
    let policy = crate::mcp_api::safe_policy(&remote);
    match &policy {
        NetworkPolicy::AllowList { origins } => {
            assert_eq!(origins, &["mcp.example.com".to_string()]);
        }
        other => panic!("a remote server may reach its own host only, got {other:?}"),
    }
    /* The private address rule is on by default. */
    assert!(!policy.allows_private());
    assert!(!policy.allows_network() || policy.origins().len() == 1);
}

#[test]
fn a_new_local_server_may_not_reach_the_network() {
    use xeloxy_mcp::permissions::NetworkPolicy;
    use xeloxy_mcp::transport::TransportKind;

    let local = TransportKind::Stdio {
        command: "npx".to_string(),
        args: Vec::new(),
        env: Vec::new(),
    };
    let policy = crate::mcp_api::safe_policy(&local);
    assert_eq!(policy, NetworkPolicy::Disabled);
    assert!(!policy.allows_network());
}

#[test]
fn the_default_policy_still_refuses_a_private_address() {
    use xeloxy_mcp::permissions::{validate_origin, NetworkPolicy};

    /* The rule the fixtures depend on: a private address is refused until
    the person allows it. */
    let policy = NetworkPolicy::AllowList {
        origins: vec!["127.0.0.1".to_string()],
    };
    let error = validate_origin("http://127.0.0.1:8791/mcp", &policy)
        .expect_err("a private address is refused by default");
    assert!(
        error.to_string().contains("private address"),
        "the reason must name the private address: {error}"
    );

    /* And the explicit opt-in lets it through. */
    let allowed = NetworkPolicy::AllowPrivate {
        origins: vec!["127.0.0.1".to_string()],
    };
    assert!(validate_origin("http://127.0.0.1:8791/mcp", &allowed).is_ok());
}

#[test]
fn an_access_token_never_reaches_the_registry_file() {
    use xeloxy_mcp::permissions::NetworkPolicy;
    use xeloxy_mcp::registry::{McpOrigin, McpRegistry, McpServerConfig};
    use xeloxy_mcp::transport::TransportKind;

    let dir = tempfile::tempdir().expect("a temporary directory");
    let path = dir.path().join("mcp-servers.json");

    let mut registry = McpRegistry::new();
    registry.add(McpServerConfig {
        id: "vault-server".to_string(),
        name: "Vault server".to_string(),
        transport: TransportKind::Http {
            url: "https://mcp.example.com/v1".to_string(),
        },
        enabled: true,
        permissions: Vec::new(),
        network: NetworkPolicy::AllowList {
            origins: vec!["mcp.example.com".to_string()],
        },
        origin: McpOrigin::UserConfigured,
        reviewed: true,
        read_only_tools: Vec::new(),
    });
    registry.save(&path).expect("the registry is saved");

    let raw = std::fs::read_to_string(&path).expect("the file is there");
    assert!(
        !raw.to_lowercase().contains("token"),
        "the registry file must not hold a token: {raw}"
    );
    assert!(
        !raw.to_lowercase().contains("secret"),
        "the registry file must not hold a secret: {raw}"
    );

    /* The vault entry is named after the server, so one server's token is
    never confused with another's. */
    assert_eq!(
        crate::mcp_api::token_name("vault-server"),
        "mcp/vault-server/access_token"
    );
}

#[test]
fn a_secret_is_only_ever_shown_masked() {
    let hint = crate::mcp_api::masked_hint("super-secret-token-value");
    assert!(!hint.contains("secret"), "the secret must not show: {hint}");
    assert!(
        hint.ends_with("alue"),
        "the hint keeps the last characters: {hint}"
    );
    assert_eq!(crate::mcp_api::masked_hint(""), "set");
}

#[tokio::test]
async fn the_local_profile_is_stored_and_read_back() {
    let _guard = xeloxy_security::test_support::vault_guard();
    let dir = tempfile::tempdir().expect("a temporary directory");
    let vault = test_vault(dir.path());
    let paths = test_paths(dir.path());
    let state = AppState::bootstrap_with_vault(paths.clone(), vault.clone())
        .await
        .expect("the state starts");

    let settings = crate::settings_api::load(&state);
    assert!(
        settings.workspaces.is_empty(),
        "a fresh profile has no workspaces"
    );

    let profile = crate::profile_api::load(&state);
    assert!(profile.name.is_empty(), "a fresh profile has no name");

    let file = paths.config_dir().join("profile.json");
    assert!(
        !file.exists(),
        "nothing is written before the profile is set up"
    );

    /* The password goes to the vault, and the name to the file. */
    vault
        .store(
            "profile/local-password",
            "a-local-password",
            CredentialKind::Generic,
        )
        .expect("the password is stored");
    std::fs::write(
        &file,
        serde_json::to_string_pretty(&crate::profile_api::LocalProfile {
            name: "Sajjad".to_string(),
            created_at: Some("1".to_string()),
        })
        .expect("the profile is written"),
    )
    .expect("the profile file is written");

    let profile = crate::profile_api::load(&state);
    assert_eq!(profile.name, "Sajjad");

    /* The password is never in the profile file. */
    let raw = std::fs::read_to_string(&file).expect("the file is there");
    assert!(
        !raw.contains("a-local-password"),
        "the password must never be in the profile file: {raw}"
    );

    /* The credential this test created is removed again, so the store does
    not collect entries from every run. */
    let _ = vault.delete("profile/local-password");
}

#[tokio::test]
async fn the_settings_round_trip_through_the_profile_directory() {
    let dir = tempfile::tempdir().expect("a temporary directory");
    let vault = test_vault(dir.path());
    let paths = test_paths(dir.path());
    let state = AppState::bootstrap_with_vault(paths.clone(), vault.clone())
        .await
        .expect("the state starts");

    let mut settings = crate::settings_api::load(&state);
    settings.theme = "light".to_string();
    settings.speak_replies = true;
    settings
        .workspaces
        .push(crate::settings_api::WorkspaceEntry {
            id: "ws-1".to_string(),
            name: "XELOXY app".to_string(),
            folder: "E:\\work\\xeloxy".to_string(),
        });
    crate::settings_api::save(&state, &settings).expect("the settings are saved");

    let read = crate::settings_api::load(&state);
    assert_eq!(read.theme, "light");
    assert!(read.speak_replies);
    assert_eq!(read.workspaces.len(), 1);
    assert_eq!(read.workspaces[0].name, "XELOXY app");
}

#[tokio::test]
async fn the_update_mode_is_stored_and_off_means_no_request() {
    let dir = tempfile::tempdir().expect("a temporary directory");
    let vault = test_vault(dir.path());
    let paths = test_paths(dir.path());
    let state = AppState::bootstrap_with_vault(paths.clone(), vault.clone())
        .await
        .expect("the state starts");

    /* The default is off, and off means the app may not look for a version. */
    let mode = state.config.read().await.engine_update_mode;
    assert_eq!(mode, xeloxy_core::EngineUpdateMode::Off);
    assert!(!mode.may_check(), "Off must not allow a request");

    {
        let mut config = state.config.write().await;
        config.engine_update_mode = xeloxy_core::EngineUpdateMode::InstallWhenIdle;
        config.save(&paths).expect("the config is saved");
    }
    let mode = state.config.read().await.engine_update_mode;
    assert!(mode.may_check(), "Install when idle may look for a version");

    /* An unknown mode is refused rather than guessed. */
    assert!(xeloxy_core::EngineUpdateMode::parse("sometimes").is_none());
    assert_eq!(
        xeloxy_core::EngineUpdateMode::parse("notify"),
        Some(xeloxy_core::EngineUpdateMode::Notify)
    );
}

/// A model for the effort tests: one that takes "high" and one that does
/// not.
fn effort_model(id: &str, provider: &str, levels: &[&str]) -> xeloxy_core::ModelDefinition {
    xeloxy_core::ModelDefinition {
        id: id.to_string(),
        provider_id: provider.to_string(),
        model: id.to_string(),
        display_name: id.to_string(),
        context_window: 32_000,
        cost_tier: xeloxy_core::CostTier::Medium,
        ttft_ms: 400,
        capabilities: vec![xeloxy_core::TaskClass::DeepCoding],
        effort_levels: levels.iter().map(|level| level.to_string()).collect(),
        voice_capable: false,
        tts_capable: false,
        stt_capable: false,
        local: false,
    }
}

/// A provider for the effort tests.
fn effort_provider(id: &str) -> xeloxy_core::ProviderDefinition {
    xeloxy_core::ProviderDefinition {
        id: id.to_string(),
        name: id.to_string(),
        kind: xeloxy_core::ProviderKind::Cloud,
        base_url: "http://127.0.0.1:9/v1".to_string(),
        env_key: None,
        api_style: xeloxy_core::ApiStyle::OpenAiCompatible,
        docs_url: None,
        priority: 99,
        tags: Vec::new(),
        supports_vision: false,
        supports_tools: false,
        supports_streaming: false,
        local: false,
        voice_capable: false,
    }
}

/// Changing the model re-checks the effort, and says so when it resets it.
#[tokio::test]
async fn changing_the_model_resets_an_effort_the_new_model_does_not_take() {
    let dir = tempfile::tempdir().expect("a temporary directory");
    let vault = test_vault(dir.path());
    let paths = test_paths(dir.path());
    let state = Arc::new(
        AppState::bootstrap_with_vault(paths.clone(), vault.clone())
            .await
            .expect("the state starts"),
    );

    {
        let mut router = state.router.write().await;
        let registry = router.registry_mut();
        registry.register_provider(effort_provider("effort-a"));
        registry.register_provider(effort_provider("effort-b"));
        registry.register_model(effort_model(
            "effort-a/with-high",
            "effort-a",
            &["low", "high"],
        ));
        registry.register_model(effort_model("effort-b/without-high", "effort-b", &["low"]));
        registry.set_connected("effort-a", true);
        registry.set_connected("effort-b", true);
    }

    /* The effort that is set now is "high". */
    {
        let mut config = state.config.write().await;
        config.preferred_model = Some("effort-a/with-high".to_string());
        config.preferred_effort = Some("high".to_string());
    }

    /* A model that takes "high" keeps it, and says nothing. */
    let kept = crate::select_model(
        axum::extract::State(Arc::clone(&state)),
        axum::Json(crate::ModelSelectRequest {
            model: Some("effort-a/with-high".to_string()),
            effort: None,
            keep_effort: true,
        }),
    )
    .await;
    let kept = axum::body::to_bytes(kept.into_body(), usize::MAX)
        .await
        .expect("the body is read");
    let kept: serde_json::Value = serde_json::from_slice(&kept).expect("the body is json");
    assert_eq!(kept["effort"], "high");
    assert!(
        kept["notice"].is_null(),
        "nothing changed, so nothing is said: {kept}"
    );

    /* A model that does not take "high" resets it to the model's default,
    and the answer says so. */
    let reset = crate::select_model(
        axum::extract::State(Arc::clone(&state)),
        axum::Json(crate::ModelSelectRequest {
            model: Some("effort-b/without-high".to_string()),
            effort: None,
            keep_effort: true,
        }),
    )
    .await;
    let reset = axum::body::to_bytes(reset.into_body(), usize::MAX)
        .await
        .expect("the body is read");
    let reset: serde_json::Value = serde_json::from_slice(&reset).expect("the body is json");
    assert!(
        reset["effort"].is_null(),
        "the effort is back to the model's default: {reset}"
    );
    let notice = reset["notice"].as_str().unwrap_or_default();
    assert!(
        notice.contains("does not accept the effort level `high`"),
        "the notice says what happened: {notice}"
    );
    assert_eq!(
        state.config.read().await.preferred_effort,
        None,
        "the reset is saved, not only reported"
    );
}

/// An effort level the model does not take is refused when it is asked for
/// by name, because that is the person's own choice and not a carry-over.
#[tokio::test]
async fn an_effort_level_the_model_does_not_take_is_refused() {
    let dir = tempfile::tempdir().expect("a temporary directory");
    let vault = test_vault(dir.path());
    let paths = test_paths(dir.path());
    let state = Arc::new(
        AppState::bootstrap_with_vault(paths.clone(), vault.clone())
            .await
            .expect("the state starts"),
    );

    {
        let mut router = state.router.write().await;
        let registry = router.registry_mut();
        registry.register_provider(effort_provider("effort-c"));
        registry.register_model(effort_model("effort-c/only-low", "effort-c", &["low"]));
        registry.set_connected("effort-c", true);
    }

    let refused = crate::select_model(
        axum::extract::State(Arc::clone(&state)),
        axum::Json(crate::ModelSelectRequest {
            model: Some("effort-c/only-low".to_string()),
            effort: Some("high".to_string()),
            keep_effort: false,
        }),
    )
    .await;
    assert_eq!(refused.status(), axum::http::StatusCode::BAD_REQUEST);
    let body = axum::body::to_bytes(refused.into_body(), usize::MAX)
        .await
        .expect("the body is read");
    let body: serde_json::Value = serde_json::from_slice(&body).expect("the body is json");
    assert!(
        body["error"]
            .as_str()
            .unwrap_or_default()
            .contains("does not accept the effort level `high`"),
        "the error says what is wrong: {body}"
    );
}

/// A grant can be withdrawn without naming the project.
///
/// The person did not have to name the project to give the grant, so
/// they do not have to name it to take it away.
#[tokio::test]
async fn a_grant_can_be_withdrawn_without_naming_the_project() {
    let dir = tempfile::tempdir().expect("a temporary directory");
    let vault = test_vault(dir.path());
    let paths = test_paths(dir.path());
    let state = Arc::new(
        AppState::bootstrap_with_vault(paths.clone(), vault.clone())
            .await
            .expect("the state starts"),
    );

    let response = crate::revoke_grant(
        axum::extract::State(Arc::clone(&state)),
        axum::Json(crate::RevokeRequest {
            project: None,
            capability: "shell".to_string(),
        }),
    )
    .await;
    assert_eq!(response.status(), axum::http::StatusCode::OK);
    let body = axum::body::to_bytes(response.into_body(), usize::MAX)
        .await
        .expect("the body is read");
    let body: serde_json::Value = serde_json::from_slice(&body).expect("the body is json");
    assert_eq!(body["ok"], false, "there was no grant to withdraw");
    assert!(
        body["sidecar"]["state"].is_string(),
        "the answer says what happened to the sidecar's own memory: {body}"
    );
}

/// A canned sidecar: it serves the permission routes a withdrawal uses,
/// and remembers which saved permissions were deleted.
async fn spawn_canned_sidecar(
    saved: Vec<serde_json::Value>,
) -> (u16, Arc<std::sync::Mutex<Vec<String>>>) {
    let listener = tokio::net::TcpListener::bind(("127.0.0.1", 0))
        .await
        .expect("bind the canned sidecar");
    let port = listener.local_addr().expect("addr").port();
    let deleted = Arc::new(std::sync::Mutex::new(Vec::new()));
    let deleted_for_task = Arc::clone(&deleted);

    tokio::spawn(async move {
        loop {
            let Ok((mut stream, _)) = listener.accept().await else {
                continue;
            };
            let mut buf = Vec::new();
            let mut chunk = [0u8; 4096];
            let head_end = loop {
                let n = tokio::io::AsyncReadExt::read(&mut stream, &mut chunk)
                    .await
                    .unwrap_or(0);
                if n == 0 {
                    break buf.len();
                }
                buf.extend_from_slice(&chunk[..n]);
                if let Some(pos) = buf.windows(4).position(|w| w == b"\r\n\r\n") {
                    break pos + 4;
                }
            };
            let head = String::from_utf8_lossy(&buf[..head_end]).to_string();
            let path = head
                .split_whitespace()
                .nth(1)
                .unwrap_or("/")
                .split('?')
                .next()
                .unwrap_or("/")
                .to_string();

            let (status, body) = if path == "/api/location" {
                (
                    200,
                    serde_json::json!({
                        "directory": "E:\\work",
                        "project": {
                            "id": "proj_1",
                            "directory": "E:\\work",
                            "canonical": "E:\\work",
                        },
                    })
                    .to_string(),
                )
            } else if path == "/api/permission/request" {
                (
                    200,
                    serde_json::json!({
                        "location": { "directory": "E:\\work" },
                        "data": [],
                    })
                    .to_string(),
                )
            } else if path == "/api/permission/saved" {
                (200, serde_json::json!({ "data": saved }).to_string())
            } else if let Some(id) = path.strip_prefix("/api/permission/saved/") {
                deleted_for_task
                    .lock()
                    .unwrap_or_else(|err| err.into_inner())
                    .push(id.to_string());
                (204, String::new())
            } else {
                (404, "{}".to_string())
            };

            let response = format!(
                "HTTP/1.1 {status} OK\r\nContent-Type: application/json\r\n\
                 Content-Length: {}\r\nConnection: close\r\n\r\n{body}",
                body.len()
            );
            use tokio::io::AsyncWriteExt;
            let _ = stream.write_all(response.as_bytes()).await;
            let _ = stream.shutdown().await;
        }
    });

    (port, deleted)
}

/// Withdrawing a grant clears the sidecar's own memory of it.
///
/// The sidecar remembers an "always" answer itself, so a grant that is
/// only withdrawn from XELOXY's gate would still be allowed by the
/// sidecar. The saved permission for that capability is deleted.
#[tokio::test]
async fn revoking_a_grant_clears_the_sidecars_own_memory_of_it() {
    let (port, deleted) = spawn_canned_sidecar(vec![
        serde_json::json!({
            "id": "per_saved_bash",
            "projectID": "proj_1",
            "action": "bash",
            "resource": "*",
        }),
        serde_json::json!({
            "id": "per_saved_edit",
            "projectID": "proj_1",
            "action": "edit",
            "resource": "*",
        }),
    ])
    .await;
    let client = xeloxy_engine::EngineClient::new(format!("http://127.0.0.1:{port}"));

    let outcome = crate::approval_bridge::revoke_in_sidecar(
        &client,
        "E:\\work",
        xeloxy_security::Capability::Shell,
    )
    .await;
    match outcome {
        crate::approval_bridge::SidecarRevocation::Cleared { count } => {
            assert_eq!(count, 1, "only the shell permission is withdrawn")
        }
        other => panic!("the sidecar's memory must be cleared: {other:?}"),
    }

    let deleted = deleted.lock().unwrap_or_else(|err| err.into_inner());
    assert_eq!(
        deleted.as_slice(),
        &["per_saved_bash".to_string()],
        "the saved shell permission is the one that is deleted"
    );
}

/// A sidecar that cannot be reached is reported, so the person is told
/// that its memory is still there.
#[tokio::test]
async fn a_sidecar_that_cannot_be_reached_is_reported() {
    // Nothing is listening on this port.
    let client = xeloxy_engine::EngineClient::new("http://127.0.0.1:1");

    let outcome = crate::approval_bridge::revoke_in_sidecar(
        &client,
        "E:\\work",
        xeloxy_security::Capability::Shell,
    )
    .await;
    assert!(
        !outcome.is_clear(),
        "the sidecar's memory is not clear when it could not be reached: {outcome:?}"
    );
}

/// A request that was waiting when the app was closed is shown again,
/// named as abandoned.
#[tokio::test]
async fn a_request_left_over_from_a_previous_run_is_shown_again() {
    let dir = tempfile::tempdir().expect("a temporary directory");
    let vault = test_vault(dir.path());
    let paths = test_paths(dir.path());
    let store = paths.config_dir().join("approvals.json");

    // The first run leaves a request waiting.
    {
        let state = AppState::bootstrap_with_vault(paths.clone(), vault.clone())
            .await
            .expect("the state starts");
        let ask = {
            let hub = Arc::clone(&state.approvals);
            tokio::spawn(async move {
                hub.ask(xeloxy_security::ApprovalPrompt {
                    request: xeloxy_security::ApprovalRequest {
                        id: "per_left_over".to_string(),
                        capability: xeloxy_security::Capability::Shell,
                        summary: "the agent wants to run a command".to_string(),
                        detail: None,
                        created: chrono::Utc::now(),
                        task_id: None,
                    },
                    project: "E:\\work".to_string(),
                    engine: "opencode".to_string(),
                })
                .await
            })
        };
        for _ in 0..50 {
            if state.approvals.pending_count() == 1 {
                break;
            }
            tokio::time::sleep(std::time::Duration::from_millis(10)).await;
        }
        assert_eq!(state.approvals.pending_count(), 1);
        state.approvals.refuse_all();
        let _ = ask.await;
    }

    // The second run finds it, and says it was left behind.
    let state = AppState::bootstrap_with_vault(paths.clone(), vault.clone())
        .await
        .expect("the state starts");
    let pending = crate::approval_bridge::pending(&state.approvals);
    assert_eq!(pending.len(), 1);
    assert_eq!(pending[0].id, "per_left_over");
    assert_eq!(
        pending[0].state,
        xeloxy_security::ApprovalState::Abandoned,
        "the request is named as abandoned, not as waiting"
    );
    assert!(store.exists(), "the request was kept in the profile");
}

/// A small PNG, used as a stand-in for a camera frame.
///
/// The tests never open the real camera: a picture that looks like one is
/// enough to prove the frame is handled and that it does not stay on disk.
fn synthetic_frame() -> String {
    // A 1x1 PNG.
    const PNG: [u8; 67] = [
        0x89, 0x50, 0x4e, 0x47, 0x0d, 0x0a, 0x1a, 0x0a, 0x00, 0x00, 0x00, 0x0d, 0x49, 0x48, 0x44,
        0x52, 0x00, 0x00, 0x00, 0x01, 0x00, 0x00, 0x00, 0x01, 0x08, 0x06, 0x00, 0x00, 0x00, 0x1f,
        0x15, 0xc4, 0x89, 0x00, 0x00, 0x00, 0x0a, 0x49, 0x44, 0x41, 0x54, 0x78, 0x9c, 0x63, 0x00,
        0x01, 0x00, 0x00, 0x05, 0x00, 0x01, 0x0d, 0x0a, 0x2d, 0xb4, 0x00, 0x00, 0x00, 0x00, 0x49,
        0x45, 0x4e, 0x44, 0xae, 0x42, 0x60, 0x82,
    ];
    xeloxy_vision::image::base64_encode(&PNG)
}

/// Every file under a directory, with its bytes.
fn files_under(dir: &std::path::Path) -> Vec<(std::path::PathBuf, Vec<u8>)> {
    let mut found = Vec::new();
    let mut stack = vec![dir.to_path_buf()];
    while let Some(current) = stack.pop() {
        let Ok(entries) = std::fs::read_dir(&current) else {
            continue;
        };
        for entry in entries.flatten() {
            let path = entry.path();
            if path.is_dir() {
                stack.push(path);
            } else if let Ok(bytes) = std::fs::read(&path) {
                found.push((path, bytes));
            }
        }
    }
    found
}

#[tokio::test]
async fn a_camera_frame_is_never_written_to_the_profile() {
    let _guard = xeloxy_security::test_support::vault_guard();
    let dir = tempfile::tempdir().expect("a temporary directory");
    let paths = test_paths(dir.path());
    let vault = test_vault(dir.path());
    let state = Arc::new(
        AppState::bootstrap_with_vault(paths.clone(), vault)
            .await
            .expect("the state starts"),
    );

    /* The browser reports a camera, starts a session and sends a frame. */
    let app = crate::router(state.clone());
    let devices = axum::body::Body::from(
        serde_json::json!({"devices": [{"id": "cam-0", "label": "Synthetic camera"}]}).to_string(),
    );
    let response = app
        .clone()
        .oneshot(
            axum::http::Request::post("/api/vision/devices")
                .header("content-type", "application/json")
                .body(devices)
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(response.status(), 200);

    let started = axum::body::Body::from(
        serde_json::json!({
            "action": "start",
            "source": "camera",
            "mode": "snapshot",
            "device_id": "cam-0",
        })
        .to_string(),
    );
    let response = app
        .clone()
        .oneshot(
            axum::http::Request::post("/api/vision/capture")
                .header("content-type", "application/json")
                .body(started)
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(response.status(), 200);
    let body = axum::body::to_bytes(response.into_body(), 64 * 1024)
        .await
        .unwrap();
    let session: serde_json::Value = serde_json::from_slice(&body).unwrap();
    let session_id = session["session"]["id"].as_str().unwrap().to_string();

    /* The person agrees, so the session runs. */
    let grant = axum::body::Body::from(
        serde_json::json!({
            "action": "grant",
            "session_id": session_id,
            "provider_id": "nvidia-nim",
            "provider": "NVIDIA NIM",
            "local": false,
        })
        .to_string(),
    );
    let response = app
        .clone()
        .oneshot(
            axum::http::Request::post("/api/vision/capture")
                .header("content-type", "application/json")
                .body(grant)
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(response.status(), 200);

    let frame = synthetic_frame();
    let payload = axum::body::Body::from(
        serde_json::json!({"session_id": session_id, "image": frame}).to_string(),
    );
    let response = app
        .oneshot(
            axum::http::Request::post("/api/vision/frame")
                .header("content-type", "application/json")
                .body(payload)
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(response.status(), 200);

    /* The frame was counted, and it is nowhere on disk. */
    let counted = {
        let capture = state.capture.read().await;
        capture.session(&session_id).unwrap().frames_captured
    };
    assert_eq!(counted, 1);

    let raw = xeloxy_vision::image::base64_decode(&frame).unwrap();
    for (path, bytes) in files_under(paths.root()) {
        assert!(
            !bytes
                .windows(raw.len().min(bytes.len().max(1)))
                .any(|window| window == raw.as_slice()),
            "the frame was written to {}",
            path.display()
        );
        assert!(
            !String::from_utf8_lossy(&bytes).contains(&frame),
            "the frame was written to {}",
            path.display()
        );
    }
}

#[tokio::test]
async fn a_frame_without_a_live_consent_is_refused() {
    let _guard = xeloxy_security::test_support::vault_guard();
    let dir = tempfile::tempdir().expect("a temporary directory");
    let paths = test_paths(dir.path());
    let vault = test_vault(dir.path());
    let state = Arc::new(
        AppState::bootstrap_with_vault(paths.clone(), vault)
            .await
            .expect("the state starts"),
    );

    /* A session that was granted, but whose consent was withdrawn. */
    state
        .capture
        .write()
        .await
        .set_devices(vec![xeloxy_vision::CaptureDevice {
            id: "cam-0".into(),
            label: "Synthetic camera".into(),
            kind: xeloxy_vision::CaptureSource::Camera,
        }]);
    let session = state
        .capture
        .write()
        .await
        .start(xeloxy_vision::CaptureRequest {
            source: xeloxy_vision::CaptureSource::Camera,
            mode: xeloxy_vision::CaptureMode::Snapshot,
            device_id: Some("cam-0".into()),
            interval_ms: None,
            max_duration_s: Some(30),
            destination: xeloxy_vision::FrameDestination::LocalOnly,
            retention: xeloxy_vision::RetentionPolicy::Ephemeral,
            model_id: None,
        })
        .unwrap();
    state
        .capture
        .write()
        .await
        .grant_consent(
            &session.id,
            xeloxy_vision::CaptureConsent {
                provider_id: "nvidia-nim".into(),
                provider: "NVIDIA NIM".into(),
                local: false,
                granted_at: 1,
                withdrawn_at: None,
            },
        )
        .unwrap();
    state
        .capture
        .write()
        .await
        .withdraw_consent(&session.id)
        .unwrap();

    /* The frame is refused, because the consent is gone. */
    let app = crate::router(state.clone());
    let payload = axum::body::Body::from(
        serde_json::json!({
            "message": "what do you see?",
            "image": synthetic_frame(),
        })
        .to_string(),
    );
    let response = app
        .oneshot(
            axum::http::Request::post("/api/chat")
                .header("content-type", "application/json")
                .body(payload)
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(response.status(), 400);
    let body = axum::body::to_bytes(response.into_body(), 64 * 1024)
        .await
        .unwrap();
    let text = String::from_utf8_lossy(&body);
    assert!(
        text.contains("consent"),
        "the refusal names the consent: {text}"
    );
}

/// The hardware gate is the record of the person's answer.
///
/// The desktop shell asks it before it lets the webview open the camera
/// or the microphone, so the interface has to be able to open and close
/// it, and to read it back.
#[tokio::test]
async fn the_hardware_gate_opens_and_closes_with_the_persons_answer() {
    let _guard = xeloxy_security::test_support::vault_guard();
    let dir = tempfile::tempdir().expect("a temporary directory");
    let paths = test_paths(dir.path());
    let vault = test_vault(dir.path());
    let state = Arc::new(
        AppState::bootstrap_with_vault(paths.clone(), vault)
            .await
            .expect("the state starts"),
    );
    let app = crate::router(state.clone());

    /* Nothing is allowed before the person says so. */
    let response = app
        .clone()
        .oneshot(
            axum::http::Request::get("/api/hardware")
                .body(axum::body::Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(response.status(), 200);
    let body = axum::body::to_bytes(response.into_body(), 64 * 1024)
        .await
        .unwrap();
    let status: serde_json::Value = serde_json::from_slice(&body).unwrap();
    assert_eq!(status["camera"], false);
    assert_eq!(status["microphone"], false);

    /* The person agrees to the camera. */
    let response = app
        .clone()
        .oneshot(
            axum::http::Request::post("/api/hardware/camera")
                .header("content-type", "application/json")
                .body(axum::body::Body::from(
                    serde_json::json!({ "allowed": true }).to_string(),
                ))
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(response.status(), 200);
    assert!(state.hardware.camera_allowed());
    assert!(!state.hardware.microphone_allowed());

    /* The microphone is a separate answer. */
    let response = app
        .clone()
        .oneshot(
            axum::http::Request::post("/api/hardware/microphone")
                .header("content-type", "application/json")
                .body(axum::body::Body::from(
                    serde_json::json!({ "allowed": true }).to_string(),
                ))
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(response.status(), 200);
    assert!(state.hardware.microphone_allowed());

    /* The camera is closed again when the person turns it off. */
    let response = app
        .oneshot(
            axum::http::Request::post("/api/hardware/camera")
                .header("content-type", "application/json")
                .body(axum::body::Body::from(
                    serde_json::json!({ "allowed": false }).to_string(),
                ))
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(response.status(), 200);
    assert!(!state.hardware.camera_allowed());
    assert!(
        state.hardware.microphone_allowed(),
        "closing the camera leaves the microphone alone"
    );
}

/// A workspace folder with a file in it, and the state that knows about it.
async fn workspace_fixture(dir: &std::path::Path) -> (Arc<AppState>, std::path::PathBuf) {
    let vault = test_vault(dir);
    let paths = test_paths(dir);
    let state = AppState::bootstrap_with_vault(paths.clone(), vault.clone())
        .await
        .expect("the state starts");

    let folder = dir.join("work");
    std::fs::create_dir_all(folder.join("src")).expect("the folder is made");
    std::fs::write(folder.join("src").join("main.rs"), "fn main() {}\n")
        .expect("the file is written");

    let mut settings = crate::settings_api::load(&state);
    settings
        .workspaces
        .push(crate::settings_api::WorkspaceEntry {
            id: "ws-1".to_string(),
            name: "Work".to_string(),
            folder: folder.to_string_lossy().to_string(),
        });
    crate::settings_api::save(&state, &settings).expect("the settings are saved");
    (Arc::new(state), folder)
}

#[tokio::test]
async fn the_explorer_walks_a_folder_the_person_bound() {
    let dir = tempfile::tempdir().expect("a temporary directory");
    let (state, folder) = workspace_fixture(dir.path()).await;

    let response = crate::workspace_api::tree(
        axum::extract::State(state),
        axum::extract::Query(crate::workspace_api::TreeQuery {
            folder: folder.to_string_lossy().to_string(),
        }),
    )
    .await;
    let body = response.0;
    assert_eq!(body["ok"], true);
    let tree = &body["tree"];
    let names: Vec<String> = tree["children"]
        .as_array()
        .expect("the tree has children")
        .iter()
        .map(|node| node["name"].as_str().unwrap_or_default().to_string())
        .collect();
    assert!(
        names.contains(&"src".to_string()),
        "the folder is in the tree"
    );
}

#[tokio::test]
async fn the_explorer_refuses_a_folder_that_was_never_bound() {
    let dir = tempfile::tempdir().expect("a temporary directory");
    let (state, _folder) = workspace_fixture(dir.path()).await;
    let elsewhere = dir.path().join("elsewhere");
    std::fs::create_dir_all(&elsewhere).expect("the folder is made");

    let response = crate::workspace_api::tree(
        axum::extract::State(state),
        axum::extract::Query(crate::workspace_api::TreeQuery {
            folder: elsewhere.to_string_lossy().to_string(),
        }),
    )
    .await;
    assert!(response.0["error"].is_string(), "the folder is refused");
}

#[tokio::test]
async fn the_viewer_opens_a_file_inside_the_workspace() {
    let dir = tempfile::tempdir().expect("a temporary directory");
    let (state, folder) = workspace_fixture(dir.path()).await;

    let response = crate::workspace_api::file(
        axum::extract::State(state),
        axum::extract::Query(crate::workspace_api::FileQuery {
            folder: folder.to_string_lossy().to_string(),
            path: "src/main.rs".to_string(),
        }),
    )
    .await;
    let body = response.0;
    assert_eq!(body["ok"], true);
    assert_eq!(body["content"], "fn main() {}\n");
    assert_eq!(body["is_binary"], false);
}

#[tokio::test]
async fn the_viewer_refuses_a_path_that_climbs_out_of_the_workspace() {
    let dir = tempfile::tempdir().expect("a temporary directory");
    let (state, folder) = workspace_fixture(dir.path()).await;
    std::fs::write(dir.path().join("secret.txt"), "not for the workspace\n")
        .expect("the file is written");

    let response = crate::workspace_api::file(
        axum::extract::State(state),
        axum::extract::Query(crate::workspace_api::FileQuery {
            folder: folder.to_string_lossy().to_string(),
            path: "../secret.txt".to_string(),
        }),
    )
    .await;
    assert!(response.0["error"].is_string(), "the path is refused");
}

#[tokio::test]
async fn the_folder_picker_route_answers_with_the_folder_that_was_chosen() {
    /* The picker opens a native window and waits for a person, so the test
    puts its own picker in the state. What it proves is that the route
    is there and that it answers in the shape the interface expects. */
    let dir = tempfile::tempdir().expect("a temporary directory");
    let vault = test_vault(dir.path());
    let paths = test_paths(dir.path());
    let state = Arc::new(
        AppState::bootstrap_with_vault(paths.clone(), vault.clone())
            .await
            .expect("the state starts"),
    );
    *state.picker.write().await = Some(Arc::new(|| {
        Some(std::path::PathBuf::from("E:\\chosen\\folder"))
    }));

    let app = crate::router(state);
    let response = app
        .oneshot(
            axum::http::Request::post("/api/workspace/pick-folder")
                .body(axum::body::Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(response.status(), 200);
    let body = axum::body::to_bytes(response.into_body(), usize::MAX)
        .await
        .expect("the body is read");
    let body: serde_json::Value = serde_json::from_slice(&body).expect("the body is json");
    assert_eq!(body["ok"], true);
    assert_eq!(body["cancelled"], false);
    assert_eq!(body["folder"], "E:\\chosen\\folder");
}

#[tokio::test]
async fn closing_the_folder_picker_is_not_an_error() {
    let dir = tempfile::tempdir().expect("a temporary directory");
    let vault = test_vault(dir.path());
    let paths = test_paths(dir.path());
    let state = Arc::new(
        AppState::bootstrap_with_vault(paths.clone(), vault.clone())
            .await
            .expect("the state starts"),
    );
    *state.picker.write().await = Some(Arc::new(|| None));

    let app = crate::router(state);
    let response = app
        .oneshot(
            axum::http::Request::post("/api/workspace/pick-folder")
                .body(axum::body::Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(response.status(), 200);
    let body = axum::body::to_bytes(response.into_body(), usize::MAX)
        .await
        .expect("the body is read");
    let body: serde_json::Value = serde_json::from_slice(&body).expect("the body is json");
    assert_eq!(body["ok"], true);
    assert_eq!(body["cancelled"], true);
}

#[tokio::test]
async fn a_session_patch_persists_the_draft_and_the_pin() {
    let dir = tempfile::tempdir().expect("a temporary directory");
    let vault = test_vault(dir.path());
    let paths = test_paths(dir.path());
    let state = Arc::new(
        AppState::bootstrap_with_vault(paths.clone(), vault.clone())
            .await
            .expect("the state starts"),
    );

    let app = crate::router(state);
    let created = app
        .clone()
        .oneshot(
            axum::http::Request::post("/api/sessions")
                .header("content-type", "application/json")
                .body(axum::body::Body::from(r#"{"title":"Draft chat"}"#))
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(created.status(), 200);
    let body = axum::body::to_bytes(created.into_body(), usize::MAX)
        .await
        .expect("the body is read");
    let body: serde_json::Value = serde_json::from_slice(&body).expect("the body is json");
    let id = body["session"]["id"]
        .as_str()
        .expect("the session has an id")
        .to_string();

    let patched = app
        .clone()
        .oneshot(
            axum::http::Request::patch(format!("/api/sessions/{id}"))
                .header("content-type", "application/json")
                .body(axum::body::Body::from(
                    serde_json::json!({
                        "draft": "half a thought",
                        "pinned": true,
                    })
                    .to_string(),
                ))
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(patched.status(), 200);

    let opened = app
        .clone()
        .oneshot(
            axum::http::Request::get(format!("/api/sessions/{id}"))
                .body(axum::body::Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    let body = axum::body::to_bytes(opened.into_body(), usize::MAX)
        .await
        .expect("the body is read");
    let body: serde_json::Value = serde_json::from_slice(&body).expect("the body is json");
    assert_eq!(body["session"]["draft"], "half a thought");
    assert_eq!(body["session"]["pinned"], true);

    let listed = app
        .oneshot(
            axum::http::Request::get("/api/sessions")
                .body(axum::body::Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    let body = axum::body::to_bytes(listed.into_body(), usize::MAX)
        .await
        .expect("the body is read");
    let body: serde_json::Value = serde_json::from_slice(&body).expect("the body is json");
    let session = body["sessions"]
        .as_array()
        .expect("the sessions are a list")
        .iter()
        .find(|session| session["id"] == id)
        .expect("the session is listed");
    assert_eq!(session["pinned"], true);
}

#[tokio::test]
async fn a_conversation_can_be_started_before_a_workspace_is_chosen() {
    let dir = tempfile::tempdir().expect("a temporary directory");
    let vault = test_vault(dir.path());
    let paths = test_paths(dir.path());
    let state = Arc::new(
        AppState::bootstrap_with_vault(paths.clone(), vault.clone())
            .await
            .expect("the state starts"),
    );

    let app = crate::router(state);
    let response = app
        .clone()
        .oneshot(
            axum::http::Request::post("/api/sessions")
                .header("content-type", "application/json")
                .body(axum::body::Body::from(r#"{"title":"New session"}"#))
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(response.status(), 200);
    let body = axum::body::to_bytes(response.into_body(), usize::MAX)
        .await
        .expect("the body is read");
    let body: serde_json::Value = serde_json::from_slice(&body).expect("the body is json");
    assert_eq!(body["ok"], true);
    /* A conversation can start before a folder is chosen. It runs in the
    profile root, but it is not filed under a synthetic General workspace. */
    let workspace = body["session"]["workspace"].as_str().unwrap_or_default();
    assert_eq!(workspace, paths.root().to_string_lossy().as_ref());
    assert_eq!(body["session"]["unbound"], true);
    assert!(
        !paths.root().join("workspaces").join("general").exists(),
        "starting a conversation did not create a General workspace"
    );

    let listed = app
        .oneshot(
            axum::http::Request::get("/api/sessions")
                .body(axum::body::Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(listed.status(), 200);
    let body = axum::body::to_bytes(listed.into_body(), usize::MAX)
        .await
        .expect("the body is read");
    let body: serde_json::Value = serde_json::from_slice(&body).expect("the body is json");
    let session = body["sessions"]
        .as_array()
        .expect("the sessions are a list")
        .first()
        .expect("the conversation is listed");
    assert_eq!(session["unbound"], true);
    assert!(
        !body["workspaces"]
            .as_array()
            .expect("the workspaces are a list")
            .iter()
            .any(|workspace| workspace.as_str().unwrap_or_default().ends_with("general")),
        "the profile-root conversation did not add a General workspace"
    );
}

#[tokio::test]
async fn a_conversation_can_be_bound_to_a_workspace_after_it_is_started() {
    let dir = tempfile::tempdir().expect("a temporary directory");
    let (state, folder) = workspace_fixture(dir.path()).await;

    let app = crate::router(state);
    let created = app
        .clone()
        .oneshot(
            axum::http::Request::post("/api/sessions")
                .header("content-type", "application/json")
                .body(axum::body::Body::from(r#"{"title":"New session"}"#))
                .unwrap(),
        )
        .await
        .unwrap();
    let body = axum::body::to_bytes(created.into_body(), usize::MAX)
        .await
        .expect("the body is read");
    let body: serde_json::Value = serde_json::from_slice(&body).expect("the body is json");
    let id = body["session"]["id"]
        .as_str()
        .expect("the session has an id");

    let response = app
        .oneshot(
            axum::http::Request::patch(format!("/api/sessions/{id}"))
                .header("content-type", "application/json")
                .body(axum::body::Body::from(
                    serde_json::json!({ "workspace": folder.to_string_lossy() }).to_string(),
                ))
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(response.status(), 200);
    let body = axum::body::to_bytes(response.into_body(), usize::MAX)
        .await
        .expect("the body is read");
    let body: serde_json::Value = serde_json::from_slice(&body).expect("the body is json");
    assert_eq!(
        body["session"]["workspace"],
        folder.to_string_lossy().as_ref()
    );
}

#[tokio::test]
async fn a_conversation_cannot_be_bound_to_a_folder_that_is_not_there() {
    let dir = tempfile::tempdir().expect("a temporary directory");
    let vault = test_vault(dir.path());
    let paths = test_paths(dir.path());
    let state = Arc::new(
        AppState::bootstrap_with_vault(paths.clone(), vault.clone())
            .await
            .expect("the state starts"),
    );

    let app = crate::router(state);
    let created = app
        .clone()
        .oneshot(
            axum::http::Request::post("/api/sessions")
                .header("content-type", "application/json")
                .body(axum::body::Body::from(r#"{"title":"New session"}"#))
                .unwrap(),
        )
        .await
        .unwrap();
    let body = axum::body::to_bytes(created.into_body(), usize::MAX)
        .await
        .expect("the body is read");
    let body: serde_json::Value = serde_json::from_slice(&body).expect("the body is json");
    let id = body["session"]["id"]
        .as_str()
        .expect("the session has an id");

    let response = app
        .oneshot(
            axum::http::Request::patch(format!("/api/sessions/{id}"))
                .header("content-type", "application/json")
                .body(axum::body::Body::from(
                    r#"{"workspace":"C:\\definitely\\not\\here"}"#,
                ))
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(response.status(), 400);
}

#[tokio::test]
async fn the_file_manager_only_opens_a_folder_the_person_bound() {
    let dir = tempfile::tempdir().expect("a temporary directory");
    let (state, _folder) = workspace_fixture(dir.path()).await;
    let elsewhere = dir.path().join("elsewhere");
    std::fs::create_dir_all(&elsewhere).expect("the folder is made");

    let response = crate::workspace_api::reveal(
        axum::extract::State(state),
        axum::Json(crate::workspace_api::RevealRequest {
            folder: elsewhere.to_string_lossy().to_string(),
        }),
    )
    .await;
    assert!(response.0["error"].is_string(), "the folder is refused");
}

#[tokio::test]
async fn a_bound_workspace_is_offered_in_the_rail() {
    /* The rail and the Workspaces screen read the same list, so a folder
    the person bound is offered in both. */
    let dir = tempfile::tempdir().expect("a temporary directory");
    let vault = test_vault(dir.path());
    let paths = test_paths(dir.path());
    let state = Arc::new(
        AppState::bootstrap_with_vault(paths.clone(), vault.clone())
            .await
            .expect("the state starts"),
    );
    let folder = dir.path().join("work");
    std::fs::create_dir_all(&folder).expect("the folder is made");

    let app = crate::router(state);
    let added = app
        .clone()
        .oneshot(
            axum::http::Request::post("/api/settings/workspaces")
                .header("content-type", "application/json")
                .body(axum::body::Body::from(
                    serde_json::json!({
                        "name": "Work",
                        "folder": folder.to_string_lossy(),
                    })
                    .to_string(),
                ))
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(added.status(), 201);

    let response = app
        .oneshot(
            axum::http::Request::get("/api/sessions")
                .body(axum::body::Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    let body = axum::body::to_bytes(response.into_body(), usize::MAX)
        .await
        .expect("the body is read");
    let body: serde_json::Value = serde_json::from_slice(&body).expect("the body is json");
    let folders: Vec<String> = body["workspaces"]
        .as_array()
        .expect("the workspaces are a list")
        .iter()
        .map(|item| item.as_str().unwrap_or_default().to_string())
        .collect();
    /* The list holds the folder as the filesystem spells it, which is not
     * always the spelling that was sent in: the temporary folder is handed
     * out under a short name on some accounts. The folder is compared as
     * the folder it is. */
    let expected = std::fs::canonicalize(&folder).expect("the folder is canonical");
    assert!(
        folders.iter().any(|known| {
            std::fs::canonicalize(known)
                .map(|known| known == expected)
                .unwrap_or(false)
        }),
        "the folder is offered: {folders:?}"
    );
}

#[tokio::test]
async fn a_named_workspace_is_usable_in_the_rail_and_the_file_tree() {
    let dir = tempfile::tempdir().expect("a temporary directory");
    let vault = test_vault(dir.path());
    let paths = test_paths(dir.path());
    let state = Arc::new(
        AppState::bootstrap_with_vault(paths.clone(), vault.clone())
            .await
            .expect("the state starts"),
    );
    let folder = dir.path().join("work");
    std::fs::create_dir_all(&folder).expect("the folder is made");

    let app = crate::router(state.clone());
    let added = app
        .clone()
        .oneshot(
            axum::http::Request::post("/api/settings/workspaces")
                .header("content-type", "application/json")
                .body(axum::body::Body::from(
                    serde_json::json!({
                        "name": "Work",
                        "folder": folder.to_string_lossy(),
                    })
                    .to_string(),
                ))
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(added.status(), 201);
    let body = axum::body::to_bytes(added.into_body(), usize::MAX)
        .await
        .expect("the body is read");
    let body: serde_json::Value = serde_json::from_slice(&body).expect("the body is json");
    let id = body["workspace"]["id"]
        .as_str()
        .expect("the workspace has a stable id");
    let canonical = body["workspace"]["folder"]
        .as_str()
        .expect("the workspace has its canonical folder");
    assert_eq!(body["workspace"]["name"], "Work");
    assert!(!canonical.is_empty());

    let response = app
        .clone()
        .oneshot(
            axum::http::Request::get("/api/sessions")
                .body(axum::body::Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    let body = axum::body::to_bytes(response.into_body(), usize::MAX)
        .await
        .expect("the body is read");
    let body: serde_json::Value = serde_json::from_slice(&body).expect("the body is json");
    assert!(
        body["workspaces"]
            .as_array()
            .expect("the workspaces are a list")
            .iter()
            .any(|known| known.as_str() == Some(canonical)),
        "the registered folder is offered in the rail"
    );

    let response = crate::workspace_api::tree(
        axum::extract::State(state.clone()),
        axum::extract::Query(crate::workspace_api::TreeQuery {
            folder: canonical.to_string(),
        }),
    )
    .await;
    assert_eq!(
        response.0["ok"], true,
        "the registered folder can be walked"
    );

    let response = app
        .clone()
        .oneshot(
            axum::http::Request::post("/api/settings/workspaces/rename")
                .header("content-type", "application/json")
                .body(axum::body::Body::from(
                    serde_json::json!({ "id": id, "name": "Project" }).to_string(),
                ))
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(response.status(), 200);

    let response = app
        .clone()
        .oneshot(
            axum::http::Request::get("/api/settings")
                .body(axum::body::Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    let body = axum::body::to_bytes(response.into_body(), usize::MAX)
        .await
        .expect("the body is read");
    let body: serde_json::Value = serde_json::from_slice(&body).expect("the body is json");
    let renamed = body["settings"]["workspaces"]
        .as_array()
        .expect("the workspaces are a list")
        .iter()
        .find(|entry| entry["id"] == id)
        .expect("the workspace is in the registry");
    assert_eq!(renamed["name"], "Project");

    let response = app
        .clone()
        .oneshot(
            axum::http::Request::post("/api/settings/workspaces/remove")
                .header("content-type", "application/json")
                .body(axum::body::Body::from(
                    serde_json::json!({ "id": id }).to_string(),
                ))
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(response.status(), 200);

    let response = crate::workspace_api::tree(
        axum::extract::State(state),
        axum::extract::Query(crate::workspace_api::TreeQuery {
            folder: canonical.to_string(),
        }),
    )
    .await;
    assert!(
        response.0["error"].is_string(),
        "the removed folder is no longer authorized"
    );
}

/// The desktop button must use the same named registry as rename and remove.
#[test]
fn the_workspace_button_does_not_bypass_the_named_registry() {
    let actions = include_str!("assets/modules/actions.js");
    assert!(actions.contains("\"/api/settings/workspaces\""));
    assert!(!actions.contains("\"/api/workspaces\""));
}

#[test]
fn the_rail_keeps_profile_root_conversations_visible() {
    let loader = include_str!("assets/modules/loader.js");
    let shell = include_str!("assets/modules/views/shell.js");
    assert!(loader.contains("session.unbound"));
    assert!(shell.contains("workspace.unbound"));
    assert!(shell.contains("No workspace"));
}

/// Provider marks are part of the release, and every mark is local.
///
/// The resolver is embedded in the binary, so an installed build needs no
/// source tree or icon package beside it. The source is also checked for
/// remote URLs and fetches: a provider mark must never become a request
/// that leaves the machine.
#[test]
fn the_provider_marks_are_embedded_and_never_fetched_remotely() {
    let marks = include_str!("assets/modules/provider-marks.js");
    assert!(
        crate::MODULE_FILES
            .iter()
            .any(|(name, content)| *name == "provider-marks.js" && *content == marks),
        "the provider-mark module is served from the compiled binary"
    );
    assert!(marks.contains("simple-icons:openai"));
    assert!(marks.contains("xeloxy:local-runtime"));
    assert!(marks.contains("xeloxy:monogram"));
    assert!(!marks.contains("http://"));
    assert!(!marks.contains("https://"));
    assert!(!marks.contains("fetch("));
}

/// Every relative frontend import must be in the fixed module registry.
///
/// The browser loads the interface as one ES-module graph. A module that is
/// present in the source tree but missing from the registry makes the whole
/// page stay empty, because one failed import stops the entry point before
/// it can draw anything. This check reads the source graph and verifies that
/// every imported module can be served by the compiled binary.
#[test]
fn the_frontend_registry_covers_every_relative_module_import() {
    fn collect_javascript(directory: &std::path::Path, files: &mut Vec<std::path::PathBuf>) {
        let Ok(entries) = std::fs::read_dir(directory) else {
            return;
        };
        for entry in entries.flatten() {
            let path = entry.path();
            if path.is_dir() {
                collect_javascript(&path, files);
            } else if path.extension().is_some_and(|extension| extension == "js") {
                files.push(path);
            }
        }
    }

    fn relative_imports(source: &str) -> Vec<&str> {
        let mut imports = Vec::new();
        for marker in ["from \"", "from '", "import(\"", "import('"] {
            let quote = marker.chars().last().expect("an import marker has a quote");
            let mut offset = 0;
            while let Some(position) = source[offset..].find(marker) {
                let start = offset + position + marker.len();
                let Some(end) = source[start..].find(quote) else {
                    break;
                };
                let specifier = &source[start..start + end];
                if specifier.starts_with('.') {
                    imports.push(specifier);
                }
                offset = start + end + 1;
            }
        }
        imports
    }

    let assets =
        std::fs::canonicalize(std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("src/assets"))
            .expect("frontend assets have a canonical path");
    let mut sources = vec![assets.join("app.js")];
    collect_javascript(&assets.join("modules"), &mut sources);

    for source in sources {
        let text = std::fs::read_to_string(&source).expect("frontend source is readable");
        for specifier in relative_imports(&text) {
            let resolved = std::fs::canonicalize(
                source
                    .parent()
                    .expect("a source file has a parent")
                    .join(specifier),
            )
            .expect("a relative import names an existing frontend file");
            let relative = resolved
                .strip_prefix(&assets)
                .expect("a relative import stays inside the frontend assets")
                .to_string_lossy()
                .replace('\\', "/");
            let Some(module) = relative.strip_prefix("modules/") else {
                continue;
            };
            let registered = crate::MODULE_FILES
                .iter()
                .map(|(name, _)| *name)
                .collect::<Vec<_>>();
            assert!(
                registered.contains(&module),
                "{} imports {} ({:?}), but that module is absent from the release registry: {:?}",
                source.display(),
                module,
                module.as_bytes(),
                registered
            );
        }
    }
}

/// A fake Ollama runtime that answers with a fixed list of models.
async fn start_fake_ollama() -> String {
    use axum::routing::get;
    use axum::Json;
    use axum::Router;

    async fn tags() -> Json<serde_json::Value> {
        Json(serde_json::json!({
            "models": [
                {
                    "name": "qwen2.5-coder:3b",
                    "size": 1_929_912_626_u64,
                    "details": {
                        "parameter_size": "3B",
                        "quantization_level": "Q4_K_M",
                        "family": "qwen2"
                    }
                },
                {
                    "name": "gemma4:e2b-it-qat",
                    "size": 4_336_358_185_u64,
                    "details": {
                        "parameter_size": "2B",
                        "quantization_level": "Q8_0",
                        "family": "gemma4"
                    }
                },
                {
                    "name": "qwen3-embedding:0.6b",
                    "size": 639_150_858_u64,
                    "details": { "parameter_size": "0.6B", "family": "qwen3" }
                }
            ]
        }))
    }

    let listener = tokio::net::TcpListener::bind("127.0.0.1:0")
        .await
        .expect("the fake runtime binds");
    let address = listener.local_addr().expect("the address");
    let app = Router::new().route("/api/tags", get(tags));
    tokio::spawn(async move {
        let _ = axum::serve(listener, app).await;
    });
    format!("http://{address}/v1")
}

#[tokio::test]
async fn the_local_models_are_the_ones_the_runtime_reports() {
    let dir = tempfile::tempdir().expect("a temporary directory");
    let vault = test_vault(dir.path());
    let paths = test_paths(dir.path());
    let state = Arc::new(
        AppState::bootstrap_with_vault(paths.clone(), vault.clone())
            .await
            .expect("the state starts"),
    );

    /* The runtime is pointed at a fake one, so the test does not depend on
    what happens to be running on the machine. */
    let base_url = start_fake_ollama().await;
    {
        let mut router = state.router.write().await;
        let mut definition = router
            .registry()
            .provider("ollama")
            .cloned()
            .expect("the Ollama provider is in the catalogue");
        definition.base_url = base_url;
        router.registry_mut().register_provider(definition);
    }

    let app = crate::router(state);
    let response = app
        .oneshot(
            axum::http::Request::get("/api/local/models?id=ollama")
                .body(axum::body::Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(response.status(), 200);
    let body = axum::body::to_bytes(response.into_body(), usize::MAX)
        .await
        .expect("the body is read");
    let body: serde_json::Value = serde_json::from_slice(&body).expect("the body is json");

    assert_eq!(body["running"], true);
    assert_eq!(body["reason"], "");
    let models = body["models"].as_array().expect("the models are a list");
    assert_eq!(models.len(), 3, "every model the runtime reports is listed");

    let names: Vec<&str> = models
        .iter()
        .map(|model| model["name"].as_str().unwrap_or_default())
        .collect();
    assert_eq!(
        names,
        vec![
            "qwen2.5-coder:3b",
            "gemma4:e2b-it-qat",
            "qwen3-embedding:0.6b"
        ],
        "the names are the ones the runtime knows"
    );

    /* The embedding model is marked, so the interface can say what it is. */
    assert_eq!(models[2]["embedding"], true);
    assert_eq!(models[0]["embedding"], false);

    /* The fit is decided against the budget for local models.
     *
     * The budget itself belongs to the machine: a build agent with no
     * measured VRAM reports zero, and a workstation reports what its card
     * has. The rule is what this test covers — a model fits when it fits
     * in the budget, and a machine that has no measured budget does not
     * say no. The budget of any one machine is not a property of the
     * code. */
    let budget = body["vram_budget_mb"].as_u64().unwrap_or_default();
    let fits: Vec<bool> = models
        .iter()
        .map(|model| model["fits"].as_bool().unwrap_or(false))
        .collect();
    let size = |index: usize| models[index]["size_bytes"].as_u64().unwrap_or_default();
    if budget == 0 {
        assert!(
            fits.iter().all(|fits| *fits),
            "a machine with no measured budget does not say no"
        );
    } else {
        assert_eq!(
            fits[0],
            size(0) <= budget * 1024 * 1024,
            "the fit follows the budget"
        );
        assert_eq!(
            fits[1],
            size(1) <= budget * 1024 * 1024,
            "the fit follows the budget"
        );
    }
}

#[tokio::test]
async fn a_runtime_that_is_not_running_is_reported_as_not_running() {
    let dir = tempfile::tempdir().expect("a temporary directory");
    let vault = test_vault(dir.path());
    let paths = test_paths(dir.path());
    let state = Arc::new(
        AppState::bootstrap_with_vault(paths.clone(), vault.clone())
            .await
            .expect("the state starts"),
    );

    /* A port that nothing is listening on. */
    {
        let mut router = state.router.write().await;
        let mut definition = router
            .registry()
            .provider("ollama")
            .cloned()
            .expect("the Ollama provider is in the catalogue");
        definition.base_url = "http://127.0.0.1:1/v1".to_string();
        router.registry_mut().register_provider(definition);
    }

    let app = crate::router(state);
    let response = app
        .oneshot(
            axum::http::Request::get("/api/local/models?id=ollama")
                .body(axum::body::Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(response.status(), 200);
    let body = axum::body::to_bytes(response.into_body(), usize::MAX)
        .await
        .expect("the body is read");
    let body: serde_json::Value = serde_json::from_slice(&body).expect("the body is json");

    assert_eq!(body["running"], false);
    assert_eq!(body["models"].as_array().map(Vec::len), Some(0));
    let reason = body["reason"].as_str().unwrap_or_default();
    assert!(
        !reason.is_empty(),
        "the reason the runtime did not answer is kept"
    );
}

#[test]
fn a_model_fits_when_it_is_inside_the_budget() {
    assert!(crate::fits_local_budget(1_000, 1));
    assert!(!crate::fits_local_budget(2 * 1024 * 1024, 1));
    assert!(crate::fits_local_budget(1024 * 1024, 1));
    assert!(!crate::fits_local_budget(1024 * 1024 + 1, 1));
    /* A machine with no measured budget is not a machine that can say no. */
    assert!(crate::fits_local_budget(u64::MAX, 0));
}

/// A model that can answer out loud.
fn voice_model(id: &str, provider: &str) -> xeloxy_core::ModelDefinition {
    xeloxy_core::ModelDefinition {
        id: id.to_string(),
        provider_id: provider.to_string(),
        model: id.to_string(),
        display_name: id.to_string(),
        context_window: 32_000,
        cost_tier: xeloxy_core::CostTier::Low,
        ttft_ms: 120,
        capabilities: vec![xeloxy_core::TaskClass::VoiceConversation],
        effort_levels: Vec::new(),
        voice_capable: true,
        tts_capable: false,
        stt_capable: false,
        local: false,
    }
}

#[tokio::test]
async fn the_voice_brain_is_chosen_and_kept() {
    let dir = tempfile::tempdir().expect("a temporary directory");
    let vault = test_vault(dir.path());
    let paths = test_paths(dir.path());
    let state = Arc::new(
        AppState::bootstrap_with_vault(paths.clone(), vault.clone())
            .await
            .expect("the state starts"),
    );

    {
        let mut router = state.router.write().await;
        let registry = router.registry_mut();
        registry.register_provider(effort_provider("voice-a"));
        registry.register_model(voice_model("voice-a/fast", "voice-a"));
        registry.register_model(effort_model("voice-a/quiet", "voice-a", &[]));
        registry.set_connected("voice-a", true);
    }

    /* A model that cannot answer out loud is refused, so the choice cannot
    be saved and then fail on the next spoken reply. */
    let refused = crate::set_voice_brain(
        axum::extract::State(Arc::clone(&state)),
        axum::Json(crate::VoiceBrainRequest {
            model: Some("voice-a/quiet".to_string()),
        }),
    )
    .await;
    assert_eq!(refused.status(), 400);

    /* A model that can answer is chosen, and the answer names it. */
    let chosen = crate::set_voice_brain(
        axum::extract::State(Arc::clone(&state)),
        axum::Json(crate::VoiceBrainRequest {
            model: Some("voice-a/fast".to_string()),
        }),
    )
    .await;
    assert_eq!(chosen.status(), 200);
    let body = axum::body::to_bytes(chosen.into_body(), usize::MAX)
        .await
        .expect("the body is read");
    let body: serde_json::Value = serde_json::from_slice(&body).expect("the body is json");
    assert_eq!(body["preferred_voice_brain"], "voice-a/fast");
    assert_eq!(body["voice_mode"], "manual");
    assert_eq!(body["selection"]["brain"]["id"], "voice-a/fast");

    /* The choice is in the saved configuration, so it comes back on the next
    start. */
    let on_disk = xeloxy_core::AppConfig::load(&paths).expect("the config loads");
    assert_eq!(
        on_disk.preferred_voice_brain.as_deref(),
        Some("voice-a/fast"),
        "the choice survives a restart"
    );

    /* The voices route reports the chosen brain. */
    let voices = crate::voices(axum::extract::State(Arc::clone(&state))).await;
    assert_eq!(voices["preferred_voice_brain"], "voice-a/fast");
    assert_eq!(voices["selection"]["brain"]["id"], "voice-a/fast");

    /* Clearing it puts the app back in charge. */
    let cleared = crate::set_voice_brain(
        axum::extract::State(Arc::clone(&state)),
        axum::Json(crate::VoiceBrainRequest { model: None }),
    )
    .await;
    assert_eq!(cleared.status(), 200);
    let config = state.config.read().await.clone();
    assert_eq!(config.preferred_voice_brain, None);
    assert_eq!(config.voice_mode, xeloxy_core::VoiceMode::AutoBest);
}

/// The stop button reaches the run that is actually working.
///
/// The person stops a message that is taking too long. The stop has to
/// reach the engine, not only the browser, so the engine stops working on
/// it instead of finishing into the void.
#[tokio::test]
async fn stopping_a_run_reaches_the_run_in_flight() {
    let _guard = xeloxy_security::test_support::vault_guard();
    let dir = tempfile::tempdir().expect("a temporary directory");
    let paths = test_paths(dir.path());
    let vault = test_vault(dir.path());
    let state = Arc::new(
        AppState::bootstrap_with_vault(paths.clone(), vault)
            .await
            .expect("the state is built"),
    );

    /* A run is in flight for this conversation. */
    let permit = state
        .chat_cancels
        .try_register("conversation-1", "run-1", "rig", 0)
        .await
        .expect("the first run is admitted");
    let token = permit.token().clone();
    assert!(!token.is_cancelled());

    let app = crate::router(state.clone());
    let response = app
        .oneshot(
            axum::http::Request::post("/api/chat/cancel")
                .header("content-type", "application/json")
                .body(axum::body::Body::from(
                    serde_json::json!({ "conversation": "conversation-1" }).to_string(),
                ))
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(response.status(), 200);
    let body = axum::body::to_bytes(response.into_body(), 64 * 1024)
        .await
        .unwrap();
    let text = String::from_utf8_lossy(&body);
    assert!(
        text.contains("\"stopped\":true"),
        "the run was stopped: {text}"
    );
    assert!(token.is_cancelled(), "the run in flight was told to stop");
}

/// A conversation with nothing running in it has nothing to stop.
///
/// That is not an error: the person pressed the stop button after the
/// answer had already arrived.
#[tokio::test]
async fn stopping_a_conversation_with_no_run_is_not_an_error() {
    let _guard = xeloxy_security::test_support::vault_guard();
    let dir = tempfile::tempdir().expect("a temporary directory");
    let paths = test_paths(dir.path());
    let vault = test_vault(dir.path());
    let state = Arc::new(
        AppState::bootstrap_with_vault(paths.clone(), vault)
            .await
            .expect("the state is built"),
    );

    let app = crate::router(state.clone());
    let response = app
        .oneshot(
            axum::http::Request::post("/api/chat/cancel")
                .header("content-type", "application/json")
                .body(axum::body::Body::from(
                    serde_json::json!({ "conversation": "conversation-1" }).to_string(),
                ))
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(response.status(), 200);
    let body = axum::body::to_bytes(response.into_body(), 64 * 1024)
        .await
        .unwrap();
    let text = String::from_utf8_lossy(&body);
    assert!(
        text.contains("\"stopped\":false"),
        "there was nothing to stop: {text}"
    );
}

/// The stop needs to know which conversation to stop.
#[tokio::test]
async fn stopping_without_a_conversation_is_refused() {
    let _guard = xeloxy_security::test_support::vault_guard();
    let dir = tempfile::tempdir().expect("a temporary directory");
    let paths = test_paths(dir.path());
    let vault = test_vault(dir.path());
    let state = Arc::new(
        AppState::bootstrap_with_vault(paths.clone(), vault)
            .await
            .expect("the state is built"),
    );

    let app = crate::router(state.clone());
    let response = app
        .oneshot(
            axum::http::Request::post("/api/chat/cancel")
                .header("content-type", "application/json")
                .body(axum::body::Body::from(
                    serde_json::json!({ "conversation": "  " }).to_string(),
                ))
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(response.status(), 400);
}

/// Read the cache until the job that is running has finished.
async fn wait_for_the_cache_job(app: axum::Router) -> serde_json::Value {
    for _ in 0..100 {
        let response = app
            .clone()
            .oneshot(
                axum::http::Request::get("/api/cache")
                    .body(axum::body::Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(response.status(), 200);
        let body = axum::body::to_bytes(response.into_body(), 64 * 1024)
            .await
            .unwrap();
        let answer: serde_json::Value = serde_json::from_slice(&body).unwrap();
        let phase = answer["job"]["phase"].as_str().unwrap_or("");
        if phase != "working" {
            return answer;
        }
        tokio::time::sleep(std::time::Duration::from_millis(20)).await;
    }
    panic!("the cache job did not finish");
}

/// The cache is read, repaired and reset, and the profile is never touched.
#[tokio::test]
async fn the_cache_is_repaired_and_reset_without_touching_the_profile() {
    let _guard = xeloxy_security::test_support::vault_guard();
    let dir = tempfile::tempdir().expect("a temporary directory");
    let paths = test_paths(dir.path());
    let vault = test_vault(dir.path());
    let state = Arc::new(
        AppState::bootstrap_with_vault(paths.clone(), vault)
            .await
            .expect("the state is built"),
    );

    /* The cache holds a derived file and the window's own folder. */
    let cache = paths.cache_dir();
    std::fs::create_dir_all(cache.join("webview2")).expect("the window folder");
    std::fs::write(cache.join("webview2").join("keep.txt"), b"keep").expect("a file");
    std::fs::write(cache.join("derived.bin"), b"derived").expect("a file");
    /* Something in the profile that must survive both jobs. */
    std::fs::write(paths.config_dir().join("keep.txt"), b"mine").expect("a file");

    let app = crate::router(state.clone());

    /* The status says where the cache is and what is in it. */
    let response = app
        .clone()
        .oneshot(
            axum::http::Request::get("/api/cache")
                .body(axum::body::Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(response.status(), 200);
    let body = axum::body::to_bytes(response.into_body(), 64 * 1024)
        .await
        .unwrap();
    let answer: serde_json::Value = serde_json::from_slice(&body).unwrap();
    assert_eq!(answer["separate"], true);
    assert_eq!(answer["path"].as_str().unwrap(), cache.to_string_lossy());
    let names: Vec<&str> = answer["entries"]
        .as_array()
        .unwrap()
        .iter()
        .map(|item| item["name"].as_str().unwrap())
        .collect();
    assert!(names.contains(&"derived.bin"));
    assert!(names.contains(&"webview2"));

    /* A repair removes the derived file and leaves the window's folder. */
    let response = app
        .clone()
        .oneshot(
            axum::http::Request::post("/api/cache/repair")
                .header("content-type", "application/json")
                .body(axum::body::Body::from("{}"))
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(response.status(), 202);
    let answer = wait_for_the_cache_job(app.clone()).await;
    assert_eq!(answer["job"]["phase"], "done");
    assert!(!cache.join("derived.bin").exists());
    assert!(cache.join("webview2").join("keep.txt").is_file());
    assert!(paths.config_dir().join("keep.txt").is_file());

    /* A reset schedules the window's own folder for the next start. */
    let response = app
        .clone()
        .oneshot(
            axum::http::Request::post("/api/cache/reset")
                .header("content-type", "application/json")
                .body(axum::body::Body::from("{}"))
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(response.status(), 202);
    let answer = wait_for_the_cache_job(app.clone()).await;
    assert_eq!(answer["job"]["phase"], "done");
    assert!(paths
        .config_dir()
        .join(crate::cache_api::RESET_MARKER)
        .is_file());
    assert!(paths.config_dir().join("keep.txt").is_file());
}

/// A second job is refused while the first one is running.
#[tokio::test]
async fn a_second_cache_job_is_refused_while_one_is_running() {
    let _guard = xeloxy_security::test_support::vault_guard();
    let dir = tempfile::tempdir().expect("a temporary directory");
    let paths = test_paths(dir.path());
    let vault = test_vault(dir.path());
    let state = Arc::new(
        AppState::bootstrap_with_vault(paths.clone(), vault)
            .await
            .expect("the state is built"),
    );

    let app = crate::router(state.clone());
    let response = app
        .clone()
        .oneshot(
            axum::http::Request::post("/api/cache/repair")
                .header("content-type", "application/json")
                .body(axum::body::Body::from("{}"))
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(response.status(), 202);

    /* The job may already be finished, so the second one is only refused
    while the first is still running. */
    let second = app
        .clone()
        .oneshot(
            axum::http::Request::post("/api/cache/reset")
                .header("content-type", "application/json")
                .body(axum::body::Body::from("{}"))
                .unwrap(),
        )
        .await
        .unwrap();
    let status = second.status();
    assert!(status == 202 || status == 409, "the status was {status}");
    wait_for_the_cache_job(app).await;
}

/// A model shortcut is saved, comes back, and a broken one is refused.
#[tokio::test]
async fn a_model_shortcut_is_saved_and_comes_back() {
    let _guard = xeloxy_security::test_support::vault_guard();
    let dir = tempfile::tempdir().expect("a temporary directory");
    let paths = test_paths(dir.path());
    let vault = test_vault(dir.path());
    let state = Arc::new(
        AppState::bootstrap_with_vault(paths.clone(), vault)
            .await
            .expect("the state is built"),
    );

    let app = crate::router(state.clone());

    /* The shortcut is saved. */
    let response = app
        .clone()
        .oneshot(
            axum::http::Request::post("/api/settings")
                .header("content-type", "application/json")
                .body(axum::body::Body::from(
                    r#"{"model_shortcuts":{"nvidia-nim/nemotron":"ctrl+1"}}"#,
                ))
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(response.status(), 200);

    /* It comes back when the settings are read. */
    let response = app
        .clone()
        .oneshot(
            axum::http::Request::get("/api/settings")
                .body(axum::body::Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(response.status(), 200);
    let body = axum::body::to_bytes(response.into_body(), 64 * 1024)
        .await
        .unwrap();
    let answer: serde_json::Value = serde_json::from_slice(&body).unwrap();
    assert_eq!(
        answer["settings"]["model_shortcuts"]["nvidia-nim/nemotron"],
        "ctrl+1"
    );

    /* A key the app does not know is refused, and the stored shortcut is
    left as it was. */
    let response = app
        .clone()
        .oneshot(
            axum::http::Request::post("/api/settings")
                .header("content-type", "application/json")
                .body(axum::body::Body::from(
                    r#"{"model_shortcuts":{"nvidia-nim/nemotron":"ctrl+0"}}"#,
                ))
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(response.status(), 400);

    let response = app
        .clone()
        .oneshot(
            axum::http::Request::get("/api/settings")
                .body(axum::body::Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    let body = axum::body::to_bytes(response.into_body(), 64 * 1024)
        .await
        .unwrap();
    let answer: serde_json::Value = serde_json::from_slice(&body).unwrap();
    assert_eq!(
        answer["settings"]["model_shortcuts"]["nvidia-nim/nemotron"],
        "ctrl+1"
    );
}

/// The profiles beside the active one are listed, and the active one is
/// marked as the one in use.
#[tokio::test]
async fn the_profiles_beside_the_active_one_are_listed() {
    let dir = tempfile::tempdir().expect("a temporary directory");
    let paths = test_paths(dir.path());
    let vault = test_vault(dir.path());
    let state = Arc::new(
        AppState::bootstrap_with_vault(paths.clone(), vault)
            .await
            .expect("the state is built"),
    );

    /* A second profile sits beside the one in use. */
    let other = dir.path().join("other");
    std::fs::create_dir_all(other.join("config")).expect("the folder is made");
    std::fs::write(
        other.join("config").join("profile.json"),
        r#"{"name":"Other"}"#,
    )
    .expect("the record is written");

    let app = crate::router(state.clone());
    let response = app
        .oneshot(
            axum::http::Request::get("/api/profiles")
                .body(axum::body::Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(response.status(), 200);
    let body = axum::body::to_bytes(response.into_body(), 64 * 1024)
        .await
        .unwrap();
    let answer: serde_json::Value = serde_json::from_slice(&body).unwrap();
    let profiles = answer["profiles"]
        .as_array()
        .expect("the profiles are listed");
    assert_eq!(profiles.len(), 2, "both profiles are listed");
    assert!(
        profiles
            .iter()
            .any(|profile| profile["name"] == "Other" && profile["active"] == false),
        "the other profile is listed and is not the one in use"
    );
    assert!(
        profiles.iter().any(|profile| profile["active"] == true),
        "the profile in use is marked"
    );
}

/// A locked profile refuses the API until the password is given.
#[tokio::test]
async fn a_locked_profile_refuses_the_api_until_the_password_is_given() {
    let _guard = xeloxy_security::test_support::vault_guard();
    let dir = tempfile::tempdir().expect("a temporary directory");
    let paths = test_paths(dir.path());
    let vault = test_vault(dir.path());
    let state = Arc::new(
        AppState::bootstrap_with_vault(paths.clone(), vault)
            .await
            .expect("the state is built"),
    );
    let app = crate::router(state.clone());

    /* A password is set. */
    let response = app
        .clone()
        .oneshot(
            axum::http::Request::post("/api/profile/password/set")
                .header("content-type", "application/json")
                .body(axum::body::Body::from(r#"{"password":"a-local-password"}"#))
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(response.status(), 200);

    /* The profile is locked. */
    let response = app
        .clone()
        .oneshot(
            axum::http::Request::post("/api/profile/lock")
                .body(axum::body::Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(response.status(), 200);

    /* The API stops answering. */
    let response = app
        .clone()
        .oneshot(
            axum::http::Request::get("/api/status")
                .body(axum::body::Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(response.status(), 423, "the API is locked");

    /* The gate itself still answers, so the person can get in. */
    let response = app
        .clone()
        .oneshot(
            axum::http::Request::get("/api/profile")
                .body(axum::body::Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(response.status(), 200);

    /* The wrong password does not open it. */
    let response = app
        .clone()
        .oneshot(
            axum::http::Request::post("/api/profile/signin")
                .header("content-type", "application/json")
                .body(axum::body::Body::from(r#"{"password":"wrong"}"#))
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(response.status(), 401);

    /* The right one does. */
    let response = app
        .clone()
        .oneshot(
            axum::http::Request::post("/api/profile/signin")
                .header("content-type", "application/json")
                .body(axum::body::Body::from(r#"{"password":"a-local-password"}"#))
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(response.status(), 200);

    let response = app
        .clone()
        .oneshot(
            axum::http::Request::get("/api/status")
                .body(axum::body::Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(response.status(), 200, "the API answers again");
}

/// A profile with no password cannot be locked, because there would be no
/// way back in.
#[tokio::test]
async fn a_profile_with_no_password_cannot_be_locked() {
    let dir = tempfile::tempdir().expect("a temporary directory");
    let paths = test_paths(dir.path());
    let vault = test_vault(dir.path());
    let state = Arc::new(
        AppState::bootstrap_with_vault(paths.clone(), vault)
            .await
            .expect("the state is built"),
    );
    let app = crate::router(state.clone());

    let response = app
        .oneshot(
            axum::http::Request::post("/api/profile/lock")
                .body(axum::body::Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(response.status(), 400);
    assert!(!state.is_locked(), "the profile stayed open");
}

/// A password left by another profile must not lock a fresh one. The vault
/// entry is machine-wide, so a new profile would otherwise open straight
/// onto a gate with no way through it.
#[tokio::test]
async fn a_fresh_profile_does_not_inherit_another_profiles_lock() {
    let dir = tempfile::tempdir().expect("a temporary directory");
    let paths = test_paths(dir.path());
    let vault = test_vault(dir.path());

    // A password from an earlier profile is still in the machine-wide vault.
    vault
        .store(
            crate::profile_api::PASSWORD_ENTRY,
            "a-local-password",
            CredentialKind::Generic,
        )
        .expect("the credential is stored");

    // No profile.json exists yet: this is a fresh install.
    let state = AppState::bootstrap_with_vault(paths, vault)
        .await
        .expect("the state is built");
    assert!(
        !state.is_locked(),
        "a profile that has not been set up must open"
    );
}

/// The profile is written to a file that can be opened anywhere.
#[tokio::test]
async fn the_profile_is_exported_to_a_file() {
    let dir = tempfile::tempdir().expect("a temporary directory");
    let paths = test_paths(dir.path());
    let vault = test_vault(dir.path());
    let state = Arc::new(
        AppState::bootstrap_with_vault(paths.clone(), vault)
            .await
            .expect("the state is built"),
    );
    std::fs::write(
        paths.config_dir().join("profile.json"),
        r#"{"name":"Sajjad"}"#,
    )
    .expect("the record is written");

    let app = crate::router(state.clone());
    let response = app
        .oneshot(
            axum::http::Request::post("/api/profile/export")
                .body(axum::body::Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(response.status(), 200);
    let body = axum::body::to_bytes(response.into_body(), 64 * 1024)
        .await
        .unwrap();
    let answer: serde_json::Value = serde_json::from_slice(&body).unwrap();
    let written = answer["export"]["path"]
        .as_str()
        .expect("the path is given")
        .to_string();
    assert!(
        std::path::Path::new(&written).is_file(),
        "the export was written to {written}"
    );
    assert!(written.ends_with(".zip"), "the export is a ZIP file");
}

/// A removal is left for the next start, and the name has to be typed back.
#[tokio::test]
async fn a_removal_is_left_for_the_next_start() {
    let dir = tempfile::tempdir().expect("a temporary directory");
    let paths = test_paths(dir.path());
    let vault = test_vault(dir.path());
    let state = Arc::new(
        AppState::bootstrap_with_vault(paths.clone(), vault)
            .await
            .expect("the state is built"),
    );
    std::fs::write(
        paths.config_dir().join("profile.json"),
        r#"{"name":"Sajjad"}"#,
    )
    .expect("the record is written");

    let app = crate::router(state.clone());

    /* The wrong name does nothing. */
    let response = app
        .clone()
        .oneshot(
            axum::http::Request::post("/api/profile/delete")
                .header("content-type", "application/json")
                .body(axum::body::Body::from(r#"{"confirm":"something else"}"#))
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(response.status(), 400);
    assert!(
        !crate::profile_data::delete_marker_path(&paths).is_file(),
        "nothing was left behind"
    );

    /* The right name leaves the marker. */
    let response = app
        .clone()
        .oneshot(
            axum::http::Request::post("/api/profile/delete")
                .header("content-type", "application/json")
                .body(axum::body::Body::from(r#"{"confirm":"Sajjad"}"#))
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(response.status(), 200);
    assert!(
        crate::profile_data::delete_marker_path(&paths).is_file(),
        "the removal was left for the next start"
    );
}

/// A new profile is made beside the one in use.
#[tokio::test]
async fn a_new_profile_is_made_beside_the_active_one() {
    let dir = tempfile::tempdir().expect("a temporary directory");
    let paths = test_paths(dir.path());
    let vault = test_vault(dir.path());
    let state = Arc::new(
        AppState::bootstrap_with_vault(paths.clone(), vault)
            .await
            .expect("the state is built"),
    );

    let app = crate::router(state.clone());
    let response = app
        .oneshot(
            axum::http::Request::post("/api/profiles/create")
                .header("content-type", "application/json")
                .body(axum::body::Body::from(r#"{"name":"Work"}"#))
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(response.status(), 201);
    let body = axum::body::to_bytes(response.into_body(), 64 * 1024)
        .await
        .unwrap();
    let answer: serde_json::Value = serde_json::from_slice(&body).unwrap();
    let made = answer["profile"]["path"]
        .as_str()
        .expect("the path is given")
        .to_string();
    assert!(
        std::path::Path::new(&made)
            .join("config")
            .join("profile.json")
            .is_file(),
        "the new profile has its record"
    );
}

/// The name of a profile may be changed without losing the date it was
/// made on.
#[tokio::test]
async fn a_renamed_profile_keeps_the_date_it_was_made_on() {
    let dir = tempfile::tempdir().expect("a temporary directory");
    let paths = test_paths(dir.path());
    let vault = test_vault(dir.path());
    let state = Arc::new(
        AppState::bootstrap_with_vault(paths.clone(), vault)
            .await
            .expect("the state is built"),
    );

    let app = crate::router(state.clone());
    let response = app
        .clone()
        .oneshot(
            axum::http::Request::post("/api/profile")
                .header("content-type", "application/json")
                .body(axum::body::Body::from(r#"{"name":"Sajjad"}"#))
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(response.status(), 200);
    let body = axum::body::to_bytes(response.into_body(), 64 * 1024)
        .await
        .unwrap();
    let answer: serde_json::Value = serde_json::from_slice(&body).unwrap();
    let made = answer["profile"]["created_at"]
        .as_str()
        .expect("the date is given")
        .to_string();

    let response = app
        .clone()
        .oneshot(
            axum::http::Request::post("/api/profile")
                .header("content-type", "application/json")
                .body(axum::body::Body::from(r#"{"name":"Sajjad Rabby"}"#))
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(response.status(), 200);
    let body = axum::body::to_bytes(response.into_body(), 64 * 1024)
        .await
        .unwrap();
    let answer: serde_json::Value = serde_json::from_slice(&body).unwrap();
    assert_eq!(
        answer["profile"]["created_at"].as_str(),
        Some(made.as_str()),
        "the date the profile was made on did not change"
    );
}

#[tokio::test]
async fn the_updates_screen_reports_the_real_versions_and_the_saved_mode() {
    let dir = tempfile::tempdir().expect("a temporary directory");
    let paths = test_paths(dir.path());
    let vault = test_vault(dir.path());
    let state = Arc::new(
        AppState::bootstrap_with_vault(paths.clone(), vault)
            .await
            .expect("the state is built"),
    );

    let app = crate::router(state.clone());
    let response = app
        .clone()
        .oneshot(
            axum::http::Request::get("/api/engines")
                .body(axum::body::Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(response.status(), 200);
    let body = axum::body::to_bytes(response.into_body(), 64 * 1024)
        .await
        .unwrap();
    let answer: serde_json::Value = serde_json::from_slice(&body).unwrap();

    /* The app's own version is the one the build carries, not a string
    the screen made up. */
    assert_eq!(
        answer["app_version"].as_str(),
        Some(xeloxy_core::VERSION),
        "the screen reports the version the build carries"
    );

    /* The mode starts off, and off means no request is allowed. */
    assert_eq!(answer["update"]["mode"].as_str(), Some("off"));
    assert_eq!(answer["update"]["may_check"].as_bool(), Some(false));

    /* The mode is changed through the route and the screen reads it back. */
    let response = app
        .clone()
        .oneshot(
            axum::http::Request::post("/api/engines/update-mode")
                .header("content-type", "application/json")
                .body(axum::body::Body::from(r#"{"mode":"notify"}"#))
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(response.status(), 200);

    let response = app
        .oneshot(
            axum::http::Request::get("/api/engines")
                .body(axum::body::Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    let body = axum::body::to_bytes(response.into_body(), 64 * 1024)
        .await
        .unwrap();
    let answer: serde_json::Value = serde_json::from_slice(&body).unwrap();
    assert_eq!(answer["update"]["mode"].as_str(), Some("notify"));
    assert_eq!(answer["update"]["may_check"].as_bool(), Some(true));
}

/// The state of a throwaway profile, for the tests that need a server.
async fn test_state(dir: &std::path::Path) -> Arc<AppState> {
    Arc::new(
        AppState::bootstrap_with_vault(test_paths(dir), test_vault(dir))
            .await
            .expect("the state starts"),
    )
}

/// A page on another site must not be able to drive the app's own API.
///
/// The socket is on this machine, so the only thing that keeps a page
/// elsewhere out is the check on the headers the browser sends.
#[tokio::test]
async fn a_foreign_origin_is_refused() {
    let dir = tempfile::tempdir().expect("a temporary directory");
    let app = crate::router(test_state(dir.path()).await);

    let response = app
        .oneshot(
            axum::http::Request::get("/api/status")
                .header("host", "127.0.0.1:61619")
                .header("origin", "http://evil.example")
                .body(axum::body::Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(response.status(), 403, "a foreign origin is refused");
}

/// A host that only starts with the loopback address is not the app.
///
/// `127.0.0.1.attacker.example` starts with `127.0.0.1`, so a check that
/// only looked at the beginning of the name would let it through.
#[tokio::test]
async fn a_host_that_looks_like_loopback_is_refused() {
    let dir = tempfile::tempdir().expect("a temporary directory");
    let app = crate::router(test_state(dir.path()).await);

    let response = app
        .oneshot(
            axum::http::Request::get("/api/status")
                .header("host", "127.0.0.1.attacker.example")
                .body(axum::body::Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(response.status(), 403, "the lookalike host is refused");
}

/// An origin on the same host but a different port is a different place.
#[tokio::test]
async fn an_origin_on_another_port_is_refused() {
    let dir = tempfile::tempdir().expect("a temporary directory");
    let app = crate::router(test_state(dir.path()).await);

    let response = app
        .oneshot(
            axum::http::Request::get("/api/status")
                .header("host", "127.0.0.1:61619")
                .header("origin", "http://127.0.0.1:61620")
                .body(axum::body::Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(response.status(), 403, "the other port is refused");
}

/// The app's own origin is let through.
#[tokio::test]
async fn the_app_own_origin_is_allowed() {
    let dir = tempfile::tempdir().expect("a temporary directory");
    let app = crate::router(test_state(dir.path()).await);

    let response = app
        .oneshot(
            axum::http::Request::get("/api/status")
                .header("host", "127.0.0.1:61619")
                .header("origin", "http://127.0.0.1:61619")
                .body(axum::body::Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(response.status(), 200, "the app's own origin is allowed");
}

/// Every response carries the security headers.
#[tokio::test]
async fn the_security_headers_are_on_the_page() {
    let dir = tempfile::tempdir().expect("a temporary directory");
    let app = crate::router(test_state(dir.path()).await);

    let response = app
        .oneshot(
            axum::http::Request::get("/")
                .body(axum::body::Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(response.status(), 200);

    let policy = response
        .headers()
        .get("content-security-policy")
        .expect("the page carries a policy")
        .to_str()
        .expect("the policy is text");
    assert!(
        policy.contains("script-src 'self'"),
        "scripts come from this app and nowhere else: {policy}"
    );
    assert!(
        !policy.contains("script-src 'self' 'unsafe-inline'"),
        "no inline script is allowed: {policy}"
    );
    assert!(
        policy.contains("object-src 'none'"),
        "no plugin can be loaded: {policy}"
    );

    assert_eq!(
        response
            .headers()
            .get("x-content-type-options")
            .and_then(|value| value.to_str().ok()),
        Some("nosniff"),
        "the browser is told not to guess the type"
    );
}

/// The page carries no inline script.
///
/// The policy does not allow inline script, so a page that had one would
/// be broken by its own policy.
#[test]
fn the_page_carries_no_inline_script() {
    for line in crate::INDEX_HTML.lines() {
        let trimmed = line.trim();
        if trimmed.starts_with("<script") {
            assert!(
                trimmed.contains("src="),
                "every script on the page is loaded from a file: {trimmed}"
            );
        }
    }
}

/// A path the app does not have is not found.
///
/// Every asset is served from the binary, so there is no folder on disk
/// for a request to fall back to.
#[tokio::test]
async fn a_path_the_app_does_not_have_is_not_found() {
    let dir = tempfile::tempdir().expect("a temporary directory");
    let app = crate::router(test_state(dir.path()).await);

    let response = app
        .oneshot(
            axum::http::Request::get("/not-a-path-the-app-has")
                .body(axum::body::Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(response.status(), 404);
}

/// A name cannot add a key of its own to the frontmatter.
///
/// The frontmatter is what says what a skill is and what it may do, so a
/// name that carries a newline must not be able to write a second key.
#[tokio::test]
async fn a_skill_name_cannot_add_a_frontmatter_key() {
    let dir = tempfile::tempdir().expect("a temporary directory");
    let paths = test_paths(dir.path());
    let state = Arc::new(
        AppState::bootstrap_with_vault(paths.clone(), test_vault(dir.path()))
            .await
            .expect("the state is built"),
    );

    let app = crate::router(state.clone());
    let response = app
        .oneshot(
            axum::http::Request::post("/api/skills/create")
                .header("content-type", "application/json")
                .body(axum::body::Body::from(
                    r#"{"name":"good\nreview: pending\npermissions:\n  - shell","description":"d","instructions":"i"}"#,
                ))
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(response.status(), 201);

    /* The profile also holds the bundled skills, so the one that was just
    written is found by its name rather than by its place in the list. */
    let mut written = None;
    for entry in std::fs::read_dir(paths.skills_dir()).expect("the skills folder") {
        let file = entry.expect("an entry").path().join("SKILL.md");
        if !file.is_file() {
            continue;
        }
        let text = std::fs::read_to_string(&file).expect("the skill file");
        if xeloxy_mcp::frontmatter_scalar(&text, "name")
            .is_some_and(|name| name.starts_with("good"))
        {
            written = Some(text);
            break;
        }
    }
    let text = written.expect("the skill was written");

    assert_eq!(
        xeloxy_mcp::frontmatter_scalar(&text, "name").as_deref(),
        Some(r"good\nreview: pending\npermissions:\n  - shell"),
        "the name is kept as one value"
    );
    let manifest = xeloxy_mcp::skills::parse_skill_permissions(&text);
    assert!(
        manifest.reviewed,
        "the name did not write a review marker of its own"
    );
    assert!(
        manifest.declared.is_empty(),
        "the name did not write a permission of its own"
    );
}

/// A skill that has not been reviewed is not used until the person says so.
///
/// The screen has to be able to tell the difference, so the list says which
/// skills still need the person's answer.
#[tokio::test]
async fn a_skill_that_needs_review_is_not_active_until_it_is_approved() {
    let dir = tempfile::tempdir().expect("a temporary directory");
    let paths = test_paths(dir.path());
    let state = Arc::new(
        AppState::bootstrap_with_vault(paths.clone(), test_vault(dir.path()))
            .await
            .expect("the state is built"),
    );

    let skill = paths.skills_dir().join("generated");
    std::fs::create_dir_all(&skill).expect("the skill folder");
    std::fs::write(
        skill.join("SKILL.md"),
        "---\nname: generated\nreview: pending\npermissions:\n  - shell\n---\nDo the thing.",
    )
    .expect("the skill file");

    let app = crate::router(state.clone());
    let response = app
        .clone()
        .oneshot(
            axum::http::Request::get("/api/skills")
                .body(axum::body::Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(response.status(), 200);
    let body = axum::body::to_bytes(response.into_body(), 64 * 1024)
        .await
        .unwrap();
    let answer: serde_json::Value = serde_json::from_slice(&body).unwrap();
    let listed = answer["skills"]
        .as_array()
        .expect("the skills are a list")
        .iter()
        .find(|skill| skill["name"] == "generated")
        .expect("the skill is listed");
    assert_eq!(listed["reviewed"].as_bool(), Some(false));
    assert_eq!(listed["active"].as_bool(), Some(false));

    /* The person approves it, and the approval is kept. */
    let response = app
        .clone()
        .oneshot(
            axum::http::Request::post("/api/skills/state")
                .header("content-type", "application/json")
                .body(axum::body::Body::from(
                    r#"{"name":"generated","reviewed":true}"#,
                ))
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(response.status(), 200);

    let response = app
        .clone()
        .oneshot(
            axum::http::Request::get("/api/skills")
                .body(axum::body::Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    let body = axum::body::to_bytes(response.into_body(), 64 * 1024)
        .await
        .unwrap();
    let answer: serde_json::Value = serde_json::from_slice(&body).unwrap();
    let listed = answer["skills"]
        .as_array()
        .expect("the skills are a list")
        .iter()
        .find(|skill| skill["name"] == "generated")
        .expect("the skill is listed");
    assert_eq!(listed["approved"].as_bool(), Some(true));
    assert_eq!(listed["active"].as_bool(), Some(true));

    /* The approval is still there after a restart. */
    let saved = crate::skill_state::SkillState::load(&crate::skill_state::state_path(&paths))
        .expect("the state loads");
    assert!(saved.skills["generated"].reviewed);
}

/// A local MCP server is a program on this computer.
///
/// It is not added until the person has been shown the exact command and
/// has said yes. The answer names the command, so the sheet can show the
/// person what is about to run.
#[tokio::test]
async fn a_local_mcp_server_is_refused_until_the_command_is_confirmed() {
    let dir = tempfile::tempdir().expect("a temporary directory");
    let app = crate::router(test_state(dir.path()).await);

    let response = app
        .clone()
        .oneshot(
            axum::http::Request::post("/api/mcp/servers")
                .header("content-type", "application/json")
                .body(axum::body::Body::from(
                    r#"{"name":"local","transport":"stdio","command":"npx","args":["-y","server-filesystem"]}"#,
                ))
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(response.status(), 400, "the command has to be confirmed");
    let body = axum::body::to_bytes(response.into_body(), 64 * 1024)
        .await
        .unwrap();
    let answer: serde_json::Value = serde_json::from_slice(&body).unwrap();
    assert_eq!(answer["needs_confirmation"].as_bool(), Some(true));
    assert_eq!(answer["command"].as_str(), Some("npx"));
    assert_eq!(
        answer["args"].as_array().map(|args| args.len()),
        Some(2),
        "the arguments are named as well"
    );

    /* Nothing was added. */
    let response = app
        .clone()
        .oneshot(
            axum::http::Request::get("/api/mcp/servers")
                .body(axum::body::Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    let body = axum::body::to_bytes(response.into_body(), 64 * 1024)
        .await
        .unwrap();
    let answer: serde_json::Value = serde_json::from_slice(&body).unwrap();
    assert!(
        answer["servers"]
            .as_array()
            .expect("the servers are a list")
            .is_empty(),
        "the server was not added"
    );
}

/// Once the person agrees, the server is added and holds the shell
/// permission, because it runs a program.
#[tokio::test]
async fn a_confirmed_local_mcp_server_holds_the_shell_permission() {
    let dir = tempfile::tempdir().expect("a temporary directory");
    let app = crate::router(test_state(dir.path()).await);

    let response = app
        .clone()
        .oneshot(
            axum::http::Request::post("/api/mcp/servers")
                .header("content-type", "application/json")
                .body(axum::body::Body::from(
                    r#"{"name":"local","transport":"stdio","command":"npx","args":["-y","server-filesystem"],"confirm_command":true}"#,
                ))
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(response.status(), 201);
    let body = axum::body::to_bytes(response.into_body(), 64 * 1024)
        .await
        .unwrap();
    let answer: serde_json::Value = serde_json::from_slice(&body).unwrap();
    let id = answer["id"]
        .as_str()
        .expect("the server has an id")
        .to_string();

    let response = app
        .clone()
        .oneshot(
            axum::http::Request::get("/api/mcp/servers")
                .body(axum::body::Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    let body = axum::body::to_bytes(response.into_body(), 64 * 1024)
        .await
        .unwrap();
    let answer: serde_json::Value = serde_json::from_slice(&body).unwrap();
    let listed = answer["servers"]
        .as_array()
        .expect("the servers are a list")
        .iter()
        .find(|server| server["id"] == id)
        .expect("the server is listed");
    assert!(
        listed["permissions"]
            .as_array()
            .expect("the permissions are a list")
            .iter()
            .any(|permission| permission == "shell"),
        "a local server holds the shell permission: {listed}"
    );
}

/// The command a local server runs is written to the audit log.
///
/// The log is the record of what this machine was asked to run.
#[tokio::test]
async fn a_local_mcp_server_is_audited_with_its_command() {
    let dir = tempfile::tempdir().expect("a temporary directory");
    let paths = test_paths(dir.path());
    let state = Arc::new(
        AppState::bootstrap_with_vault(paths.clone(), test_vault(dir.path()))
            .await
            .expect("the state is built"),
    );
    let app = crate::router(state.clone());

    let response = app
        .oneshot(
            axum::http::Request::post("/api/mcp/servers")
                .header("content-type", "application/json")
                .body(axum::body::Body::from(
                    r#"{"name":"local","transport":"stdio","command":"npx","args":["-y","server-filesystem"],"confirm_command":true}"#,
                ))
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(response.status(), 201);

    let log = std::fs::read_to_string(paths.config_dir().join("audit.jsonl"))
        .expect("the audit log is there");
    let entry = log
        .lines()
        .filter(|line| line.contains("npx"))
        .find(|line| line.contains("command"))
        .expect("the command is in the audit log");
    assert!(
        entry.contains("server-filesystem"),
        "the entry names the command"
    );
}

/// Removing a server takes its secrets with it.
///
/// A token left in the vault would still work for whoever holds it.
#[tokio::test]
async fn removing_an_mcp_server_takes_its_secrets_with_it() {
    let dir = tempfile::tempdir().expect("a temporary directory");
    let paths = test_paths(dir.path());
    let state = Arc::new(
        AppState::bootstrap_with_vault(paths.clone(), test_vault(dir.path()))
            .await
            .expect("the state is built"),
    );

    /* A server with a token in the vault. */
    let registry = state.mcp.registry();
    let mut registry = registry;
    registry.add(xeloxy_mcp::registry::McpServerConfig {
        id: "vault-server".to_string(),
        name: "Vault server".to_string(),
        transport: xeloxy_mcp::transport::TransportKind::Http {
            url: "https://mcp.example.com/v1".to_string(),
        },
        enabled: false,
        permissions: Vec::new(),
        network: xeloxy_mcp::permissions::NetworkPolicy::AllowList {
            origins: vec!["mcp.example.com".to_string()],
        },
        origin: xeloxy_mcp::registry::McpOrigin::UserConfigured,
        reviewed: true,
        read_only_tools: Vec::new(),
    });
    state.mcp.set_registry(registry);

    let name = crate::mcp_api::token_name("vault-server");
    state
        .vault
        .store(
            &name,
            "a-secret-token",
            xeloxy_security::CredentialKind::OAuthToken,
        )
        .expect("the token is stored");
    assert!(state.vault.load(&name).is_ok(), "the token is there");

    let app = crate::router(state.clone());
    let response = app
        .oneshot(
            axum::http::Request::post("/api/mcp/servers/remove")
                .header("content-type", "application/json")
                .body(axum::body::Body::from(r#"{"id":"vault-server"}"#))
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(response.status(), 200);
    assert!(
        state.vault.load(&name).is_err(),
        "the token went with the server"
    );
}

/// A Slack code that comes with the wrong proof is refused.
///
/// The proof key is what ties the code to a sign-in this app started.
#[tokio::test]
async fn a_slack_callback_without_the_right_proof_is_refused() {
    let dir = tempfile::tempdir().expect("a temporary directory");
    let app = crate::router(test_state(dir.path()).await);

    /* There is no sign-in waiting, so the code belongs to nobody. */
    let response = app
        .clone()
        .oneshot(
            axum::http::Request::post("/api/connectors/slack/callback")
                .header("content-type", "application/json")
                .body(axum::body::Body::from(
                    r#"{"code":"a-code","state":"a-state"}"#,
                ))
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(response.status(), 400);
    let body = axum::body::to_bytes(response.into_body(), 64 * 1024)
        .await
        .unwrap();
    let answer: serde_json::Value = serde_json::from_slice(&body).unwrap();
    assert!(
        answer["error"]
            .as_str()
            .expect("there is a reason")
            .contains("no Slack sign-in"),
        "the reason names the missing sign-in: {answer}"
    );
}

/// A switch is off unless it is deliberately turned on.
///
/// An unset switch, an empty value and the value "0" are all off, so a
/// variable that is present but empty does not turn a build into a
/// development build by accident.
#[test]
fn a_switch_is_off_unless_it_is_turned_on() {
    assert!(!crate::switch_on(None));
    assert!(!crate::switch_on(Some("")));
    assert!(!crate::switch_on(Some("0")));
    assert!(crate::switch_on(Some("1")));
    assert!(crate::switch_on(Some("yes")));
}

/// The status route tells the page whether the sample data may be loaded.
///
/// The visual comparison captures the release build against a baseline of
/// sample data, so the switch has to reach the page in a release build.
/// The development interface is a different switch and stays off there.
#[tokio::test]
async fn the_status_route_reports_the_fixtures_switch() {
    let dir = tempfile::tempdir().expect("a temporary directory");
    let app = crate::router(test_state(dir.path()).await);

    let response = app
        .oneshot(
            axum::http::Request::get("/api/status")
                .body(axum::body::Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(response.status(), 200);
    let body = axum::body::to_bytes(response.into_body(), 64 * 1024)
        .await
        .unwrap();
    let answer: serde_json::Value = serde_json::from_slice(&body).unwrap();
    assert_eq!(
        answer["fixtures"].as_bool(),
        Some(crate::switch_on(
            std::env::var("XELOXY_FIXTURES").ok().as_deref()
        )),
        "the status route reports the fixtures switch: {answer}"
    );
}
