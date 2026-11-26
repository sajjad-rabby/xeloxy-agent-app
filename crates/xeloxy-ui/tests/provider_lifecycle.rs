//! End-to-end checks for provider identity and connection lifecycle.
//!
//! The provider route is the boundary between the interface and the local
//! vault. These checks deliberately use the real router and credential vault
//! while keeping the OpenCode child process out of the test.

use std::collections::HashMap;
use std::ffi::OsString;
use std::sync::Arc;
use std::time::Duration;

use axum::body::Body;
use axum::http::{Method, Request, StatusCode};
use tower::ServiceExt;
use xeloxy_core::{AppConfig, XeloxyPaths};
use xeloxy_security::CredentialVault;
use xeloxy_ui::state::AppState;

fn test_paths(dir: &std::path::Path) -> XeloxyPaths {
    XeloxyPaths::new(dir.join("profile"))
}

fn test_vault(dir: &std::path::Path) -> CredentialVault {
    xeloxy_security::test_support::test_vault("ui", dir.join("vault-index"))
}

/// Removes provider credentials inherited from the process for one test.
///
/// The provider catalogue can mark a provider connected from an environment
/// variable. That would make the lifecycle test depend on the machine it
/// runs on, so every catalogue credential variable is removed and restored
/// when the guard is dropped. This affects only the test process.
struct ProviderEnvironmentGuard {
    original: HashMap<String, OsString>,
}

impl ProviderEnvironmentGuard {
    fn remove_catalogue_credentials() -> Self {
        let registry = xeloxy_router::ProviderRegistry::new();
        let mut original = HashMap::new();
        for provider in registry.catalog() {
            let Some(name) = provider.env_key.as_deref() else {
                continue;
            };
            let value = std::env::var_os(name);
            if value.is_some() {
                original.insert(name.to_string(), value.expect("the value was present"));
            }
            std::env::remove_var(name);
        }
        Self { original }
    }
}

impl Drop for ProviderEnvironmentGuard {
    fn drop(&mut self) {
        for (name, value) in self.original.drain() {
            std::env::set_var(name, value);
        }
    }
}

async fn start_state(
    dir: &std::path::Path,
    paths: &XeloxyPaths,
    vault: &CredentialVault,
) -> Arc<AppState> {
    paths.ensure().expect("the profile paths are ready");
    let mut config = AppConfig::load(paths).expect("the app config is readable");
    // A provider change asks the sidecar to restart. The test must not start
    // a real OpenCode process, so the supervisor is given a path that cannot
    // be an engine.
    config.engine_binary = Some(
        dir.join("opencode-engine-that-does-not-exist")
            .to_string_lossy()
            .into_owned(),
    );
    config.save(paths).expect("the app config is saved");
    Arc::new(
        AppState::bootstrap_with_vault(paths.clone(), vault.clone())
            .await
            .expect("the state starts"),
    )
}

async fn request(
    state: &Arc<AppState>,
    method: Method,
    path: &str,
    body: Option<serde_json::Value>,
) -> axum::response::Response {
    let app = xeloxy_ui::router(state.clone());
    let mut builder = Request::builder().method(method).uri(path);
    let request = if let Some(body) = body {
        builder = builder.header("content-type", "application/json");
        builder
            .body(Body::from(body.to_string()))
            .expect("the request is valid")
    } else {
        builder.body(Body::empty()).expect("the request is valid")
    };
    app.oneshot(request).await.expect("the route answers")
}

async fn json_body(response: axum::response::Response) -> serde_json::Value {
    let bytes = axum::body::to_bytes(response.into_body(), 1024 * 1024)
        .await
        .expect("the response body is readable");
    serde_json::from_slice(&bytes).expect("the response body is JSON")
}

async fn wait_for_restart(state: &Arc<AppState>, previous: u32) {
    tokio::time::timeout(Duration::from_secs(2), async {
        loop {
            if state.engine.restart_request_count() > previous {
                break;
            }
            tokio::time::sleep(Duration::from_millis(10)).await;
        }
    })
    .await
    .expect("the sidecar restart was requested");
}

#[tokio::test]
async fn provider_routes_use_stable_ids_and_keep_one_credential_family_in_step() {
    let _vault_guard = xeloxy_security::test_support::vault_guard();
    let _environment = ProviderEnvironmentGuard::remove_catalogue_credentials();
    let dir = tempfile::tempdir().expect("a temporary directory");
    let paths = test_paths(dir.path());
    let vault = test_vault(dir.path());
    let state = start_state(dir.path(), &paths, &vault).await;

    // The catalogue exposes a stable id beside the friendly display name.
    let response = request(&state, Method::GET, "/api/providers", None).await;
    assert_eq!(response.status(), StatusCode::OK);
    let body = json_body(response).await;
    let providers = body["providers"].as_array().expect("the provider list");
    let nvidia = providers
        .iter()
        .find(|provider| provider["definition"]["id"] == "nvidia-nim")
        .expect("NVIDIA NIM is in the catalogue");
    assert_eq!(nvidia["definition"]["name"], "NVIDIA NIM");

    // A display name is not an id. It is refused before a credential is
    // stored, and an unknown disconnect is refused just as loudly.
    let response = request(
        &state,
        Method::POST,
        "/api/providers/connect",
        Some(serde_json::json!({
            "id": "NVIDIA NIM",
            "key": "must-not-be-stored"
        })),
    )
    .await;
    assert_eq!(response.status(), StatusCode::NOT_FOUND);
    let error = json_body(response).await;
    assert_eq!(error["ok"], false);
    assert!(error["error"]
        .as_str()
        .unwrap_or_default()
        .contains("unknown"));
    assert!(
        vault.load("provider/NVIDIA_API_KEY").is_err(),
        "an unknown provider cannot leave a credential behind"
    );

    let response = request(
        &state,
        Method::POST,
        "/api/providers/disconnect",
        Some(serde_json::json!({ "id": "not-a-provider" })),
    )
    .await;
    assert_eq!(response.status(), StatusCode::NOT_FOUND);

    // NVIDIA NIM and NVIDIA Riva share one vault entry. Connecting one
    // connects the whole credential family and gives the sidecar one
    // environment variable for each catalogue entry.
    let response = request(
        &state,
        Method::POST,
        "/api/providers/connect",
        Some(serde_json::json!({
            "id": "nvidia-nim",
            "key": "test-shared-nvidia-key"
        })),
    )
    .await;
    assert_eq!(response.status(), StatusCode::OK);
    let connected = json_body(response).await;
    let family = connected["connected_providers"]
        .as_array()
        .expect("the connected family");
    let family_ids = family
        .iter()
        .map(|provider| provider["definition"]["id"].as_str().unwrap_or_default())
        .collect::<Vec<_>>();
    assert!(family_ids.contains(&"nvidia-nim"));
    assert!(family_ids.contains(&"nvidia-riva"));

    {
        let router = state.router.read().await;
        assert!(router.registry().is_connected("nvidia-nim"));
        assert!(router.registry().is_connected("nvidia-riva"));
    }
    let environment_names = state.engine.provider_environment_names().await;
    assert!(environment_names.contains(&"XELOXY_PROVIDER_NVIDIA_NIM".to_string()));
    assert!(environment_names.contains(&"XELOXY_PROVIDER_NVIDIA_RIVA".to_string()));
    let probe = state
        .engine
        .configured_probe_model()
        .await
        .expect("the probe points at a connected model");
    assert_eq!(probe.0, "nvidia");

    let config_path = xeloxy_ui::engine_config::config_path(&paths);
    let config_text =
        std::fs::read_to_string(&config_path).expect("the sidecar config is readable");
    assert!(config_text.contains("XELOXY_PROVIDER_NVIDIA_NIM"));
    assert!(!config_text.contains("test-shared-nvidia-key"));
    let config: serde_json::Value = serde_json::from_str(&config_text).expect("the config is JSON");
    assert!(config["provider"]["nvidia"].is_object());

    let restart_count = state.engine.restart_request_count();
    wait_for_restart(&state, restart_count).await;

    // A new start restores both entries from the one stored credential.
    drop(state);
    let state = start_state(dir.path(), &paths, &vault).await;
    {
        let router = state.router.read().await;
        assert!(router.registry().is_connected("nvidia-nim"));
        assert!(router.registry().is_connected("nvidia-riva"));
    }

    // Disconnecting one member disconnects the family, removes the shared
    // vault entry, rewrites the sidecar configuration and clears the probe.
    let response = request(
        &state,
        Method::POST,
        "/api/providers/disconnect",
        Some(serde_json::json!({ "id": "nvidia-nim" })),
    )
    .await;
    assert_eq!(response.status(), StatusCode::OK);
    let disconnected = json_body(response).await;
    let disconnected_ids = disconnected["disconnected"]
        .as_array()
        .expect("the disconnected family")
        .iter()
        .filter_map(|id| id.as_str())
        .collect::<Vec<_>>();
    assert!(disconnected_ids.contains(&"nvidia-nim"));
    assert!(disconnected_ids.contains(&"nvidia-riva"));

    {
        let router = state.router.read().await;
        assert!(!router.registry().is_connected("nvidia-nim"));
        assert!(!router.registry().is_connected("nvidia-riva"));
    }
    let environment_names = state.engine.provider_environment_names().await;
    assert!(!environment_names.contains(&"XELOXY_PROVIDER_NVIDIA_NIM".to_string()));
    assert!(!environment_names.contains(&"XELOXY_PROVIDER_NVIDIA_RIVA".to_string()));
    assert!(state.engine.configured_probe_model().await.is_none());
    let config_text =
        std::fs::read_to_string(&config_path).expect("the sidecar config is readable");
    let config: serde_json::Value = serde_json::from_str(&config_text).expect("the config is JSON");
    assert!(
        config.get("provider").is_none(),
        "the disconnected provider is absent from the sidecar config"
    );
    assert!(vault.load("provider/NVIDIA_API_KEY").is_err());

    let restart_count = state.engine.restart_request_count();
    wait_for_restart(&state, restart_count).await;

    // The next start does not resurrect the removed credential.
    drop(state);
    let state = start_state(dir.path(), &paths, &vault).await;
    {
        let router = state.router.read().await;
        assert!(!router.registry().is_connected("nvidia-nim"));
        assert!(!router.registry().is_connected("nvidia-riva"));
    }

    // A credential owned by the process environment cannot truthfully be
    // disconnected from the profile, so the route says so instead of
    // reporting a success that the next start would undo.
    std::env::set_var("NVIDIA_API_KEY", "environment-owned-test-key");
    let response = request(
        &state,
        Method::POST,
        "/api/providers/disconnect",
        Some(serde_json::json!({ "id": "nvidia-nim" })),
    )
    .await;
    assert_eq!(response.status(), StatusCode::CONFLICT);
    let conflict = json_body(response).await;
    assert_eq!(conflict["ok"], false);
    assert!(conflict["error"]
        .as_str()
        .unwrap_or_default()
        .contains("NVIDIA_API_KEY"));
}
