//! XELOXY local UI server.
//!
//! Serves the holographic interface and a JSON API that exposes the provider
//! directory, the voice stack, the memory engine, the migration engine and
//! live telemetry over Server-Sent Events.

pub mod agent_prompt;
pub mod approval_bridge;
pub mod automation_api;
pub mod board_api;
pub mod bundled_skills;
pub mod cache_api;
pub mod chat;
pub mod chat_cancel;
pub mod computer_bridge;
pub mod computer_broker;
pub mod computer_ndjson_adapter;
pub mod connectors_api;
pub mod disasm_api;
pub mod engine_config;
pub mod engine_router;
pub mod engines_api;
pub mod followups;
pub mod hardware_api;
pub mod kiri_api;
pub mod mcp_api;
pub mod picker;
pub mod profile_api;
pub mod profile_data;
pub mod readiness;
pub mod reminders;
pub mod rig_readiness;
pub mod rig_tools;
pub mod scheduler;
pub mod sessions;
pub mod settings_api;
pub mod skill_runtime;
pub mod skill_state;
pub mod state;
pub mod subagents;
pub mod vision_api;
pub mod voice_api;
pub mod workspace_api;
pub mod zip;

#[cfg(test)]
mod tests;

use std::net::SocketAddr;

use axum::extract::{Path, Query, State};
use axum::http::{header, HeaderMap, Request, StatusCode};
use axum::middleware::Next;
use axum::response::{IntoResponse, Response};
use axum::routing::{delete, get, patch, post};
use axum::{Json, Router};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use xeloxy_core::{AppEvent, Delivery, EngineChoice, RoutingMode, VoiceMode};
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

/// The frontend modules, keyed by their path under `assets/modules`.
///
/// The interface is split into small modules so each one can be read on its
/// own. They are embedded in the binary, so a release build needs nothing on
/// disk; in development mode they are read from the source tree instead.
const MODULE_FILES: &[(&str, &str)] = &[
    ("state.js", include_str!("assets/modules/state.js")),
    ("dom.js", include_str!("assets/modules/dom.js")),
    ("api.js", include_str!("assets/modules/api.js")),
    (
        "model-marks.js",
        include_str!("assets/modules/model-marks.js"),
    ),
    (
        "provider-marks.js",
        include_str!("assets/modules/provider-marks.js"),
    ),
    ("subagents.js", include_str!("assets/modules/subagents.js")),
    ("followups.js", include_str!("assets/modules/followups.js")),
    ("computer.js", include_str!("assets/modules/computer.js")),
    (
        "disassembler.js",
        include_str!("assets/modules/disassembler.js"),
    ),
    (
        "model-list.js",
        include_str!("assets/modules/model-list.js"),
    ),
    ("fixtures.js", include_str!("assets/modules/fixtures.js")),
    ("avatar.js", include_str!("assets/modules/avatar.js")),
    ("actions.js", include_str!("assets/modules/actions.js")),
    (
        "call-audio.js",
        include_str!("assets/modules/call-audio.js"),
    ),
    ("drafts.js", include_str!("assets/modules/drafts.js")),
    ("gate.js", include_str!("assets/modules/gate.js")),
    ("loader.js", include_str!("assets/modules/loader.js")),
    ("render.js", include_str!("assets/modules/render.js")),
    (
        "components/icons.js",
        include_str!("assets/modules/components/icons.js"),
    ),
    (
        "components/avatar-panel.js",
        include_str!("assets/modules/components/avatar-panel.js"),
    ),
    (
        "components/composer.js",
        include_str!("assets/modules/components/composer.js"),
    ),
    (
        "components/menus.js",
        include_str!("assets/modules/components/menus.js"),
    ),
    (
        "views/shell.js",
        include_str!("assets/modules/views/shell.js"),
    ),
    (
        "views/new-session.js",
        include_str!("assets/modules/views/new-session.js"),
    ),
    (
        "views/chat.js",
        include_str!("assets/modules/views/chat.js"),
    ),
    (
        "views/dashboard.js",
        include_str!("assets/modules/views/dashboard.js"),
    ),
    (
        "views/automations.js",
        include_str!("assets/modules/views/automations.js"),
    ),
    (
        "views/board.js",
        include_str!("assets/modules/views/board.js"),
    ),
    (
        "views/skills.js",
        include_str!("assets/modules/views/skills.js"),
    ),
    (
        "views/tools.js",
        include_str!("assets/modules/views/tools.js"),
    ),
    (
        "views/settings.js",
        include_str!("assets/modules/views/settings.js"),
    ),
    (
        "views/modals.js",
        include_str!("assets/modules/views/modals.js"),
    ),
];

/// Build the axum router.
pub fn router(state: SharedState) -> Router {
    let lock_state = state.clone();
    Router::new()
        .route("/", get(index))
        .route("/assets/styles.css", get(styles))
        .route("/assets/app.js", get(script))
        .route("/assets/vendor/three.module.js", get(three_js))
        .route("/assets/avatar/nanocube.js", get(nanocube_js))
        .route("/assets/avatar/portrait.jpg", get(portrait_jpg))
        .route("/assets/vendor/three/addons/{*path}", get(three_addon))
        .route("/assets/modules/{*path}", get(module_script))
        .route("/api/status", get(status))
        .route("/api/hal", get(hal))
        .route("/api/providers", get(providers))
        .route("/api/models", get(models))
        .route("/api/models/select", post(select_model))
        .route("/api/engine/select", post(select_engine))
        .route("/api/sessions", get(list_sessions))
        .route("/api/sessions", post(create_session))
        .route("/api/sessions/{id}", get(get_session))
        .route("/api/sessions/{id}", patch(update_session))
        .route("/api/sessions/{id}", delete(remove_session))
        .route("/api/sessions/{id}/messages", post(append_session_message))
        .route(
            "/api/sessions/{conversation}/children",
            get(subagents::list),
        )
        .route(
            "/api/sessions/{conversation}/children/{child}",
            get(subagents::detail),
        )
        .route(
            "/api/sessions/{conversation}/children/{child}/stop",
            post(subagents::stop),
        )
        .route("/api/sessions/{conversation}/queue", get(followups::list))
        .route(
            "/api/sessions/{conversation}/queue/{item}",
            delete(followups::remove),
        )
        .route(
            "/api/sessions/{conversation}/queue/{item}/retry",
            post(followups::retry),
        )
        .route("/api/workspaces", post(settings_api::add_legacy_workspace))
        .route("/api/providers/connect", post(connect_provider))
        .route("/api/providers/disconnect", post(disconnect_provider))
        .route("/api/providers/discover", post(discover_local))
        .route("/api/local/models", get(local_models))
        .route("/api/voices", get(voices))
        .route("/api/voice/brain", post(set_voice_brain))
        .route("/api/voice/speak", post(voice_api::speak))
        .route("/api/voice/transcribe", post(voice_api::transcribe))
        .route("/api/workspace/tree", get(workspace_api::tree))
        .route("/api/workspace/file", get(workspace_api::file))
        .route(
            "/api/workspace/pick-folder",
            post(workspace_api::pick_folder),
        )
        .route("/api/workspace/reveal", post(workspace_api::reveal))
        .route(
            "/api/disassemble/capabilities",
            get(disasm_api::capabilities),
        )
        .route("/api/disassemble", post(disasm_api::disassemble_file))
        .route("/api/vision/models", get(vision_api::models))
        .route("/api/vision/destination", get(vision_api::destination))
        .route("/api/vision/analyze", post(vision_api::analyze_images))
        .route("/api/vision/devices", post(vision_api::devices))
        .route("/api/vision/frame", post(vision_api::frame))
        .route("/api/vision/capture", get(vision_api::capture_status))
        .route("/api/vision/capture", post(vision_api::capture))
        .route("/api/hardware", get(hardware_api::status))
        .route("/api/hardware/camera", post(hardware_api::camera))
        .route("/api/integrations/kiri", get(kiri_api::status))
        .route("/api/hardware/microphone", post(hardware_api::microphone))
        .route("/api/connectors", get(connectors_api::list))
        .route("/api/mcp/servers", get(mcp_api::list))
        .route("/api/mcp/servers", post(mcp_api::add))
        .route("/api/mcp/servers/update", post(mcp_api::update))
        .route("/api/mcp/servers/remove", post(mcp_api::remove))
        .route("/api/mcp/servers/test", post(mcp_api::test))
        .route(
            "/api/mcp/servers/allow-address",
            post(mcp_api::allow_address),
        )
        .route(
            "/api/mcp/servers/credentials",
            post(mcp_api::set_credential),
        )
        .route(
            "/api/mcp/servers/oauth-client",
            post(mcp_api::set_oauth_client),
        )
        .route(
            "/api/mcp/servers/credentials/remove",
            post(mcp_api::clear_credential),
        )
        .route(
            "/api/mcp/servers/{id}/oauth/start",
            post(mcp_api::start_oauth),
        )
        .route("/api/mcp/servers/{id}/oauth/signin", post(mcp_api::signin))
        .route("/api/mcp/oauth/callback", get(mcp_api::oauth_callback))
        .route("/api/mcp/permissions", get(mcp_api::permissions))
        .route("/api/profile", get(profile_api::show))
        .route("/api/profile", post(profile_api::setup))
        .route("/api/profile/signin", post(profile_api::signin))
        .route("/api/profile/lock", post(profile_api::lock))
        .route("/api/profile/password", post(profile_api::remove_password))
        .route("/api/profile/password/set", post(profile_api::set_password))
        .route("/api/profile/export", post(profile_data::export))
        .route("/api/profile/delete", post(profile_data::delete_profile))
        .route("/api/profiles", get(profile_data::show_profiles))
        .route("/api/profiles/create", post(profile_data::create_profile))
        .route("/api/profiles/switch", post(profile_data::switch_profile))
        .route("/api/engines", get(engines_api::show))
        .route(
            "/api/engines/update-mode",
            post(engines_api::set_update_mode),
        )
        .route("/api/settings", get(settings_api::show))
        .route("/api/settings", post(settings_api::save_settings))
        .route("/api/reminders", get(reminders::list))
        .route("/api/reminders", post(reminders::create))
        .route(
            "/api/reminders/{id}/dismiss",
            post(reminders::dismiss_reminder),
        )
        .route(
            "/api/reminders/{id}/snooze",
            post(reminders::snooze_reminder),
        )
        .route("/api/reminders/test", post(reminders::test))
        .route(
            "/api/settings/workspaces",
            post(settings_api::add_workspace),
        )
        .route(
            "/api/settings/workspaces/rename",
            post(settings_api::rename_workspace),
        )
        .route(
            "/api/settings/workspaces/remove",
            post(settings_api::remove_workspace),
        )
        .route("/api/approvals", get(list_approvals))
        .route("/api/approvals/{id}", post(answer_approval))
        .route("/api/approvals/{id}/dismiss", post(dismiss_approval))
        .route("/api/approvals/grants", get(list_grants))
        .route("/api/approvals/revoke", post(revoke_grant))
        .route("/api/automations", get(automation_api::list_automations))
        .route("/api/automations", post(automation_api::create_automation))
        .route(
            "/api/automations/update",
            post(automation_api::update_automation),
        )
        .route(
            "/api/automations/remove",
            post(automation_api::remove_automation),
        )
        .route("/api/automations/run", post(automation_api::run_automation))
        .route("/api/board", get(board_api::board))
        .route("/api/board/cards", post(board_api::create_card))
        .route("/api/board/cards/update", post(board_api::update_card))
        .route("/api/board/cards/remove", post(board_api::remove_card))
        .route("/api/board/cards/{id}", get(board_api::card_detail))
        .route(
            "/api/board/cards/{id}/history",
            get(board_api::card_history),
        )
        .route("/api/board/comments", post(board_api::add_comment))
        .route(
            "/api/board/comments/remove",
            post(board_api::remove_comment),
        )
        .route("/api/board/dependencies", post(board_api::set_dependencies))
        .route("/api/board/columns", post(board_api::add_column))
        .route("/api/board/columns/rename", post(board_api::rename_column))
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
        .route("/api/cache", get(cache_api::status))
        .route("/api/cache/repair", post(cache_api::repair_cache))
        .route("/api/cache/reset", post(cache_api::reset_cache))
        .route("/api/cache/cancel", post(cache_api::cancel))
        .route("/api/skills", get(skills))
        .route("/api/skills/create", post(skill_create))
        .route("/api/skills/state", get(skill_state_show))
        .route("/api/skills/state", post(skill_state_save))
        .route("/api/migration/sources", get(migration_sources))
        .route("/api/migration/plan", post(migration_plan))
        .route("/api/migration/apply", post(migration_apply))
        .route("/api/chat", post(chat))
        .route("/api/chat/cancel", post(chat_cancel))
        .route("/api/usage", get(usage_summary))
        .route("/api/usage/budgets", post(usage_set_budget))
        .route("/api/usage/budgets/delete", post(usage_delete_budget))
        .route("/api/usage/reset", post(usage_reset))
        .route("/api/breakers", get(breaker_list))
        .route("/api/breakers/reset", post(breaker_reset))
        .route("/api/events", get(events))
        /* The computer bridge is not a webview route.  The plugin runs
         * inside the sidecar and authenticates with a per-launch bearer
         * token, so the browser origin guard does not apply to it. */
        .route(
            crate::computer_bridge::BRIDGE_PATH,
            post(crate::computer_bridge::handle),
        )
        .fallback(not_found)
        .layer(axum::middleware::from_fn_with_state(
            lock_state,
            refuse_while_locked,
        ))
        .layer(axum::middleware::from_fn(reject_foreign_origin))
        .layer(axum::middleware::from_fn(add_security_headers))
        .with_state(state)
}

/// Refuse the API while the profile is locked.
///
/// The gate is not only a picture on the screen: the server itself stops
/// answering until the password has been given. The routes that let the
/// person in are the ones that stay open, and the pages themselves are
/// always served, because the gate is drawn with them.
async fn refuse_while_locked(
    State(state): State<SharedState>,
    request: Request<axum::body::Body>,
    next: Next,
) -> Response {
    let path = request.uri().path();
    if !path.starts_with("/api/") {
        return next.run(request).await;
    }
    if !state.is_locked() {
        return next.run(request).await;
    }
    let method = request.method();
    let open = (path == "/api/profile" && method == axum::http::Method::GET)
        || path == "/api/profile/signin"
        || path == "/api/profile/lock";
    if open {
        return next.run(request).await;
    }
    (
        StatusCode::LOCKED,
        Json(json!({
            "ok": false,
            "error": "This profile is locked.",
        })),
    )
        .into_response()
}

/// Refuse a request that claims a foreign origin or host.
///
/// The API listens on loopback and is meant for the app's own webview. A
/// page the person opened elsewhere must not be able to drive it, even
/// though the socket is local. The webview sends either no Origin (a plain
/// navigation) or the loopback origin of the page it loaded, so both are
/// allowed. A Host that is not loopback is refused as well.
async fn reject_foreign_origin(
    headers: HeaderMap,
    request: Request<axum::body::Body>,
    next: Next,
) -> Response {
    let host = headers
        .get(header::HOST)
        .and_then(|value| value.to_str().ok());
    /* A request with no Host header is an in-process test request, not one
    that arrived over HTTP. Real HTTP/1.1 always carries Host, so a
    missing one is safe to allow. */
    if let Some(host) = host {
        let (host_name, _) = split_host_port(host);
        if !host_name.eq_ignore_ascii_case("127.0.0.1")
            && !host_name.eq_ignore_ascii_case("localhost")
            && !host_name.eq_ignore_ascii_case("[::1]")
        {
            return (StatusCode::FORBIDDEN, "local requests only").into_response();
        }
    }
    if let Some(origin) = headers
        .get(header::ORIGIN)
        .and_then(|value| value.to_str().ok())
    {
        /* The computer bridge is called by the sidecar, not by a page in a
         * browser, so it has no browser origin to match.  Its authority is
         * the per-launch bearer token, which the browser never sees. */
        if request.uri().path() != crate::computer_bridge::BRIDGE_PATH
            && !origin_matches_host(origin, host)
        {
            return (StatusCode::FORBIDDEN, "local requests only").into_response();
        }
    }
    next.run(request).await
}

/// Whether an Origin header names the same place the request arrived at.
///
/// The two have to agree exactly. A prefix match is not enough, because
/// `http://127.0.0.1.attacker.example` starts with `http://127.0.0.1` and
/// would be let through by one.
fn origin_matches_host(origin: &str, host: Option<&str>) -> bool {
    let Some(host) = host else {
        /* There is no Host to compare against. A request over HTTP always
        carries one, so this is an in-process test request. */
        return false;
    };
    let Some(rest) = origin.strip_prefix("http://") else {
        return false;
    };
    let (origin_host, origin_port) = split_host_port(rest);
    let (host_name, host_port) = split_host_port(host);
    if !host_name.eq_ignore_ascii_case(origin_host) {
        return false;
    }
    match (host_port, origin_port) {
        (Some(a), Some(b)) => a == b,
        (None, None) => true,
        _ => false,
    }
}

/// Split `host[:port]` into the host and the port.
///
/// A bracketed address keeps its brackets, so `[::1]:8080` gives `[::1]`
/// and the port on its own.
fn split_host_port(value: &str) -> (&str, Option<u16>) {
    if let Some(rest) = value.strip_prefix('[') {
        if let Some(end) = rest.find(']') {
            let host = &value[..end + 2];
            let after = &rest[end + 1..];
            let port = after.strip_prefix(':').and_then(|p| p.parse().ok());
            return (host, port);
        }
    }
    match value.rsplit_once(':') {
        Some((host, port)) => match port.parse::<u16>() {
            Ok(port) => (host, Some(port)),
            Err(_) => (value, None),
        },
        None => (value, None),
    }
}

/// The policy the app's own page is served under.
///
/// Nothing is fetched from a network, so the policy can be strict: scripts
/// come from this app and nothing else. Styles are allowed inline because
/// the interface sets small styles on elements as it draws them.
const CONTENT_SECURITY_POLICY: &str = "default-src 'self'; script-src 'self'; style-src 'self' 'unsafe-inline'; img-src 'self' data: blob:; connect-src 'self'; font-src 'self'; object-src 'none'; base-uri 'none'; frame-ancestors 'none'; form-action 'self'";

/// Put the security headers on every response.
///
/// A page that carries its own policy keeps it: the page shown after an
/// OAuth round trip is stricter than the app's own page.
async fn add_security_headers(request: Request<axum::body::Body>, next: Next) -> Response {
    let mut response = next.run(request).await;
    let headers = response.headers_mut();
    if !headers.contains_key(header::CONTENT_SECURITY_POLICY) {
        headers.insert(
            header::CONTENT_SECURITY_POLICY,
            header::HeaderValue::from_static(CONTENT_SECURITY_POLICY),
        );
    }
    headers.insert(
        header::X_CONTENT_TYPE_OPTIONS,
        header::HeaderValue::from_static("nosniff"),
    );
    headers.insert(
        header::REFERRER_POLICY,
        header::HeaderValue::from_static("no-referrer"),
    );
    headers.insert(
        header::X_FRAME_OPTIONS,
        header::HeaderValue::from_static("DENY"),
    );
    response
}

/// The answer for a path the app does not have.
///
/// Every asset is served from the binary, so there is no folder to fall
/// back to. A path that is not one of the app's own is simply not there.
async fn not_found() -> Response {
    (
        StatusCode::NOT_FOUND,
        [(header::CONTENT_TYPE, "text/plain; charset=utf-8")],
        "Not found.",
    )
        .into_response()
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
///
/// The server ends when the person interrupts it. The engine and the native
/// computer helpers are stopped as part of ending, so an interrupted
/// command line leaves no child process behind: the engine holds the
/// provider keys in its environment, and a helper holds a native desktop
/// session.
pub async fn serve_on(state: SharedState, listener: tokio::net::TcpListener) -> anyhow::Result<()> {
    let app = router(state.clone());
    let addr = listener.local_addr()?;
    tracing::info!(target: "xeloxy::ui", "XELOXY UI listening on http://{addr}");
    let server = axum::serve(listener, app).with_graceful_shutdown(shutdown_signal());
    server.await?;
    let report = state.shut_down().await;
    if report.cleanup_pending > 0 {
        tracing::warn!(
            target: "xeloxy::ui",
            "{} native computer helper(s) did not confirm their cleanup",
            report.cleanup_pending
        );
    }
    Ok(())
}

/// Wait for the person to interrupt the server.
///
/// The desktop shell ends the application through its own window and tray,
/// so this signal is mostly the command line's way out. Either way the
/// helpers and the engine are stopped on the way.
async fn shutdown_signal() {
    if let Err(err) = tokio::signal::ctrl_c().await {
        tracing::warn!(target: "xeloxy::ui", "the interrupt signal could not be watched: {err}");
        // Without a signal to wait for the server would never end, so the
        // process is ended instead of hanging.
        std::future::pending::<()>().await;
    }
}

// ---------------------------------------------------------------- handlers

async fn index() -> Response {
    serve_source("index.html", INDEX_HTML, "text/html; charset=utf-8")
}

async fn styles() -> Response {
    serve_source("styles.css", APP_CSS, "text/css; charset=utf-8")
}

async fn script() -> Response {
    serve_source("app.js", APP_JS, "application/javascript; charset=utf-8")
}

/// Serve one of the three hand-written source files.
///
/// The binary carries them, so a release build needs nothing on disk. When
/// `XELOXY_DEV_UI` is set, the file is read from the source tree on every
/// request instead, so a change shows on reload without rebuilding. The
/// vendored Three.js files are never read this way: they do not change.
fn serve_source(relative: &str, embedded: &str, content_type: &'static str) -> Response {
    match dev_asset(relative) {
        Some(body) => (
            [
                (header::CONTENT_TYPE, content_type),
                (header::CACHE_CONTROL, "no-store"),
            ],
            body,
        )
            .into_response(),
        None => ([(header::CONTENT_TYPE, content_type)], embedded.to_string()).into_response(),
    }
}

/// The source file when the development mode is on, else `None`.
fn dev_asset(relative: &str) -> Option<String> {
    if !dev_ui_enabled() {
        return None;
    }
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("src/assets");
    std::fs::read_to_string(root.join(relative)).ok()
}

/// Whether the development interface is on.
///
/// The development interface is the set of assets that are read from the
/// source tree instead of the copy embedded in the binary. A release build
/// never reads the source tree, whatever the environment says, and a
/// shipped build has no source tree to read from in the first place.
fn dev_ui_enabled() -> bool {
    if !cfg!(debug_assertions) {
        return false;
    }
    switch_on(std::env::var("XELOXY_DEV_UI").ok().as_deref())
}

/// Whether the sample data may be loaded.
///
/// The visual comparison captures the release build against an approved
/// baseline, and that baseline holds sample data, so the release build has
/// to be able to show it. The switch is separate from the development
/// interface on purpose: the sample data is embedded in the binary and
/// carries nothing of the person's own, while the development interface
/// reads the source tree and belongs to the development loop.
///
/// A release build shows sample data only when this switch is deliberately
/// turned on. An installed build never turns it on, so it always shows the
/// person's own data.
fn fixtures_enabled() -> bool {
    switch_on(std::env::var("XELOXY_FIXTURES").ok().as_deref())
}

/// Whether a switch is turned on.
///
/// An unset switch, an empty value and the value "0" are all off. Any
/// other value is on.
fn switch_on(value: Option<&str>) -> bool {
    matches!(value, Some(value) if !value.is_empty() && value != "0")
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

/// One of the frontend modules.
///
/// The list is fixed, so a request for a file that is not in it is refused
/// rather than read from disk.
async fn module_script(axum::extract::Path(path): axum::extract::Path<String>) -> Response {
    let Some((_, content)) = MODULE_FILES.iter().find(|(name, _)| *name == path) else {
        return (StatusCode::NOT_FOUND, "unknown module").into_response();
    };
    serve_source(
        &format!("modules/{path}"),
        content,
        "application/javascript; charset=utf-8",
    )
}

async fn status(State(state): State<SharedState>) -> Json<Value> {
    Json(status_payload(&state).await)
}

/// The status payload, in one place.
///
/// The status screen, the engines screen and the status chip all read this,
/// so they cannot disagree about what is true.
async fn status_payload(state: &SharedState) -> Value {
    let config = state.config.read().await.clone();
    let providers = {
        let router = state.router.read().await;
        router.registry().providers()
    };
    let connected = providers.iter().filter(|p| p.connected).count();

    // The engine reports four separate facts. They are surfaced separately so
    // the UI never claims more than has been proven.
    let report = state.engine.report().await;

    // Rig is ready only when a real provider request through Rig succeeded.
    // The result is cached inside the state, so the status and engines routes
    // share one check instead of making two provider requests.
    let selected_model = if config.routing_mode == RoutingMode::Manual {
        config.preferred_model.as_deref()
    } else {
        None
    };
    let rig = state.rig_readiness.ensure(state, selected_model).await;
    let app = crate::readiness::assess(&report, &rig, config.engine_choice);
    let engines = json!({
        "opencode": crate::readiness::EngineHealth::opencode(&report),
        "rig": crate::readiness::EngineHealth::rig(&rig),
    });

    json!({
        "product": xeloxy_core::PRODUCT_NAME,
        "tagline": xeloxy_core::PRODUCT_TAGLINE,
        "version": xeloxy_core::VERSION,
        "uptime_seconds": state.uptime_seconds(),
        "app": {
            "state": app.state.as_str(),
            "label": app.label,
            "reason": app.reason,
            "action": app.action,
            "ready": app.ready,
            "path": app.path.map(|path| path.as_str()),
        },
        "engines": engines,
        "engine": {
            "state": report.state.as_str(),
            "label": report.label,
            "base_url": state.engine.base_url(),
            "pid": report.pid,
            "server_version": report.server_version,
            "binary": report.binary,
            "prompt_transport": report.prompt_transport,
            "prompt_transport_reason": report.prompt_transport_reason,
            "api_compat": report.api_compat.as_ref().map(|c| c.summary()),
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
        "engine_choice": config.engine_choice,
        "engine_update_mode": config.engine_update_mode.as_str(),
        "providers_total": providers.len(),
        "providers_connected": connected,
        "mcp_servers": state.mcp.running_servers().len(),
        "memory_enabled": config.memory_enabled,
        "python_enabled": config.python_enabled,
        "fixtures": fixtures_enabled(),
    })
}

async fn hal(State(_state): State<SharedState>) -> Json<Value> {
    // The hardware profile is detected once per process. Detection reads
    // the machine through WMI, PowerShell and `ollama ps`, which are
    // blocking calls, so the first detection runs on the blocking pool and
    // later calls return the cached profile immediately.
    let profile = match tokio::task::spawn_blocking(xeloxy_hal::cached_profile).await {
        Ok(profile) => profile.clone(),
        // A failed detection must not take the panel down with it; the
        // settings screens treat a missing payload as "not known".
        Err(_) => return Json(json!({})),
    };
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

/// The models a manual selection can offer.
///
/// Only models of connected providers are listed: choosing anything else
/// would fail the moment it was used. The saved choice is returned with the
/// list so the interface can show what is in force.
async fn models(State(state): State<SharedState>) -> Json<Value> {
    // A provider that is not in the curated catalogue is asked which models
    // it serves, so the picker is not empty for a gateway.
    ensure_models_discovered(&state).await;

    let config = state.config.read().await.clone();
    let router = state.router.read().await;

    let entries: Vec<Value> = router
        .registry()
        .connected_models()
        .into_iter()
        .map(|model| {
            let provider_name = router
                .registry()
                .provider(&model.provider_id)
                .map(|definition| definition.name.clone())
                .unwrap_or_else(|| model.provider_id.clone());
            json!({
                "id": model.id,
                "provider_id": model.provider_id,
                "provider_name": provider_name,
                "model": model.model,
                "display_name": model.display_name,
                "context_window": model.context_window,
                "local": model.local,
                "effort_levels": model.effort_levels,
                /* Whether the model can answer out loud, and how fast it
                   starts. The voice picker needs both. */
                "voice_capable": model.voice_capable,
                "ttft_ms": model.ttft_ms,
                /* Where the levels were read and whether a live call has
                   proved them. A catalogue level is not a promise. */
                "effort_source": model
                    .effort_levels
                    .is_empty()
                    .then_some(Value::Null)
                    .or_else(|| {
                        xeloxy_router::effort::documented_levels(
                            &model.provider_id,
                            &model.model,
                        )
                        .map(|documented| json!({
                            "url": documented.source,
                            "read_on": xeloxy_router::effort::source_date(),
                            "verified": false,
                        }))
                    })
                    .unwrap_or(Value::Null),
            })
        })
        .collect();

    Json(json!({
        "models": entries,
        "routing_mode": config.routing_mode,
        "selected": config.preferred_model,
        "effort": config.preferred_effort,
    }))
}

/// Ask the connected providers that are not in the curated catalogue which
/// models they serve.
///
/// The catalogue stays the authority for the providers it knows. A provider
/// it does not know is asked once, and its answer is registered so the
/// manual picker can offer those models. A provider that cannot be reached
/// is not an error: the catalogue keeps what it had.
async fn ensure_models_discovered(state: &SharedState) {
    let candidates: Vec<xeloxy_core::ProviderDefinition> = {
        let router = state.router.read().await;
        router
            .registry()
            .connected()
            .into_iter()
            .filter(|provider| {
                !router
                    .registry()
                    .models()
                    .iter()
                    .any(|model| model.provider_id == provider.definition.id)
            })
            .map(|provider| provider.definition)
            .collect()
    };

    for definition in candidates {
        {
            let mut discovered = state.discovered.write().await;
            if !discovered.insert(definition.id.clone()) {
                continue;
            }
        }

        let key = {
            let router = state.router.read().await;
            router.registry().api_key(&definition.id)
        };
        let client = xeloxy_router::ProviderClient::new(&definition, key);
        let models = match client.list_model_details().await {
            Ok(models) => models,
            Err(err) => {
                tracing::info!(
                    target: "xeloxy",
                    "model discovery for `{}` did not work: {err}",
                    definition.id
                );
                continue;
            }
        };

        let mut router = state.router.write().await;
        let registered =
            xeloxy_router::register_gateway_models(router.registry_mut(), &definition.id, &models);
        tracing::info!(
            target: "xeloxy",
            "discovered {registered} models for `{}`",
            definition.id
        );
    }
}

#[derive(Debug, Deserialize)]
struct ModelSelectRequest {
    /// The model id (`provider/model`), or `null`/`"auto"` to go back to
    /// automatic routing.
    #[serde(default)]
    model: Option<String>,
    /// The reasoning effort level, or `null` for the model's own default.
    #[serde(default)]
    effort: Option<String>,
    /// Whether the effort that is set now should be kept when the model
    /// changes.
    ///
    /// The effort belongs to the model, so a level the new model does not
    /// accept is reset to that model's default and the answer says so.
    #[serde(default)]
    keep_effort: bool,
}

#[derive(Debug, Deserialize)]
struct EngineSelectRequest {
    /// The engine to run tasks on: `auto`, `opencode` or `rig`.
    #[serde(default)]
    engine: Option<String>,
}

/// Save the engine choice.
///
/// The choice is explicit. `auto` means OpenCode unless a task names another
/// engine, and a task that is already running is never moved.
async fn select_engine(
    State(state): State<SharedState>,
    Json(request): Json<EngineSelectRequest>,
) -> Response {
    let raw = request
        .engine
        .as_deref()
        .unwrap_or("auto")
        .trim()
        .to_lowercase();
    let Some(choice) = EngineChoice::parse(&raw) else {
        return (
            StatusCode::BAD_REQUEST,
            Json(json!({
                "ok": false,
                "error": format!("`{raw}` is not an engine. Use `auto`, `opencode` or `rig`.")
            })),
        )
            .into_response();
    };

    let saved = {
        let mut config = state.config.write().await;
        config.engine_choice = choice;
        config.clone()
    };

    if let Err(err) = saved.save(&state.paths) {
        tracing::warn!(target: "xeloxy::ui", "saving the engine choice failed: {err}");
    }

    Json(json!({
        "ok": true,
        "engine_choice": saved.engine_choice,
    }))
    .into_response()
}

/// Save the manual model choice.
///
/// The choice is checked against the connected catalogue before it is
/// written, so a stale id is refused here instead of failing on the next
/// message. It is stored in `config/xeloxy.json`, so it survives a restart.
async fn select_model(
    State(state): State<SharedState>,
    Json(request): Json<ModelSelectRequest>,
) -> Response {
    let choice = request
        .model
        .as_deref()
        .map(str::trim)
        .filter(|model| !model.is_empty() && *model != "auto")
        .map(str::to_string);

    // The chosen model, so the effort can be checked against the levels
    // that model actually accepts.
    let chosen = match &choice {
        Some(model_id) => {
            let router = state.router.read().await;
            match router
                .registry()
                .connected_models()
                .into_iter()
                .find(|model| &model.id == model_id)
            {
                Some(model) => Some(model),
                None => {
                    return (
                        StatusCode::BAD_REQUEST,
                        Json(json!({
                            "ok": false,
                            "error": "that model is not connected. Connect its provider or choose another model."
                        })),
                    )
                        .into_response()
                }
            }
        }
        None => None,
    };

    // The effort belongs to the model, so a level the model does not
    // accept is refused here rather than failing on the next message.
    let effort = request
        .effort
        .as_deref()
        .map(str::trim)
        .filter(|level| !level.is_empty())
        .map(str::to_string);
    if let (Some(model), Some(level)) = (&chosen, &effort) {
        if !model.accepts_effort(level) {
            return (
                StatusCode::BAD_REQUEST,
                Json(json!({
                    "ok": false,
                    "error": format!(
                        "`{}` does not accept the effort level `{}`.",
                        model.display_name, level
                    ),
                })),
            )
                .into_response();
        }
    }

    // Changing the model re-checks the effort that is set now. A level the
    // new model does not take goes back to that model's default, and the
    // answer says what happened, so the change is never silent.
    let current_effort = state.config.read().await.preferred_effort.clone();
    let mut notice = None;
    let effort = if effort.is_none() && request.keep_effort {
        match (&chosen, &current_effort) {
            (Some(model), Some(level)) if !model.accepts_effort(level) => {
                notice = Some(format!(
                    "`{}` does not accept the effort level `{}`, so the effort is back to the model's default.",
                    model.display_name, level
                ));
                None
            }
            _ => current_effort.clone(),
        }
    } else {
        effort
    };

    let saved = {
        let mut config = state.config.write().await;
        config.routing_mode = if choice.is_some() {
            RoutingMode::Manual
        } else {
            RoutingMode::AutoRoute
        };
        config.preferred_model = choice.clone();
        config.preferred_provider = chosen.as_ref().map(|model| model.provider_id.clone());
        config.preferred_effort = effort.clone();
        config.clone()
    };

    if let Err(err) = saved.save(&state.paths) {
        tracing::warn!(target: "xeloxy::ui", "saving the model choice failed: {err}");
    }

    Json(json!({
        "ok": true,
        "routing_mode": saved.routing_mode,
        "selected": saved.preferred_model,
        "effort": saved.preferred_effort,
        "notice": notice,
    }))
    .into_response()
}

/* ------------------------- conversations ------------------------- */

/// The conversations and the workspaces they can be bound to.
async fn list_sessions(State(state): State<SharedState>) -> Json<Value> {
    let store = state.sessions.read().await;
    let sessions: Vec<Value> = store
        .list()
        .into_iter()
        .map(|session| {
            json!({
                "id": session.id,
                "title": session.title,
                "workspace": session.workspace,
                "unbound": session.unbound,
                "model": session.model,
                "effort": session.effort,
                "engine": session.engine,
                "pinned": session.pinned,
                "created_at_ms": session.created_at_ms,
                "updated_at_ms": session.updated_at_ms,
                "message_count": session.message_count,
            })
        })
        .collect();

    /* The settings registry is where the person named the workspaces, so it
    is the list the rail shows. A folder the canonical store still knows
    from an older version is offered as well, so nothing that was bound
    before disappears without being said. */
    let settings = crate::settings_api::load(&state);
    let mut workspaces: Vec<String> = settings
        .workspaces
        .iter()
        .map(|entry| entry.folder.clone())
        .collect();
    for folder in store.workspace_list() {
        if !workspaces
            .iter()
            .any(|known| known.eq_ignore_ascii_case(&folder))
        {
            workspaces.push(folder);
        }
    }

    Json(json!({
        "sessions": sessions,
        "workspaces": workspaces,
    }))
}

#[derive(Debug, Deserialize)]
struct NewSessionRequest {
    /// The title the user typed.
    #[serde(default)]
    title: Option<String>,
    /// The folder the conversation works in.
    ///
    /// It may be empty: a conversation can be started before the person has
    /// chosen where it works, and the composer lets them choose later.
    #[serde(default)]
    workspace: String,
    #[serde(default)]
    model: Option<String>,
    #[serde(default)]
    effort: Option<String>,
    /// The engine the conversation runs on.
    #[serde(default)]
    engine: Option<EngineChoice>,
}

/// Start a new conversation in a workspace.
async fn create_session(
    State(state): State<SharedState>,
    Json(request): Json<NewSessionRequest>,
) -> Response {
    let mut workspace = request.workspace.trim().to_string();
    /* Every conversation belongs to a workspace. A conversation started
    without one is put in the profile folder, so nothing is silently
    filed under a "General" workspace the person did not choose. */
    if workspace.is_empty() {
        workspace = state.paths.root().to_string_lossy().to_string();
    }

    let session = {
        let store = state.sessions.read().await;
        match store.create(
            request.title.as_deref().unwrap_or_default(),
            &workspace,
            request.model.clone(),
            request.effort.clone(),
            request.engine.unwrap_or_default(),
        ) {
            Ok(session) => session,
            Err(err) => {
                return (
                    StatusCode::BAD_REQUEST,
                    Json(json!({ "ok": false, "error": err.to_string() })),
                )
                    .into_response()
            }
        }
    };

    (
        StatusCode::OK,
        Json(json!({ "ok": true, "session": session })),
    )
        .into_response()
}

/// One conversation, with its transcript.
async fn get_session(State(state): State<SharedState>, Path(id): Path<String>) -> Response {
    let store = state.sessions.read().await;
    match store.get(&id) {
        Some(session) => (
            StatusCode::OK,
            Json(json!({ "ok": true, "session": session })),
        )
            .into_response(),
        None => (
            StatusCode::NOT_FOUND,
            Json(json!({ "ok": false, "error": "that conversation does not exist" })),
        )
            .into_response(),
    }
}

#[derive(Debug, Deserialize)]
struct SessionMessageRequest {
    /// `user` or `assistant`.
    role: String,
    content: String,
}

/// Add a message to a conversation.
async fn append_session_message(
    State(state): State<SharedState>,
    Path(id): Path<String>,
    Json(request): Json<SessionMessageRequest>,
) -> Response {
    let store = state.sessions.read().await;
    if let Err(err) = store.append_message(&id, &request.role, &request.content) {
        return (
            StatusCode::NOT_FOUND,
            Json(json!({ "ok": false, "error": err.to_string() })),
        )
            .into_response();
    }
    Json(json!({ "ok": true })).into_response()
}

/// Remove a conversation.
async fn remove_session(State(state): State<SharedState>, Path(id): Path<String>) -> Response {
    let store = state.sessions.read().await;
    let removed = store.remove(&id);
    Json(json!({ "ok": removed })).into_response()
}

#[derive(Debug, Deserialize)]
struct UpdateSessionRequest {
    #[serde(default)]
    title: Option<String>,
    #[serde(default)]
    pinned: Option<bool>,
    /// What the person has typed but not sent.
    #[serde(default)]
    draft: Option<String>,
    /// The folder the conversation works in.
    #[serde(default)]
    workspace: Option<String>,
}

/// Rename a conversation, pin it, keep its draft, bind it to a workspace,
/// or any of them.
///
/// Only the fields that are present change, so a rename cannot unpin a
/// conversation by accident.
async fn update_session(
    State(state): State<SharedState>,
    Path(id): Path<String>,
    Json(request): Json<UpdateSessionRequest>,
) -> Response {
    if request.title.is_none()
        && request.pinned.is_none()
        && request.draft.is_none()
        && request.workspace.is_none()
    {
        return (
            StatusCode::BAD_REQUEST,
            Json(json!({ "ok": false, "error": "nothing to change" })),
        )
            .into_response();
    }

    let store = state.sessions.read().await;
    let mut session = match store.get(&id) {
        Some(session) => session,
        None => {
            return (
                StatusCode::NOT_FOUND,
                Json(json!({ "ok": false, "error": "that conversation does not exist" })),
            )
                .into_response()
        }
    };

    if let Some(title) = request.title.as_deref() {
        match store.rename(&id, title) {
            Ok(renamed) => session = renamed,
            Err(err) => {
                return (
                    StatusCode::BAD_REQUEST,
                    Json(json!({ "ok": false, "error": err.to_string() })),
                )
                    .into_response()
            }
        }
    }
    if let Some(pinned) = request.pinned {
        match store.set_pinned(&id, pinned) {
            Ok(pinned) => session = pinned,
            Err(err) => {
                return (
                    StatusCode::BAD_REQUEST,
                    Json(json!({ "ok": false, "error": err.to_string() })),
                )
                    .into_response()
            }
        }
    }
    if let Some(draft) = request.draft.as_deref() {
        match store.set_draft(&id, draft) {
            Ok(saved) => session = saved,
            Err(err) => {
                return (
                    StatusCode::BAD_REQUEST,
                    Json(json!({ "ok": false, "error": err.to_string() })),
                )
                    .into_response()
            }
        }
    }
    if let Some(workspace) = request.workspace.as_deref() {
        match store.set_workspace(&id, workspace) {
            Ok(bound) => session = bound,
            Err(err) => {
                return (
                    StatusCode::BAD_REQUEST,
                    Json(json!({ "ok": false, "error": err.to_string() })),
                )
                    .into_response()
            }
        }
    }

    (
        StatusCode::OK,
        Json(json!({ "ok": true, "session": session })),
    )
        .into_response()
}

/// The provider state the OpenCode sidecar needs.
struct SidecarProviderState {
    providers: Vec<xeloxy_core::ProviderDefinition>,
    models: Vec<xeloxy_core::ModelDefinition>,
    connected: Vec<String>,
    provider_env: Vec<(String, String)>,
    probe_model: Option<(String, String)>,
}

/// Read the sidecar's provider state from the registry.
fn sidecar_provider_state(registry: &xeloxy_router::ProviderRegistry) -> SidecarProviderState {
    let connected: Vec<String> = registry
        .connected()
        .into_iter()
        .map(|provider| provider.definition.id)
        .collect();
    let provider_env =
        crate::engine_config::provider_env(registry.catalog(), &connected, &|id: &str| {
            registry.api_key(id)
        });
    let probe_model = registry
        .connected_models()
        .first()
        .map(|model| model.api_model());
    SidecarProviderState {
        providers: registry.catalog().to_vec(),
        models: registry.models().to_vec(),
        connected,
        provider_env,
        probe_model,
    }
}

/// Give the sidecar the current provider state.
///
/// The configuration, the provider environment and the readiness probe are
/// one state. Changing only one of them leaves the sidecar serving a
/// provider that XELOXY has disconnected, or probing a model whose key is
/// gone.
async fn apply_sidecar_provider_state(
    state: &SharedState,
    providers: &SidecarProviderState,
) -> Result<(), String> {
    // Rig uses the same provider state as the sidecar. A request proved
    // against the old credential or model list is no longer evidence.
    state.rig_readiness.invalidate().await;
    crate::engine_config::write(
        &state.paths,
        &providers.providers,
        &providers.models,
        &providers.connected,
    )
    .map_err(|err| format!("the sidecar configuration could not be written: {err}"))?;
    state
        .engine
        .set_provider_env(providers.provider_env.clone())
        .await;
    match &providers.probe_model {
        Some((provider_id, model_id)) => {
            state
                .engine
                .set_probe_model(provider_id.clone(), model_id.clone())
                .await;
        }
        None => state.engine.clear_probe_model().await,
    }
    Ok(())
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
    // The id is resolved before a credential is touched. A display name is
    // not an id, and a failed lookup must not leave a secret behind.
    let definition = {
        let router = state.router.read().await;
        router.registry().provider(&request.id).cloned()
    };
    let Some(definition) = definition else {
        return (
            StatusCode::NOT_FOUND,
            Json(json!({ "ok": false, "error": format!("unknown provider `{}`", request.id) })),
        )
            .into_response();
    };

    // The key is written to the vault first, so it survives a restart and is
    // never held in the browser or in the config file.
    let mut stored = false;
    if let Some(key) = request.key.as_ref().filter(|key| !key.trim().is_empty()) {
        if let Some(entry) = definition
            .env_key
            .as_deref()
            .map(xeloxy_router::registry::credential_name)
        {
            match state
                .vault
                .store(&entry, key, xeloxy_security::CredentialKind::ProviderApiKey)
            {
                Ok(info) => {
                    stored = true;
                    state.audit.record(
                        xeloxy_security::AuditKind::Credential,
                        format!("credential stored for `{}`", request.id),
                        None,
                        None,
                        Some("stored"),
                        serde_json::json!({
                            "provider": request.id,
                            "entry": info.name,
                        }),
                    );
                }
                Err(err) => {
                    tracing::warn!(
                        target: "xeloxy::ui",
                        "storing the credential for `{}` failed: {err}",
                        request.id
                    );
                    return (
                        StatusCode::BAD_REQUEST,
                        Json(json!({
                            "ok": false,
                            "error": "the credential could not be stored, so the provider was not connected",
                        })),
                    )
                        .into_response();
                }
            }
        }
    }

    let mut router = state.router.write().await;
    let connected = match router
        .registry_mut()
        .connect_family(&request.id, request.key)
    {
        Ok(providers) => providers,
        Err(err) => {
            return (
                StatusCode::NOT_FOUND,
                Json(json!({ "ok": false, "error": err.to_string() })),
            )
                .into_response();
        }
    };
    let provider = connected
        .iter()
        .find(|provider| provider.definition.id == request.id)
        .cloned()
        .expect("the requested provider is in its credential family");

    // A fresh credential deserves a fresh start: an open circuit from the
    // old credential must not keep blocking the provider.
    for connected in &connected {
        router.breakers_mut().reset(&connected.definition.id);
    }
    state.bus.publish(AppEvent::Status {
        message: format!("Provider `{}` connected", provider.definition.name),
    });

    // A local runtime knows which models it really has, so the catalogue is
    // refreshed from the runtime instead of offering model names that were
    // never installed.
    let discovered = if provider.definition.is_local() {
        discover_local_models(&mut router, &provider.definition).await
    } else {
        Vec::new()
    };

    // A provider that is not in the curated catalogue is asked which models
    // it serves, so the manual picker can offer them.
    let gateway_models = if !provider.definition.is_local()
        && !router
            .registry()
            .models()
            .iter()
            .any(|model| model.provider_id == provider.definition.id)
    {
        let key = router.registry().api_key(&provider.definition.id);
        let client = xeloxy_router::ProviderClient::new(&provider.definition, key.clone());
        match client.list_model_details().await {
            Ok(models) => xeloxy_router::register_gateway_models(
                router.registry_mut(),
                &provider.definition.id,
                &models,
            ),
            Err(err) => {
                tracing::info!(
                    target: "xeloxy",
                    "model discovery for `{}` did not work: {err}",
                    provider.definition.id
                );
                0
            }
        }
    } else {
        0
    };

    // The sidecar is given the provider keys through the environment, so a
    // provider that is connected now needs the sidecar to start again with
    // the key in hand. The configuration, environment and readiness probe
    // are changed together.
    let sidecar = sidecar_provider_state(router.registry());
    drop(router);
    if let Err(err) = apply_sidecar_provider_state(&state, &sidecar).await {
        tracing::warn!(target: "xeloxy::ui", "{err}");
        return (
            StatusCode::INTERNAL_SERVER_ERROR,
            Json(json!({
                "ok": false,
                "error": err,
                "provider_connected": true,
            })),
        )
            .into_response();
    }
    let engine = state.engine.clone();
    tokio::spawn(async move {
        if let Err(err) = engine.restart().await {
            tracing::warn!(
                target: "xeloxy::ui",
                "the sidecar did not start again after the provider was connected: {err}"
            );
        }
    });

    (
        StatusCode::OK,
        Json(json!({
            "ok": true,
            "provider": provider,
            "connected_providers": connected,
            "discovered_models": discovered,
            "gateway_models": gateway_models,
            "credential_stored": stored,
        })),
    )
        .into_response()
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

/// The models a local runtime really has.
///
/// The runtime is the authority. A model that is not installed is not
/// offered, and a runtime that is not running is reported as not running
/// rather than as an empty list, so the interface can say which of the two
/// it is.
async fn local_models(
    State(state): State<SharedState>,
    Query(query): Query<LocalDiscoveryRequest>,
) -> Response {
    let definition = {
        let router = state.router.read().await;
        router.registry().provider(&query.id).cloned()
    };
    let Some(definition) = definition else {
        return (
            StatusCode::NOT_FOUND,
            Json(json!({ "ok": false, "error": format!("unknown provider `{}`", query.id) })),
        )
            .into_response();
    };

    /* The budget for local models comes from the hardware profile, which is
    detected once and then reused. */
    let budget_mb = xeloxy_hal::cached_profile().local_model_vram_budget_mb;

    match xeloxy_router::discover_ollama_models(&definition.base_url).await {
        Ok(models) => {
            let listed: Vec<Value> = models
                .iter()
                .map(|model| {
                    let mut entry = serde_json::to_value(model).unwrap_or_else(|_| json!({}));
                    if let Some(object) = entry.as_object_mut() {
                        object.insert(
                            "fits".to_string(),
                            json!(fits_local_budget(model.size_bytes, budget_mb)),
                        );
                    }
                    entry
                })
                .collect();
            (
                StatusCode::OK,
                Json(json!({
                    "ok": true,
                    "provider": definition.id,
                    "running": true,
                    "models": listed,
                    "vram_budget_mb": budget_mb,
                    "reason": "",
                })),
            )
                .into_response()
        }
        Err(err) => (
            StatusCode::OK,
            Json(json!({
                "ok": true,
                "provider": definition.id,
                "running": false,
                "models": [],
                "vram_budget_mb": budget_mb,
                "reason": err.to_string(),
            })),
        )
            .into_response(),
    }
}

/// Whether a model of this size fits in the budget for local models.
///
/// The budget already leaves room for the avatar and for the system, so a
/// model that fits in it leaves room for the rest of the app as well.
fn fits_local_budget(size_bytes: u64, budget_mb: u32) -> bool {
    if budget_mb == 0 {
        /* A machine with no measured budget is not a machine that can say no. */
        return true;
    }
    size_bytes <= u64::from(budget_mb) * 1024 * 1024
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
    let (definition, family) = {
        let router = state.router.read().await;
        let definition = router.registry().provider(&request.id).cloned();
        let family = router.registry().credential_family(&request.id);
        (definition, family)
    };
    let Some(definition) = definition else {
        return (
            StatusCode::NOT_FOUND,
            Json(json!({ "ok": false, "error": format!("unknown provider `{}`", request.id) })),
        )
            .into_response();
    };
    if family.is_empty() {
        return (
            StatusCode::NOT_FOUND,
            Json(json!({ "ok": false, "error": format!("unknown provider `{}`", request.id) })),
        )
            .into_response();
    }

    // An environment credential belongs to the process, not to this
    // profile. The app cannot remove it, so saying it disconnected would be
    // a promise that the next start would break.
    if definition
        .env_key
        .as_deref()
        .is_some_and(xeloxy_core::has_env)
    {
        return (
            StatusCode::CONFLICT,
            Json(json!({
                "ok": false,
                "error": format!(
                    "`{}` is managed by the `{}` environment variable. Remove or change that environment variable before disconnecting it here.",
                    definition.name,
                    definition.env_key.as_deref().unwrap_or_default(),
                ),
            })),
        )
            .into_response();
    }

    // The stored credential goes with the connection, so a disconnected
    // provider does not come back on the next start. One shared entry is
    // removed once for the whole family.
    let entry = definition
        .env_key
        .as_deref()
        .map(xeloxy_router::registry::credential_name);
    let mut credential_removed = false;
    if let Some(entry) = entry {
        match state.vault.delete(&entry) {
            Ok(removed) => {
                credential_removed = removed;
                if removed {
                    state.audit.record(
                        xeloxy_security::AuditKind::Credential,
                        format!("credential removed for `{}`", request.id),
                        None,
                        None,
                        Some("removed"),
                        serde_json::json!({ "provider": request.id }),
                    );
                }
            }
            Err(err) => {
                tracing::warn!(
                    target: "xeloxy::ui",
                    "removing the credential for `{}` failed: {err}",
                    request.id
                );
                return (
                    StatusCode::INTERNAL_SERVER_ERROR,
                    Json(json!({
                        "ok": false,
                        "error": "the stored credential could not be removed, so the provider was left connected",
                    })),
                )
                    .into_response();
            }
        }
    }

    let mut router = state.router.write().await;
    let disconnected = match router.registry_mut().disconnect_family(&request.id) {
        Ok(providers) => providers,
        Err(err) => {
            return (
                StatusCode::NOT_FOUND,
                Json(json!({ "ok": false, "error": err.to_string() })),
            )
                .into_response();
        }
    };
    for provider_id in &disconnected {
        router.breakers_mut().reset(provider_id);
    }
    state.bus.publish(AppEvent::Status {
        message: format!("Provider `{}` disconnected", definition.name),
    });

    // The sidecar's configuration, environment and readiness probe have to
    // forget the provider as well. Otherwise the old key stays in the child
    // process and the provider is still offered until the next restart.
    let sidecar = sidecar_provider_state(router.registry());
    drop(router);
    if let Err(err) = apply_sidecar_provider_state(&state, &sidecar).await {
        tracing::warn!(target: "xeloxy::ui", "{err}");
        return (
            StatusCode::INTERNAL_SERVER_ERROR,
            Json(json!({
                "ok": false,
                "error": err,
                "disconnected": true,
            })),
        )
            .into_response();
    }
    let engine = state.engine.clone();
    tokio::spawn(async move {
        if let Err(err) = engine.restart().await {
            tracing::warn!(
                target: "xeloxy::ui",
                "the sidecar did not start again after the provider was disconnected: {err}"
            );
        }
    });

    (
        StatusCode::OK,
        Json(json!({
            "ok": true,
            "credential_removed": credential_removed,
            "disconnected": disconnected,
        })),
    )
        .into_response()
}

/// The approval requests waiting for an answer.
async fn list_approvals(State(state): State<SharedState>) -> Json<Value> {
    let pending = crate::approval_bridge::pending(&state.approvals);
    Json(json!({
        "pending": pending,
        "count": pending.len(),
    }))
}

#[derive(Debug, Deserialize)]
struct ApprovalAnswerRequest {
    /// `once`, `always` or `reject`.
    answer: String,
}

/// Answer one approval request.
async fn answer_approval(
    State(state): State<SharedState>,
    Path(id): Path<String>,
    Json(request): Json<ApprovalAnswerRequest>,
) -> Response {
    let answer = match request.answer.trim().to_ascii_lowercase().as_str() {
        "once" => xeloxy_security::ApprovalAnswer::Once,
        "always" => xeloxy_security::ApprovalAnswer::Always,
        "reject" | "deny" => xeloxy_security::ApprovalAnswer::Reject,
        other => return (
            StatusCode::BAD_REQUEST,
            Json(json!({
                "ok": false,
                "error": format!("`{other}` is not an answer. Use `once`, `always` or `reject`."),
            })),
        )
            .into_response(),
    };

    match state.approvals.answer(&id, answer) {
        xeloxy_security::AnswerOutcome::Answered => {
            (StatusCode::OK, Json(json!({ "ok": true }))).into_response()
        }
        xeloxy_security::AnswerOutcome::Abandoned => (
            StatusCode::CONFLICT,
            Json(json!({
                "ok": false,
                "error": "that request was left over from a previous run. The work it belonged to is no longer running, so there is nothing to answer.",
            })),
        )
            .into_response(),
        xeloxy_security::AnswerOutcome::NotPending => (
            StatusCode::NOT_FOUND,
            Json(json!({
                "ok": false,
                "error": "that request is no longer waiting for an answer",
            })),
        )
            .into_response(),
    }
}

/// Put an abandoned request away.
///
/// A request that was left over from a previous run cannot be answered,
/// but the person can still clear it from the list.
async fn dismiss_approval(State(state): State<SharedState>, Path(id): Path<String>) -> Response {
    if state.approvals.dismiss(&id) {
        (StatusCode::OK, Json(json!({ "ok": true }))).into_response()
    } else {
        (
            StatusCode::NOT_FOUND,
            Json(json!({
                "ok": false,
                "error": "that request is not on the list",
            })),
        )
            .into_response()
    }
}

#[derive(Debug, Deserialize)]
struct GrantQuery {
    /// The project the grants belong to.
    #[serde(default)]
    project: Option<String>,
}

/// The capabilities allowed for a project.
async fn list_grants(
    State(state): State<SharedState>,
    Query(query): Query<GrantQuery>,
) -> Json<Value> {
    let project = query
        .project
        .unwrap_or_else(|| state.paths.root().to_string_lossy().to_string());
    Json(json!({
        "project": project,
        "grants": crate::approval_bridge::grants(&state.approvals, &project),
    }))
}

#[derive(Debug, Deserialize)]
struct RevokeRequest {
    /// The project the grant belongs to.
    ///
    /// The profile root when it is not named, which is where the grants
    /// the person gave in this profile live.
    #[serde(default)]
    project: Option<String>,
    /// The capability to withdraw.
    capability: String,
}

/// Withdraw a grant.
///
/// The sidecar remembers an "always" answer itself, so the grant is
/// withdrawn there as well. When the sidecar cannot be reached, the
/// answer says so, because the next matching request would still be
/// allowed without asking.
async fn revoke_grant(
    State(state): State<SharedState>,
    Json(request): Json<RevokeRequest>,
) -> Response {
    let capability = match xeloxy_security::Capability::parse(request.capability.trim()) {
        Some(capability) => capability,
        None => {
            return (
                StatusCode::BAD_REQUEST,
                Json(json!({
                    "ok": false,
                    "error": format!("`{}` is not a capability.", request.capability),
                })),
            )
                .into_response()
        }
    };
    let project = request
        .project
        .unwrap_or_else(|| state.paths.root().to_string_lossy().to_string());
    let removed = state.approvals.revoke(&project, capability);

    let sidecar = match xeloxy_engine::dispatcher_for(&state.engine) {
        Ok(dispatcher) => {
            crate::approval_bridge::revoke_in_sidecar(dispatcher.client(), &project, capability)
                .await
        }
        // The sidecar is not running, so it has no memory of the grant.
        Err(_) => crate::approval_bridge::SidecarRevocation::NothingToClear,
    };

    (
        StatusCode::OK,
        Json(json!({ "ok": removed, "sidecar": sidecar })),
    )
        .into_response()
}

async fn voices(State(state): State<SharedState>) -> Json<Value> {
    let router = state.router.read().await;
    let discovered = state.voice.discover_all(router.registry()).await;
    let config = state.config.read().await.clone();
    let chosen = match config.voice_mode {
        xeloxy_core::VoiceMode::Manual => config.preferred_voice_brain.as_deref(),
        _ => None,
    };
    let selection =
        xeloxy_voice::select_voice_stack_with_brain(router.registry(), &discovered, chosen);
    Json(json!({
        "voices": discovered,
        "selection": selection,
        "voice_mode": config.voice_mode,
        "preferred_voice_brain": config.preferred_voice_brain,
    }))
}

#[derive(Debug, Deserialize)]
struct VoiceBrainRequest {
    /// The model that answers out loud. Empty means the app picks it.
    #[serde(default)]
    model: Option<String>,
}

/// `POST /api/voice/brain`
///
/// The model that answers out loud is chosen here and kept in the app's own
/// configuration, so it comes back on the next start.
async fn set_voice_brain(
    State(state): State<SharedState>,
    Json(request): Json<VoiceBrainRequest>,
) -> Response {
    let choice = request
        .model
        .as_deref()
        .map(str::trim)
        .filter(|model| !model.is_empty())
        .map(str::to_string);

    /* A model that cannot answer out loud is refused here, so the choice
    cannot be saved and then fail on the next spoken reply. */
    if let Some(id) = choice.as_deref() {
        let router = state.router.read().await;
        let usable = router.registry().models().iter().any(|model| {
            model.id == id
                && model.voice_capable
                && router.registry().is_connected(&model.provider_id)
        });
        if !usable {
            return (
                StatusCode::BAD_REQUEST,
                Json(json!({
                    "ok": false,
                    "error": "that model cannot answer out loud, or its provider is not connected",
                })),
            )
                .into_response();
        }
    }

    let saved = {
        let mut config = state.config.write().await;
        config.voice_mode = if choice.is_some() {
            xeloxy_core::VoiceMode::Manual
        } else {
            xeloxy_core::VoiceMode::AutoBest
        };
        config.preferred_voice_brain = choice.clone();
        config.clone()
    };
    if let Err(err) = saved.save(&state.paths) {
        tracing::warn!(target: "xeloxy::ui", "saving the voice brain failed: {err}");
    }

    let router = state.router.read().await;
    let discovered = state.voice.discover_all(router.registry()).await;
    let selection = xeloxy_voice::select_voice_stack_with_brain(
        router.registry(),
        &discovered,
        saved.preferred_voice_brain.as_deref(),
    );
    (
        StatusCode::OK,
        Json(json!({
            "ok": true,
            "voice_mode": saved.voice_mode,
            "preferred_voice_brain": saved.preferred_voice_brain,
            "selection": selection,
        })),
    )
        .into_response()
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

/// The capability hub, with the approval gate attached.
///
/// Every tool call goes through the hub, and the hub asks the shared gate
/// before a call that needs approval runs. A hub without a gate refuses
/// those calls, so the gate is attached wherever the hub is built.
pub fn capability_hub(state: &SharedState, project: &str) -> xeloxy_mcp::CapabilityHub {
    xeloxy_mcp::CapabilityHub::new((*state.mcp).clone(), state.paths.skills_dir())
        .with_gate(std::sync::Arc::clone(&state.approvals)
            as std::sync::Arc<dyn xeloxy_security::ApprovalGate>)
        .with_permissions(xeloxy_security::PermissionSet::default_agent())
        .with_project(project.to_string())
}

/// The skills the profile holds, with the state the person gave them.
///
/// The list says whether a skill is on, where it applies and whether it
/// still needs the person's approval, so the screen can show the truth
/// rather than a list of folders.
async fn skills(State(state): State<SharedState>) -> Json<Value> {
    let hub = capability_hub(&state, &state.paths.root().to_string_lossy());
    let saved = crate::skill_state::SkillState::load(&crate::skill_state::state_path(&state.paths))
        .unwrap_or_default();
    match hub.list_skills() {
        Ok(list) => {
            let skills: Vec<Value> = list
                .into_iter()
                .map(|skill| {
                    let entry = saved.skills.get(&skill.name);
                    let enabled = entry.map(|entry| entry.enabled).unwrap_or(true);
                    let scope = entry
                        .map(|entry| entry.scope.clone())
                        .filter(|scope| !scope.is_empty())
                        .unwrap_or_else(|| crate::skill_state::ALL_WORKSPACES.to_string());
                    let approved = entry.map(|entry| entry.reviewed).unwrap_or(false);
                    let mut value = serde_json::to_value(&skill).unwrap_or_else(|_| json!({}));
                    if let Some(object) = value.as_object_mut() {
                        object.insert("enabled".to_string(), json!(enabled));
                        object.insert("scope".to_string(), json!(scope));
                        object.insert("approved".to_string(), json!(approved));
                        object.insert(
                            "active".to_string(),
                            json!(enabled && (skill.reviewed || approved)),
                        );
                    }
                    value
                })
                .collect();
            Json(json!({ "skills": skills }))
        }
        Err(err) => Json(json!({ "skills": [], "error": err.to_string() })),
    }
}

#[derive(Debug, Deserialize)]
struct SkillCreateRequest {
    name: String,
    #[serde(default)]
    description: String,
    #[serde(default)]
    instructions: String,
    #[serde(default)]
    scope: String,
}

/// Put a value into YAML as a quoted string.
///
/// A value that carries a newline or a colon would otherwise change the
/// shape of the frontmatter. The frontmatter is what says what a skill is
/// and what it is allowed to do, so a name must not be able to add a key
/// of its own.
fn yaml_string(value: &str) -> String {
    let mut out = String::with_capacity(value.len() + 2);
    out.push('"');
    for ch in value.chars() {
        match ch {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            _ => out.push(ch),
        }
    }
    out.push('"');
    out
}

/// Write a new skill into the profile as a real SKILL.md. The name becomes
/// the folder name, kept to safe characters so it cannot leave the skills
/// directory. An existing skill is never overwritten.
async fn skill_create(
    State(state): State<SharedState>,
    Json(request): Json<SkillCreateRequest>,
) -> Response {
    let name = request.name.trim();
    if name.is_empty() {
        return (
            StatusCode::BAD_REQUEST,
            Json(json!({ "ok": false, "error": "A skill needs a name." })),
        )
            .into_response();
    }
    let folder_name: String = name
        .chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() || c == '-' || c == '_' {
                c
            } else {
                '-'
            }
        })
        .collect();
    let dir = state.paths.skills_dir().join(&folder_name);
    let file = dir.join("SKILL.md");
    if file.exists() {
        return (
            StatusCode::CONFLICT,
            Json(json!({ "ok": false, "error": "A skill with that name already exists." })),
        )
            .into_response();
    }
    let body = if request.instructions.trim().is_empty() {
        format!("# {name}")
    } else {
        request.instructions
    };
    let text = format!(
        "---\nname: {}\ndescription: {}\nscope: {}\n---\n\n{body}\n",
        yaml_string(name),
        yaml_string(request.description.trim()),
        yaml_string(request.scope.trim())
    );
    if let Err(err) = std::fs::create_dir_all(&dir) {
        return (
            StatusCode::INTERNAL_SERVER_ERROR,
            Json(json!({ "ok": false, "error": err.to_string() })),
        )
            .into_response();
    }
    if let Err(err) = std::fs::write(&file, &text) {
        return (
            StatusCode::INTERNAL_SERVER_ERROR,
            Json(json!({ "ok": false, "error": err.to_string() })),
        )
            .into_response();
    }
    (
        StatusCode::CREATED,
        Json(json!({ "ok": true, "name": name })),
    )
        .into_response()
}

/// The mutable state of the skills, as the interface sees it.
async fn skill_state_show(State(state): State<SharedState>) -> Json<Value> {
    let saved = crate::skill_state::SkillState::load(&crate::skill_state::state_path(&state.paths))
        .unwrap_or_default();
    Json(serde_json::to_value(saved).unwrap_or_else(|_| json!({ "skills": {} })))
}

#[derive(Debug, Deserialize)]
struct SkillStateRequest {
    name: String,
    #[serde(default)]
    enabled: Option<bool>,
    #[serde(default)]
    scope: Option<String>,
    #[serde(default)]
    used: Option<u64>,
    /// Whether the person approves this skill.
    ///
    /// A skill that was imported or generated is not used until this is
    /// set. Approving it is the person's decision, so it is never set by
    /// anything else.
    #[serde(default)]
    reviewed: Option<bool>,
}

/// Change one skill's state. Only the fields present are changed.
async fn skill_state_save(
    State(state): State<SharedState>,
    Json(request): Json<SkillStateRequest>,
) -> Response {
    let name = request.name.trim();
    if name.is_empty() {
        return (
            StatusCode::BAD_REQUEST,
            Json(json!({ "ok": false, "error": "A skill needs a name." })),
        )
            .into_response();
    }
    let path = crate::skill_state::state_path(&state.paths);
    let mut saved = match crate::skill_state::SkillState::load(&path) {
        Ok(state) => state,
        Err(err) => {
            return (
                StatusCode::INTERNAL_SERVER_ERROR,
                Json(json!({ "ok": false, "error": err.to_string() })),
            )
                .into_response()
        }
    };
    let entry = saved.entry(name);
    if let Some(enabled) = request.enabled {
        entry.enabled = enabled;
    }
    if let Some(scope) = request.scope {
        entry.scope = scope;
    }
    if let Some(used) = request.used {
        entry.used = used;
    }
    if let Some(reviewed) = request.reviewed {
        entry.reviewed = reviewed;
    }
    if let Err(err) = saved.save(&path) {
        return (
            StatusCode::INTERNAL_SERVER_ERROR,
            Json(json!({ "ok": false, "error": err.to_string() })),
        )
            .into_response();
    }
    (StatusCode::OK, Json(json!({ "ok": true }))).into_response()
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
struct ChatBody {
    /// What the user typed.
    message: String,
    /// The conversation the message belongs to.
    #[serde(default)]
    conversation: Option<String>,
    /// A model id (`provider/model`) for this message only.
    #[serde(default)]
    model: Option<String>,
    /// A reasoning effort for this message only.
    #[serde(default)]
    effort: Option<String>,
    /// The engine choice for this message.
    #[serde(default)]
    engine: Option<String>,
    /// A caller-chosen id, so live fragments match the reply that finishes.
    #[serde(default)]
    run_id: Option<String>,
    /// A frame from the camera, base64 encoded.
    #[serde(default)]
    image: Option<String>,
    /// The capture session the frame came from.
    ///
    /// The consent that covers the frame belongs to that session, so the
    /// backend is told which one it is.
    #[serde(default)]
    capture_session: Option<String>,
    /// The workspace the work is in.
    ///
    /// It decides which skills may be used and what an approval covers.
    #[serde(default)]
    workspace: Option<String>,
    /// How the message should enter the conversation.
    #[serde(default)]
    delivery: Option<Delivery>,
}

/// A request to stop a message that is in flight.
#[derive(Debug, Deserialize)]
struct ChatCancelBody {
    /// The conversation whose run should stop.
    conversation: String,
}

/// Stop the message that is running in a conversation.
///
/// The stop reaches the run that is actually working, so the engine stops
/// working on it instead of finishing into the void. A conversation with no
/// run in flight is not an error: there is simply nothing to stop.
async fn chat_cancel(
    State(state): State<SharedState>,
    Json(request): Json<ChatCancelBody>,
) -> Response {
    let conversation = request.conversation.trim();
    if conversation.is_empty() {
        return (
            StatusCode::BAD_REQUEST,
            Json(json!({ "ok": false, "error": "the conversation is missing" })),
        )
            .into_response();
    }
    let stopped = crate::followups::stop_conversation(&state, conversation, None).await;
    Json(json!({ "ok": true, "stopped": stopped })).into_response()
}

/// Send a message and get the answer.
///
/// The engine that answered is part of the answer, so the user can see
/// which engine served the message and why.
async fn chat(State(state): State<SharedState>, Json(request): Json<ChatBody>) -> Response {
    let request = crate::chat::ChatRequest {
        message: request.message,
        conversation: request.conversation,
        model: request.model,
        effort: request.effort,
        engine: request.engine,
        run_id: request.run_id,
        image: request.image,
        capture_session: request.capture_session,
        workspace: request.workspace,
        delivery: request.delivery.unwrap_or_default(),
    };

    match crate::chat::handle(&state, request).await {
        Ok(reply) => (StatusCode::OK, Json(json!({ "ok": true, "reply": reply }))).into_response(),
        Err(err) => {
            let status = match err {
                crate::chat::ChatError::Empty => StatusCode::BAD_REQUEST,
                crate::chat::ChatError::NoModel(_) => StatusCode::SERVICE_UNAVAILABLE,
                // The model is there and working; the request asked for
                // something it does not take.
                crate::chat::ChatError::Effort(_) => StatusCode::BAD_REQUEST,
                // The picture cannot be sent, for the same reason.
                crate::chat::ChatError::Vision(_) => StatusCode::BAD_REQUEST,
                crate::chat::ChatError::Engine(_) => StatusCode::BAD_GATEWAY,
                crate::chat::ChatError::Store(_) => StatusCode::INTERNAL_SERVER_ERROR,
            };
            (
                status,
                Json(json!({ "ok": false, "error": err.to_string() })),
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
