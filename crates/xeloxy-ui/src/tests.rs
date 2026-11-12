//! Tests for the UI server's wiring.
//!
//! These tests cover the parts of the server that decide what the user sees:
//! which providers are connected, what the readiness ladder reports, and
//! where a conversation is stored.

use std::sync::Arc;

use xeloxy_core::XeloxyPaths;
use xeloxy_security::{CredentialKind, CredentialVault};

use crate::state::AppState;

/// A vault that writes to the real Windows credential manager under a name
/// only this test uses, so the user's own entries are never touched.
fn test_vault(dir: &std::path::Path) -> CredentialVault {
    let prefix = format!("XELOXY-test-{}/", uuid::Uuid::new_v4());
    CredentialVault::with_prefix_and_index_dir(prefix, dir.join("vault-index"))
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
