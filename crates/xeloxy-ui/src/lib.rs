//! XELOXY local UI server.
//!
//! Serves the holographic interface and a JSON API that exposes the provider
//! directory, the voice stack, the memory engine, the migration engine and
//! live telemetry over Server-Sent Events.

pub mod board_api;
pub mod connectors_api;
pub mod mcp_api;
pub mod state;
pub mod vision_api;
pub mod voice_api;

use std::net::SocketAddr;

use axum::extract::{Query, State};
use axum::http::{header, StatusCode};
use axum::response::{IntoResponse, Response};
use axum::routing::{get, post};
use axum::{Json, Router};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use tower_http::services::ServeDir;
use xeloxy_core::{AppEvent, RoutingMode, VoiceMode};
use xeloxy_engine::Readiness;

use crate::state::SharedState;

const INDEX_HTML: &str = include_str!("assets/index.html");
const APP_CSS: &str = include_str!("assets/styles.css");
const APP_JS: &str = include_str!("assets/app.js");
/// Three.js, vendored so the avatar never depends on a CDN.
const THREE_JS: &str = include_str!("assets/vendor/three.module.js");
/// The nano-cube avatar module.
const NANOCUBE_JS: &str = include_str!("assets/avatar/nanocube.js");
/// The portrait that drives the avatar's likeness.
const PORTRAIT_JPG: &[u8] = include_bytes!("assets/avatar/portrait.jpg");

/// Vendored Three.js addons (postprocessing), keyed by their path under
/// `assets/vendor/three/addons`. The avatar needs bloom; nothing here is
/// fetched from a CDN.
const THREE_ADDONS: &[(&str, &str)] = &[
    (
        "postprocessing/EffectComposer.js",
        include_str!("assets/vendor/three/addons/postprocessing/EffectComposer.js"),
    ),
    (
        "postprocessing/RenderPass.js",
        include_str!("assets/vendor/three/addons/postprocessing/RenderPass.js"),
    ),
    (
        "postprocessing/UnrealBloomPass.js",
        include_str!("assets/vendor/three/addons/postprocessing/UnrealBloomPass.js"),
    ),
    (
        "postprocessing/OutputPass.js",
        include_str!("assets/vendor/three/addons/postprocessing/OutputPass.js"),
    ),
    (
        "postprocessing/Pass.js",
        include_str!("assets/vendor/three/addons/postprocessing/Pass.js"),
    ),
    (
        "postprocessing/ShaderPass.js",
        include_str!("assets/vendor/three/addons/postprocessing/ShaderPass.js"),
    ),
    (
        "postprocessing/MaskPass.js",
        include_str!("assets/vendor/three/addons/postprocessing/MaskPass.js"),
    ),
    (
        "shaders/CopyShader.js",
        include_str!("assets/vendor/three/addons/shaders/CopyShader.js"),
    ),
    (
        "shaders/LuminosityHighPassShader.js",
        include_str!("assets/vendor/three/addons/shaders/LuminosityHighPassShader.js"),
    ),
    (
        "shaders/OutputShader.js",
        include_str!("assets/vendor/three/addons/shaders/OutputShader.js"),
    ),
];

/// Build the axum router.
pub fn router(state: SharedState) -> Router {
    Router::new()
        .route("/", get(index))
        .route("/assets/styles.css", get(styles))
        .route("/assets/app.js", get(script))
        .route("/assets/vendor/three.module.js", get(three_js))
        .route("/assets/avatar/nanocube.js", get(nanocube_js))
        .route("/assets/avatar/portrait.jpg", get(portrait_jpg))
        .route("/assets/vendor/three/addons/{*path}", get(three_addon))
        .route("/api/status", get(status))
        .route("/api/hal", get(hal))
        .route("/api/providers", get(providers))
        .route("/api/providers/connect", post(connect_provider))
        .route("/api/providers/disconnect", post(disconnect_provider))
        .route("/api/providers/discover", post(discover_local))
        .route("/api/voices", get(voices))
        .route("/api/voice/speak", post(voice_api::speak))
        .route("/api/voice/transcribe", post(voice_api::transcribe))
        .route("/api/vision/models", get(vision_api::models))
        .route("/api/vision/analyze", post(vision_api::analyze_images))
        .route("/api/vision/capture", get(vision_api::capture_status))
        .route("/api/vision/capture", post(vision_api::capture))
        .route("/api/connectors", get(connectors_api::list))
        .route("/api/mcp/servers", get(mcp_api::list))
        .route("/api/mcp/servers", post(mcp_api::add))
        .route("/api/mcp/servers/update", post(mcp_api::update))
        .route("/api/mcp/servers/remove", post(mcp_api::remove))
        .route("/api/mcp/permissions", get(mcp_api::permissions))
        .route("/api/board", get(board_api::board))
        .route("/api/board/cards", post(board_api::create_card))
        .route("/api/board/cards/update", post(board_api::update_card))
        .route("/api/board/cards/remove", post(board_api::remove_card))
        .route(
            "/api/board/cards/{id}/history",
            get(board_api::card_history),
        )
        .route("/api/board/columns", post(board_api::add_column))
        .route("/api/board/columns/remove", post(board_api::remove_column))
        .route(
            "/api/connectors/slack/scopes",
            get(connectors_api::slack_scopes),
        )
        .route(
            "/api/connectors/slack/configure",
            post(connectors_api::slack_configure),
        )
        .route(
            "/api/connectors/slack/authorize",
            post(connectors_api::slack_authorize),
        )
        .route(
            "/api/connectors/slack/callback",
            post(connectors_api::slack_callback),
        )
        .route(
            "/api/connectors/slack/disconnect",
            post(connectors_api::slack_disconnect),
        )
        .route(
            "/api/connectors/slack/channels",
            get(connectors_api::slack_channels),
        )
        .route(
            "/api/connectors/slack/message",
            post(connectors_api::slack_message),
        )
        .route("/api/memory", get(memory_search))
        .route("/api/memory/status", get(memory_status))
        .route("/api/memory/forget", post(memory_forget))
        .route("/api/memory/prune", post(memory_prune))
        .route("/api/memory/backup", post(memory_backup))
        .route("/api/memory/restore", post(memory_restore))
        .route("/api/memory/export", post(memory_export))
        .route("/api/memory/reindex", post(memory_reindex))
        .route("/api/skills", get(skills))
        .route("/api/migration/sources", get(migration_sources))
        .route("/api/migration/plan", post(migration_plan))
        .route("/api/migration/apply", post(migration_apply))
        .route("/api/chat", post(chat))
        .route("/api/usage", get(usage_summary))
        .route("/api/usage/budgets", post(usage_set_budget))
        .route("/api/usage/budgets/delete", post(usage_delete_budget))
        .route("/api/usage/reset", post(usage_reset))
        .route("/api/breakers", get(breaker_list))
        .route("/api/breakers/reset", post(breaker_reset))
        .route("/api/events", get(events))
        .fallback_service(ServeDir::new("assets"))
        .with_state(state)
}

/// Start the UI server on the configured port.
pub async fn serve(state: SharedState, port: u16) -> anyhow::Result<()> {
    let addr = SocketAddr::from(([127, 0, 0, 1], port));
    let listener = tokio::net::TcpListener::bind(addr).await?;
    serve_on(state, listener).await
}

/// Start the UI server on a listener the caller already bound.
///
/// The desktop shell uses this: it binds port zero, learns the port the
/// operating system handed out, and points the window at that address.
/// Nothing has to guess a port number or race another instance.
pub async fn serve_on(state: SharedState, listener: tokio::net::TcpListener) -> anyhow::Result<()> {
    let app = router(state);
    let addr = listener.local_addr()?;
    tracing::info!(target: "xeloxy::ui", "XELOXY UI listening on http://{addr}");
    axum::serve(listener, app).await?;
    Ok(())
}

// ---------------------------------------------------------------- handlers

async fn index() -> Response {
    (
        [(header::CONTENT_TYPE, "text/html; charset=utf-8")],
        INDEX_HTML,
    )
        .into_response()
}

async fn styles() -> Response {
    ([(header::CONTENT_TYPE, "text/css; charset=utf-8")], APP_CSS).into_response()
}

async fn script() -> Response {
    (
        [(
            header::CONTENT_TYPE,
            "application/javascript; charset=utf-8",
        )],
        APP_JS,
    )
        .into_response()
}

/// The vendored Three.js build used by the nano-cube avatar.
async fn three_js() -> Response {
    (
        [(
            header::CONTENT_TYPE,
            "application/javascript; charset=utf-8",
        )],
        THREE_JS,
    )
        .into_response()
}

/// The nano-cube avatar module.
async fn nanocube_js() -> Response {
    (
        [(
            header::CONTENT_TYPE,
            "application/javascript; charset=utf-8",
        )],
        NANOCUBE_JS,
    )
        .into_response()
}

/// The portrait that drives the avatar's likeness.
async fn portrait_jpg() -> Response {
    ([(header::CONTENT_TYPE, "image/jpeg")], PORTRAIT_JPG).into_response()
}

/// One of the vendored Three.js addons, served from the compiled binary.
async fn three_addon(axum::extract::Path(path): axum::extract::Path<String>) -> Response {
    match THREE_ADDONS.iter().find(|(name, _)| *name == path) {
        Some((_, content)) => (
            [(
                header::CONTENT_TYPE,
                "application/javascript; charset=utf-8",
            )],
            *content,
        )
            .into_response(),
        None => (StatusCode::NOT_FOUND, "unknown addon").into_response(),
    }
}

async fn status(State(state): State<SharedState>) -> Json<Value> {
    let config = state.config.read().await;
    let router = state.router.read().await;
    let providers = router.registry().providers();
    let connected = providers.iter().filter(|p| p.connected).count();

    // The engine reports four separate facts. They are surfaced separately so
    // the UI never claims more than has been proven.
    let report = state.engine.report().await;

    Json(json!({
        "product": xeloxy_core::PRODUCT_NAME,
        "tagline": xeloxy_core::PRODUCT_TAGLINE,
        "version": xeloxy_core::VERSION,
        "uptime_seconds": state.uptime_seconds(),
        "engine": {
            "state": report.state.as_str(),
            "label": report.label,
            "base_url": state.engine.base_url(),
            "pid": report.pid,
            "server_version": report.server_version,
            "binary": report.binary,
            "prompt_transport": report.prompt_transport,
            "prompt_transport_reason": report.prompt_transport_reason,
            "provider_connected": report.provider_connected,
            "active_model": report.active_model,
            "detail": report.detail,
            "readiness": {
                "process_started": report.state.rank() >= Readiness::ProcessStarted.rank(),
                "http_reachable": report.state.rank() >= Readiness::HttpReachable.rank(),
                "api_authenticated": report.state.rank() >= Readiness::ApiAuthenticated.rank(),
                "model_ready": report.state.rank() >= Readiness::ModelReady.rank(),
            },
        },
        "routing_mode": config.routing_mode,
        "voice_mode": config.voice_mode,
        "providers_total": providers.len(),
        "providers_connected": connected,
        "mcp_servers": state.mcp.running_servers().len(),
        "memory_enabled": config.memory_enabled,
        "python_enabled": config.python_enabled,
    }))
}

async fn hal(State(_state): State<SharedState>) -> Json<Value> {
    // The hardware profile is detected once per process. Detection reads
    // the machine through WMI and `nvidia-smi`, and the UI polls this
    // route every few seconds, so re-detecting on every poll would be
    // both slow and noisy.
    let profile = xeloxy_hal::cached_profile().clone();
    let governor = xeloxy_hal::Governor::new(profile.clone());
    let allocation = governor.vram_allocation();
    let environment = governor
        .environment_plan()
        .into_iter()
        .map(|(key, value)| json!({ "key": key, "value": value }))
        .collect::<Vec<_>>();

    Json(json!({
        "profile": profile,
        "allocation": allocation,
        "environment": environment,
        "exercised_backend": profile.backend_report.exercised_backend,
        "gpu_was_exercised": profile.gpu_was_exercised(),
    }))
}

async fn providers(State(state): State<SharedState>) -> Json<Value> {
    let router = state.router.read().await;
    let providers = router.registry().providers();
    let models = router.registry().models();
    Json(json!({
        "providers": providers,
        "models": models,
    }))
}

#[derive(Debug, Deserialize)]
struct ConnectRequest {
    id: String,
    #[serde(default)]
    key: Option<String>,
}

async fn connect_provider(
    State(state): State<SharedState>,
    Json(request): Json<ConnectRequest>,
) -> Response {
    let mut router = state.router.write().await;
    match router.registry_mut().connect(&request.id, request.key) {
        Ok(provider) => {
            // A fresh credential deserves a fresh start: an open circuit from
            // the old credential must not keep blocking the provider.
            router.breakers_mut().reset(&request.id);
            state.bus.publish(AppEvent::Status {
                message: format!("Provider `{}` connected", provider.definition.name),
            });

            // A local runtime knows which models it really has, so the
            // catalogue is refreshed from the runtime instead of offering
            // model names that were never installed.
            let discovered = if provider.definition.is_local() {
                discover_local_models(&mut router, &provider.definition).await
            } else {
                Vec::new()
            };

            (
                StatusCode::OK,
                Json(json!({
                    "ok": true,
                    "provider": provider,
                    "discovered_models": discovered,
                })),
            )
                .into_response()
        }
        Err(err) => (
            StatusCode::BAD_REQUEST,
            Json(json!({ "ok": false, "error": err.to_string() })),
        )
            .into_response(),
    }
}

/// Ask a local runtime for its models and register them.
///
/// A runtime that cannot be reached is not an error: the provider stays
/// connected and the catalogue keeps whatever it had.
async fn discover_local_models(
    router: &mut xeloxy_router::Router,
    definition: &xeloxy_core::ProviderDefinition,
) -> Vec<xeloxy_router::LocalModel> {
    let models = match xeloxy_router::discover_ollama_models(&definition.base_url).await {
        Ok(models) => models,
        Err(err) => {
            tracing::info!(
                target: "xeloxy",
                "local discovery for `{}` did not work: {err}",
                definition.id
            );
            return Vec::new();
        }
    };

    xeloxy_router::replace_discovered_models(router.registry_mut(), &definition.id, &models);
    models
}

#[derive(Debug, Deserialize)]
struct LocalDiscoveryRequest {
    /// Provider to ask. Defaults to `ollama`.
    #[serde(default = "default_local_provider")]
    id: String,
}

fn default_local_provider() -> String {
    "ollama".to_string()
}

async fn discover_local(
    State(state): State<SharedState>,
    Json(request): Json<LocalDiscoveryRequest>,
) -> Response {
    let mut router = state.router.write().await;
    let Some(definition) = router.registry().provider(&request.id).cloned() else {
        return (
            StatusCode::NOT_FOUND,
            Json(json!({ "ok": false, "error": format!("unknown provider `{}`", request.id) })),
        )
            .into_response();
    };

    match xeloxy_router::discover_ollama_models(&definition.base_url).await {
        Ok(models) => {
            let registered = xeloxy_router::replace_discovered_models(
                router.registry_mut(),
                &definition.id,
                &models,
            );
            (
                StatusCode::OK,
                Json(json!({
                    "ok": true,
                    "provider": definition.id,
                    "registered": registered,
                    "models": models,
                })),
            )
                .into_response()
        }
        Err(err) => (
            StatusCode::SERVICE_UNAVAILABLE,
            Json(json!({ "ok": false, "error": err.to_string() })),
        )
            .into_response(),
    }
}

#[derive(Debug, Deserialize)]
struct DisconnectRequest {
    id: String,
}

async fn disconnect_provider(
    State(state): State<SharedState>,
    Json(request): Json<DisconnectRequest>,
) -> Response {
    let mut router = state.router.write().await;
    router.registry_mut().disconnect(&request.id);
    router.breakers_mut().reset(&request.id);
    state.bus.publish(AppEvent::Status {
        message: format!("Provider `{}` disconnected", request.id),
    });
    (StatusCode::OK, Json(json!({ "ok": true }))).into_response()
}

async fn voices(State(state): State<SharedState>) -> Json<Value> {
    let router = state.router.read().await;
    let discovered = state.voice.discover_all(router.registry()).await;
    let selection = xeloxy_voice::select_voice_stack(router.registry(), &discovered);
    Json(json!({
        "voices": discovered,
        "selection": selection,
    }))
}

#[derive(Debug, Deserialize)]
struct SearchQuery {
    #[serde(default)]
    q: String,
    #[serde(default)]
    limit: Option<usize>,
}

async fn memory_search(
    State(state): State<SharedState>,
    Query(query): Query<SearchQuery>,
) -> Json<Value> {
    let limit = query.limit.unwrap_or(10).clamp(1, 50);
    match state.memory.search(&query.q, limit).await {
        Ok(hits) => Json(json!({ "hits": hits })),
        Err(err) => Json(json!({ "hits": [], "error": err.to_string() })),
    }
}

/// The state of the memory store: the workspace, the page count and whether
/// the derived index is current.
async fn memory_status(State(state): State<SharedState>) -> Json<Value> {
    let status = state.memory.index_status();
    let entries = state.memory.list_wiki().await.unwrap_or_default();
    Json(json!({
        "workspace_id": state.memory.workspace_id(),
        "schema_version": xeloxy_memory::MEMORY_SCHEMA_VERSION,
        "index": status,
        "pages": entries.len(),
        "entries": entries,
    }))
}

#[derive(Debug, Deserialize)]
struct MemoryForgetRequest {
    title: String,
}

/// Forget one page: remove it from the wiki and from the index.
async fn memory_forget(
    State(state): State<SharedState>,
    Json(request): Json<MemoryForgetRequest>,
) -> Response {
    match state.memory.forget(&request.title).await {
        Ok(true) => (
            StatusCode::OK,
            Json(json!({ "ok": true, "forgotten": request.title })),
        )
            .into_response(),
        Ok(false) => (
            StatusCode::NOT_FOUND,
            Json(json!({ "ok": false, "error": "no such page" })),
        )
            .into_response(),
        Err(err) => (
            StatusCode::INTERNAL_SERVER_ERROR,
            Json(json!({ "ok": false, "error": err.to_string() })),
        )
            .into_response(),
    }
}

#[derive(Debug, Deserialize)]
struct MemoryPruneRequest {
    #[serde(default)]
    max_age_days: Option<u32>,
    #[serde(default)]
    min_confidence: Option<f32>,
    #[serde(default)]
    drop_tag: Option<String>,
}

/// Apply a retention policy.
async fn memory_prune(
    State(state): State<SharedState>,
    Json(request): Json<MemoryPruneRequest>,
) -> Response {
    let policy = xeloxy_memory::RetentionPolicy {
        max_age_days: request.max_age_days,
        min_confidence: request.min_confidence,
        drop_tag: request.drop_tag,
    };
    match state.memory.prune(&policy).await {
        Ok(removed) => (
            StatusCode::OK,
            Json(json!({ "ok": true, "removed": removed, "count": removed.len() })),
        )
            .into_response(),
        Err(err) => (
            StatusCode::INTERNAL_SERVER_ERROR,
            Json(json!({ "ok": false, "error": err.to_string() })),
        )
            .into_response(),
    }
}

/// Take a backup of the memory store.
async fn memory_backup(State(state): State<SharedState>) -> Response {
    let root = state.paths.root().to_path_buf();
    match state.memory.backup(&root) {
        Ok(manifest) => (
            StatusCode::OK,
            Json(json!({
                "ok": true,
                "backup": manifest,
                "path": root.join("memory").join("backups").join(format!("backup-{}", manifest.created_at_ms)),
            })),
        )
            .into_response(),
        Err(err) => (
            StatusCode::INTERNAL_SERVER_ERROR,
            Json(json!({ "ok": false, "error": err.to_string() })),
        )
            .into_response(),
    }
}

#[derive(Debug, Deserialize)]
struct MemoryRestoreRequest {
    /// The backup directory. Defaults to the most recent backup.
    #[serde(default)]
    path: Option<String>,
}

/// Restore the memory store from a backup.
async fn memory_restore(
    State(state): State<SharedState>,
    Json(request): Json<MemoryRestoreRequest>,
) -> Response {
    let dir = match request.path {
        Some(path) => std::path::PathBuf::from(path),
        None => match latest_backup(state.paths.root()) {
            Some(dir) => dir,
            None => {
                return (
                    StatusCode::NOT_FOUND,
                    Json(json!({ "ok": false, "error": "there is no backup to restore" })),
                )
                    .into_response()
            }
        },
    };
    match state.memory.restore(&dir) {
        Ok(restored) => (
            StatusCode::OK,
            Json(json!({ "ok": true, "restored": restored, "path": dir })),
        )
            .into_response(),
        Err(err) => (
            StatusCode::BAD_REQUEST,
            Json(json!({ "ok": false, "error": err.to_string() })),
        )
            .into_response(),
    }
}

/// The most recent backup directory, if there is one.
fn latest_backup(root: &std::path::Path) -> Option<std::path::PathBuf> {
    let backups = root.join("memory").join("backups");
    let mut candidates: Vec<std::path::PathBuf> = std::fs::read_dir(&backups)
        .ok()?
        .flatten()
        .map(|entry| entry.path())
        .filter(|path| path.is_dir())
        .collect();
    candidates.sort();
    candidates.pop()
}

/// Export the memory store as a portable bundle.
async fn memory_export(State(state): State<SharedState>) -> Response {
    let path = state.paths.root().join("memory").join("export.json");
    match state.memory.export(&path) {
        Ok(bundle) => (
            StatusCode::OK,
            Json(json!({ "ok": true, "export": bundle, "path": path })),
        )
            .into_response(),
        Err(err) => (
            StatusCode::INTERNAL_SERVER_ERROR,
            Json(json!({ "ok": false, "error": err.to_string() })),
        )
            .into_response(),
    }
}

/// Rebuild the derived index from the wiki.
async fn memory_reindex(State(state): State<SharedState>) -> Response {
    match state.memory.reindex() {
        Ok(index) => (
            StatusCode::OK,
            Json(json!({ "ok": true, "indexed": index.len() })),
        )
            .into_response(),
        Err(err) => (
            StatusCode::INTERNAL_SERVER_ERROR,
            Json(json!({ "ok": false, "error": err.to_string() })),
        )
            .into_response(),
    }
}

async fn skills(State(state): State<SharedState>) -> Json<Value> {
    let hub = xeloxy_mcp::CapabilityHub::new((*state.mcp).clone(), state.paths.skills_dir());
    match hub.list_skills() {
        Ok(list) => Json(json!({ "skills": list })),
        Err(err) => Json(json!({ "skills": [], "error": err.to_string() })),
    }
}

async fn migration_sources(State(state): State<SharedState>) -> Json<Value> {
    let detected = state.migration.detect_sources();
    Json(json!({
        "detected": detected,
        "all": xeloxy_migrate::MigrationSource::all(),
        "support": xeloxy_migrate::support_matrix(),
    }))
}

#[derive(Debug, Deserialize)]
struct MigrationRequest {
    source: String,
    #[serde(default)]
    path: Option<String>,
    #[serde(default)]
    dry_run: Option<bool>,
    /// The fingerprint of the plan the user reviewed.
    ///
    /// When it is present the plan is rebuilt and compared. If the source
    /// changed since the preview, the apply is refused rather than importing
    /// something the user never saw.
    #[serde(default)]
    fingerprint: Option<String>,
}

async fn migration_plan(
    State(state): State<SharedState>,
    Json(request): Json<MigrationRequest>,
) -> Response {
    let Some(source) = xeloxy_migrate::MigrationSource::parse(&request.source) else {
        return (
            StatusCode::BAD_REQUEST,
            Json(json!({ "ok": false, "error": "unknown migration source" })),
        )
            .into_response();
    };
    let path = request.path.map(std::path::PathBuf::from);
    match state.migration.plan(source, path.as_deref()) {
        Ok(plan) => (
            StatusCode::OK,
            Json(json!({
                "ok": true,
                "plan": plan,
                "fingerprint": plan.fingerprint(),
            })),
        )
            .into_response(),
        Err(err) => (
            StatusCode::BAD_REQUEST,
            Json(json!({ "ok": false, "error": err.to_string() })),
        )
            .into_response(),
    }
}

async fn migration_apply(
    State(state): State<SharedState>,
    Json(request): Json<MigrationRequest>,
) -> Response {
    let Some(source) = xeloxy_migrate::MigrationSource::parse(&request.source) else {
        return (
            StatusCode::BAD_REQUEST,
            Json(json!({ "ok": false, "error": "unknown migration source" })),
        )
            .into_response();
    };
    let path = request.path.map(std::path::PathBuf::from);
    let plan = match state.migration.plan(source, path.as_deref()) {
        Ok(plan) => plan,
        Err(err) => {
            return (
                StatusCode::BAD_REQUEST,
                Json(json!({ "ok": false, "error": err.to_string() })),
            )
                .into_response()
        }
    };

    // The preview the user approved has to be the plan that is applied.
    if let Some(expected) = request.fingerprint.as_deref() {
        let actual = plan.fingerprint();
        if actual != expected {
            return (
                StatusCode::CONFLICT,
                Json(json!({
                    "ok": false,
                    "error": "the source changed since the preview was shown; review the new plan before importing",
                    "fingerprint": actual,
                })),
            )
                .into_response();
        }
    }

    let dry_run = request.dry_run.unwrap_or(false);
    match state.migration.apply(&plan, dry_run) {
        Ok(report) => {
            state.bus.publish(AppEvent::Migration {
                source: source.as_str().to_string(),
                imported: report.imported,
                skipped: report.skipped,
            });
            (
                StatusCode::OK,
                Json(json!({ "ok": true, "report": report })),
            )
                .into_response()
        }
        Err(err) => (
            StatusCode::INTERNAL_SERVER_ERROR,
            Json(json!({ "ok": false, "error": err.to_string() })),
        )
            .into_response(),
    }
}

#[derive(Debug, Deserialize)]
struct ChatRequest {
    message: String,
}

async fn chat(State(state): State<SharedState>, Json(request): Json<ChatRequest>) -> Response {
    let prompt = request.message.trim().to_string();
    if prompt.is_empty() {
        return (
            StatusCode::BAD_REQUEST,
            Json(json!({ "ok": false, "error": "empty message" })),
        )
            .into_response();
    }

    let mut router = state.router.write().await;
    let decision = match router.route(&prompt) {
        Ok(decision) => decision,
        Err(err) => {
            state.bus.publish(AppEvent::AvatarState {
                state: xeloxy_core::AvatarState::Error,
            });
            return (
                StatusCode::SERVICE_UNAVAILABLE,
                Json(json!({ "ok": false, "error": err.to_string() })),
            )
                .into_response();
        }
    };

    let provider = decision.model.provider_id.clone();
    let key = router.registry().api_key(&provider);
    let definition = router.registry().provider(&provider).cloned();

    state.bus.publish(AppEvent::AvatarState {
        state: xeloxy_core::AvatarState::Thinking,
    });

    // The routed call records the usage, honours the budgets and keeps the
    // circuit breakers up to date.
    let call = |request: xeloxy_router::execute::CallRequest| {
        let definition = definition.clone();
        let key = key.clone();
        async move {
            let Some(definition) = definition else {
                return Err(xeloxy_router::ProviderError::transport(
                    "the provider is not connected".to_string(),
                ));
            };
            let mut messages = vec![xeloxy_core::ChatMessage::system(
                "You are XELOXY, a precise and friendly personal assistant.",
            )];
            messages.extend_from_slice(&request.messages);
            let client = xeloxy_router::ProviderClient::new(&definition, key);
            client
                .chat_observed(
                    &request.model_id,
                    &messages,
                    request.temperature,
                    request.max_tokens,
                )
                .await
        }
    };

    let outcome = xeloxy_router::execute::execute(&mut router, &prompt, 0.4, 2048, call).await;

    // Persist the ledger so the numbers survive a restart.
    if let Err(err) = router.usage().save(&state.usage_path) {
        tracing::warn!(target: "xeloxy::ui", "saving the usage ledger failed: {err}");
    }

    match outcome {
        Ok(call) => {
            state.bus.publish(AppEvent::Status {
                message: format!("Routed to {}", decision.model.display_name),
            });
            state.bus.publish(AppEvent::AvatarState {
                state: xeloxy_core::AvatarState::Success,
            });
            (
                StatusCode::OK,
                Json(json!({
                    "ok": true,
                    "reply": call.text,
                    "task": decision.task,
                    "model": decision.model,
                    "score": decision.score,
                    "rationale": decision.rationale,
                    "provider": call.provider_id,
                    "attempts": call.attempts,
                    "usage": {
                        "prompt_tokens": call.observation.prompt_tokens,
                        "completion_tokens": call.observation.completion_tokens,
                        "total_tokens": call.observation.total_tokens,
                        "latency_ms": call.observation.latency_ms,
                        "ttft_ms": call.observation.ttft_ms,
                    },
                })),
            )
                .into_response()
        }
        Err(err) => {
            state.bus.publish(AppEvent::AvatarState {
                state: xeloxy_core::AvatarState::Error,
            });
            (
                StatusCode::BAD_GATEWAY,
                Json(json!({
                    "ok": false,
                    "error": err.to_string(),
                    "task": decision.task,
                    "model": decision.model,
                })),
            )
                .into_response()
        }
    }
}

async fn events(State(state): State<SharedState>) -> Response {
    let receiver = state.bus.subscribe();
    let stream = futures_util::stream::unfold(receiver, |mut receiver| async move {
        loop {
            match receiver.recv().await {
                Ok(event) => {
                    let payload =
                        serde_json::to_string(&event).unwrap_or_else(|_| "{}".to_string());
                    let bytes = axum::body::Bytes::from(format!("data: {payload}\n\n"));
                    return Some((Ok::<_, std::convert::Infallible>(bytes), receiver));
                }
                Err(tokio::sync::broadcast::error::RecvError::Lagged(_)) => continue,
                Err(tokio::sync::broadcast::error::RecvError::Closed) => return None,
            }
        }
    });

    Response::builder()
        .header(header::CONTENT_TYPE, "text/event-stream")
        .header(header::CACHE_CONTROL, "no-cache")
        .body(axum::body::Body::from_stream(stream))
        .expect("event stream response")
}

/// Serialisable view of the routing mode for the UI.
#[derive(Debug, Serialize)]
pub struct ModeView {
    pub routing: RoutingMode,
    pub voice: VoiceMode,
}

// ------------------------------------------------------------ usage & breakers

/// What the UI sends when it creates or changes a budget.
#[derive(Debug, Deserialize)]
pub struct BudgetRequest {
    pub id: Option<String>,
    pub scope: Option<String>,
    pub metric: Option<String>,
    pub limit: Option<f64>,
    pub period: Option<String>,
    #[serde(default)]
    pub enforce: bool,
}

/// What the UI sends when it resets a circuit breaker.
#[derive(Debug, Deserialize)]
pub struct BreakerRequest {
    pub provider_id: Option<String>,
}

/// The usage totals, the budgets and the alerts in one payload.
async fn usage_summary(State(state): State<SharedState>) -> Response {
    let router = state.router.read().await;
    let now = xeloxy_core::now_ms();
    let ledger = router.usage();
    let summary = ledger.summary();
    let alerts = ledger.alerts(now);
    (
        StatusCode::OK,
        Json(json!({
            "ok": true,
            "summary": summary,
            "budgets": ledger.budgets,
            "alerts": alerts,
            "prices_captured_on": xeloxy_router::usage::PRICES_CAPTURED_ON,
        })),
    )
        .into_response()
}

/// Create or replace a budget.
async fn usage_set_budget(
    State(state): State<SharedState>,
    Json(request): Json<BudgetRequest>,
) -> Response {
    let metric = match request.metric.as_deref().unwrap_or("spend") {
        "spend" => xeloxy_router::usage::BudgetMetric::Spend,
        "tokens" => xeloxy_router::usage::BudgetMetric::Tokens,
        other => {
            return (
                StatusCode::BAD_REQUEST,
                Json(json!({ "ok": false, "error": format!("unknown metric `{other}`") })),
            )
                .into_response()
        }
    };
    let period = match request.period.as_deref().unwrap_or("month") {
        "day" => xeloxy_router::usage::BudgetPeriod::Day,
        "week" => xeloxy_router::usage::BudgetPeriod::Week,
        "month" => xeloxy_router::usage::BudgetPeriod::Month,
        other => {
            return (
                StatusCode::BAD_REQUEST,
                Json(json!({ "ok": false, "error": format!("unknown period `{other}`") })),
            )
                .into_response()
        }
    };
    let Some(limit) = request.limit else {
        return (
            StatusCode::BAD_REQUEST,
            Json(json!({ "ok": false, "error": "a limit is required" })),
        )
            .into_response();
    };
    if !limit.is_finite() || limit < 0.0 {
        return (
            StatusCode::BAD_REQUEST,
            Json(json!({ "ok": false, "error": "the limit must be a positive number" })),
        )
            .into_response();
    }
    let scope = request.scope.unwrap_or_else(|| "global".to_string());
    let id = request
        .id
        .unwrap_or_else(|| format!("{scope}:{}:{}", metric.as_str(), period.as_str()));

    let mut router = state.router.write().await;
    router.usage_mut().set_budget(xeloxy_router::usage::Budget {
        id,
        scope,
        metric,
        limit,
        period,
        enforce: request.enforce,
    });
    if let Err(err) = router.usage().save(&state.usage_path) {
        return (
            StatusCode::INTERNAL_SERVER_ERROR,
            Json(json!({ "ok": false, "error": err.to_string() })),
        )
            .into_response();
    }
    (
        StatusCode::OK,
        Json(json!({ "ok": true, "budgets": router.usage().budgets })),
    )
        .into_response()
}

/// Remove a budget.
async fn usage_delete_budget(
    State(state): State<SharedState>,
    Json(request): Json<BudgetRequest>,
) -> Response {
    let Some(id) = request.id else {
        return (
            StatusCode::BAD_REQUEST,
            Json(json!({ "ok": false, "error": "a budget id is required" })),
        )
            .into_response();
    };
    let mut router = state.router.write().await;
    let removed = router.usage_mut().remove_budget(&id);
    if let Err(err) = router.usage().save(&state.usage_path) {
        return (
            StatusCode::INTERNAL_SERVER_ERROR,
            Json(json!({ "ok": false, "error": err.to_string() })),
        )
            .into_response();
    }
    (
        StatusCode::OK,
        Json(json!({ "ok": true, "removed": removed })),
    )
        .into_response()
}

/// Clear the recorded usage.
async fn usage_reset(State(state): State<SharedState>) -> Response {
    let mut router = state.router.write().await;
    router.usage_mut().clear();
    if let Err(err) = router.usage().save(&state.usage_path) {
        return (
            StatusCode::INTERNAL_SERVER_ERROR,
            Json(json!({ "ok": false, "error": err.to_string() })),
        )
            .into_response();
    }
    (StatusCode::OK, Json(json!({ "ok": true }))).into_response()
}

/// The state of every circuit breaker.
async fn breaker_list(State(state): State<SharedState>) -> Response {
    let router = state.router.read().await;
    let now = xeloxy_core::now_ms();
    let breakers = router.breakers();
    let mut views: Vec<Value> = Vec::new();
    for provider_id in breakers.open_providers() {
        if let Some(breaker) = breakers.breaker(&provider_id) {
            views.push(breaker_view(breaker, now));
        }
    }
    (StatusCode::OK, Json(json!({ "ok": true, "open": views }))).into_response()
}

/// Close a circuit breaker, or all of them.
async fn breaker_reset(
    State(state): State<SharedState>,
    Json(request): Json<BreakerRequest>,
) -> Response {
    let mut router = state.router.write().await;
    match request.provider_id.as_deref() {
        Some(provider_id) => router.breakers_mut().reset(provider_id),
        None => router.breakers_mut().reset_all(),
    }
    (
        StatusCode::OK,
        Json(json!({ "ok": true, "open": router.breakers().open_providers() })),
    )
        .into_response()
}

/// A JSON view of one breaker.
fn breaker_view(breaker: &xeloxy_router::breaker::CircuitBreaker, now_ms: u64) -> Value {
    json!({
        "provider_id": breaker.provider_id,
        "state": breaker.state.as_str(),
        "consecutive_failures": breaker.consecutive_failures,
        "consecutive_successes": breaker.consecutive_successes,
        "available": breaker.is_available(now_ms),
        "last_failure": breaker.last_failure,
        "last_error": breaker.last_error,
        "reason": breaker.reason(),
    })
}
