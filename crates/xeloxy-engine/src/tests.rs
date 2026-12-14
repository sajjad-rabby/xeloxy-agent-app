//! Engine crate tests.

use std::sync::Arc;
use std::time::Duration;

use xeloxy_core::EventBus;

use crate::client::{extract_reply, EngineClient};
use crate::config::{engine_file_name, EngineConfig};
use crate::events::{parse_sse_block, parse_sse_line};
use crate::readiness::Readiness;
use crate::supervisor::{
    backoff_delays, free_port, is_usable_env_value, port_is_taken, EngineSupervisor,
};

#[test]
fn an_environment_value_with_a_nul_byte_is_refused() {
    assert!(is_usable_env_value("nvapi-plain-value"));
    assert!(!is_usable_env_value("nvapi-wide\u{0}value"));
    assert!(!is_usable_env_value("\u{0}"));
}

#[test]
fn sse_line_parsing_handles_event_and_data() {
    let event = parse_sse_line("event: message").expect("event");
    assert_eq!(event.event.as_deref(), Some("message"));

    let data = parse_sse_line("data: {\"type\":\"x\"}").expect("data");
    assert_eq!(data.data, "{\"type\":\"x\"}");

    assert!(parse_sse_line(": keep-alive").is_none());
    assert!(parse_sse_line("").is_none());
    assert!(parse_sse_line("id: 12").is_none());
}

#[test]
fn sse_block_joins_multiline_data() {
    let block = "event: step\ndata: line one\ndata: line two";
    let event = parse_sse_block(block).expect("block");
    assert_eq!(event.event.as_deref(), Some("step"));
    assert_eq!(event.data, "line one\nline two");
}

#[test]
fn backoff_grows_and_caps() {
    let delays = backoff_delays(8);
    assert_eq!(delays[0], Duration::from_millis(500));
    assert_eq!(delays[1], Duration::from_millis(1000));
    assert_eq!(delays[2], Duration::from_millis(2000));
    assert!(delays.iter().all(|d| *d <= Duration::from_secs(30)));
    assert_eq!(delays.last().copied(), Some(Duration::from_secs(30)));
}

#[test]
fn config_resolves_a_binary() {
    let config = EngineConfig {
        binary: Some("C:/fake/opencode.exe".into()),
        ..Default::default()
    };
    assert_eq!(
        config.resolve_binary().as_deref(),
        Some("C:/fake/opencode.exe")
    );

    // Auto-detection is resolved against a program folder that holds the
    // engine the installer shipped, so the test proves the search order
    // rather than what happens to be installed on the machine running it.
    //
    // Asserting that *this* machine has an engine on its path made the
    // test pass on a developer workstation and fail on a clean CI runner,
    // which has no engine installed. The search order is the contract; the
    // contents of the host's path are not.
    let dir = tempfile::tempdir().unwrap();
    let engine_dir = dir.path().join("engine");
    std::fs::create_dir_all(&engine_dir).unwrap();
    let engine = engine_dir.join(engine_file_name());
    std::fs::write(&engine, b"engine").unwrap();

    let auto = EngineConfig::default();
    assert_eq!(
        auto.resolve_binary_from(Some(dir.path())).as_deref(),
        Some(engine.to_string_lossy().as_ref())
    );
}

#[test]
fn base_url_is_built_from_host_and_port() {
    let config = EngineConfig {
        port: 4096,
        hostname: "127.0.0.1".into(),
        ..Default::default()
    };
    assert_eq!(config.base_url(), "http://127.0.0.1:4096");
}

#[test]
fn supervisor_starts_stopped() {
    let supervisor = EngineSupervisor::new(EngineConfig::default(), EventBus::new(16));
    assert_eq!(supervisor.readiness(), Readiness::Stopped);
    assert_eq!(supervisor.base_url(), "http://127.0.0.1:4096");
    assert!(supervisor.pid().is_none());
}

#[tokio::test]
async fn a_stopped_supervisor_does_not_start_again() {
    let supervisor = EngineSupervisor::new(
        EngineConfig {
            // The binary does not exist. A start that got as far as
            // resolving it would fail with an error, so a clean result
            // proves the stop was honoured before the binary was looked
            // at.
            binary: Some("C:/fake/opencode-does-not-exist.exe".into()),
            ..Default::default()
        },
        EventBus::new(16),
    );

    supervisor.stop().await.expect("the stop succeeds");

    let started = supervisor.start().await;
    assert!(started.is_ok(), "a stopped supervisor must not start again");
    assert!(supervisor.pid().is_none(), "no child may be left behind");
}

#[tokio::test]
async fn the_watch_loop_gives_up_after_a_stop() {
    let supervisor = Arc::new(EngineSupervisor::new(
        EngineConfig {
            binary: Some("C:/fake/opencode-does-not-exist.exe".into()),
            heartbeat_ms: 20,
            ..Default::default()
        },
        EventBus::new(16),
    ));

    let watcher = {
        let supervisor = Arc::clone(&supervisor);
        tokio::spawn(async move { supervisor.supervise().await })
    };

    tokio::time::sleep(Duration::from_millis(60)).await;
    supervisor.stop().await.expect("the stop succeeds");

    // The watch loop notices the stop and returns. A loop that kept
    // running would start an engine that nobody would own.
    tokio::time::timeout(Duration::from_secs(5), watcher)
        .await
        .expect("the watch loop returns")
        .expect("the watch loop did not panic");
    assert!(supervisor.pid().is_none(), "no child may be left behind");
}

#[tokio::test]
async fn a_free_port_is_not_reported_as_taken() {
    let port = free_port("127.0.0.1").await.expect("a free port");
    assert!(!port_is_taken("127.0.0.1", port).await);
}

#[tokio::test]
async fn a_port_in_use_is_reported_as_taken() {
    // Hold the port so the probe has something to find.
    let listener = tokio::net::TcpListener::bind(("127.0.0.1", 0))
        .await
        .expect("bind");
    let port = listener.local_addr().expect("addr").port();
    assert!(port_is_taken("127.0.0.1", port).await);
}

#[tokio::test]
async fn the_engine_moves_off_a_port_another_program_owns() {
    // Another program holds the configured port.
    let listener = tokio::net::TcpListener::bind(("127.0.0.1", 0))
        .await
        .expect("bind");
    let taken = listener.local_addr().expect("addr").port();

    let supervisor = EngineSupervisor::new(
        EngineConfig {
            port: taken,
            hostname: "127.0.0.1".into(),
            ..Default::default()
        },
        EventBus::new(16),
    );

    let chosen = supervisor.resolve_port().await;
    assert_ne!(chosen, taken, "the engine must not fight for the port");
    assert_eq!(supervisor.port(), chosen);
    assert_eq!(supervisor.base_url(), format!("http://127.0.0.1:{chosen}"));
    // The port it moved to is genuinely free.
    assert!(!port_is_taken("127.0.0.1", chosen).await);
}

#[tokio::test]
async fn the_engine_keeps_a_port_that_is_free() {
    let port = free_port("127.0.0.1").await.expect("a free port");
    let supervisor = EngineSupervisor::new(
        EngineConfig {
            port,
            hostname: "127.0.0.1".into(),
            ..Default::default()
        },
        EventBus::new(16),
    );
    assert_eq!(supervisor.resolve_port().await, port);
    assert_eq!(supervisor.port(), port);
}

#[tokio::test]
async fn client_health_against_dead_port_errors() {
    let client = EngineClient::new("http://127.0.0.1:1");
    assert!(client.api_health().await.is_err());
    assert!(client.reachable().await.is_err());
}

#[test]
fn reply_extraction_handles_multiple_shapes() {
    let a = serde_json::json!({"parts":[{"type":"text","text":"hello"}]});
    assert_eq!(extract_reply(&a).as_deref(), Some("hello"));

    let b = serde_json::json!({"content":[{"text":"world"}]});
    assert_eq!(extract_reply(&b).as_deref(), Some("world"));

    let c = serde_json::json!({"message":{"parts":[{"text":"nested"}]}});
    assert_eq!(extract_reply(&c).as_deref(), Some("nested"));

    let d = serde_json::json!({"nothing":true});
    assert!(extract_reply(&d).is_none());
}

// --- The readiness ladder against a canned server -------------------------

use std::collections::HashMap;

use xeloxy_security::test_support::{test_vault, vault_guard};

use crate::openapi::EXPECTED_ENDPOINTS;
use crate::supervisor::MINIMAL_PROMPT;

/// A canned OpenCode server: it answers the documented paths with fixed
/// bodies, so the readiness ladder can be walked without a real engine.
///
/// A route key ending in `*` matches by prefix, which is how the
/// session-scoped paths (`/api/session/{id}/prompt`) are served.
async fn spawn_canned_server(routes: HashMap<String, (u16, String)>) -> u16 {
    let listener = tokio::net::TcpListener::bind(("127.0.0.1", 0))
        .await
        .expect("bind the canned server");
    let port = listener.local_addr().expect("addr").port();

    tokio::spawn(async move {
        loop {
            let Ok((mut stream, _)) = listener.accept().await else {
                continue;
            };
            let mut buf = Vec::new();
            let mut chunk = [0u8; 4096];
            // Read the request head, then the body its Content-Length
            // promises, so reqwest never sees a truncated request.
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
            let target = head.split_whitespace().nth(1).unwrap_or("/").to_string();
            let path = target.split('?').next().unwrap_or("/").to_string();
            let content_length = head
                .to_ascii_lowercase()
                .lines()
                .find_map(|line| {
                    line.strip_prefix("content-length:")
                        .and_then(|v| v.trim().parse::<usize>().ok())
                })
                .unwrap_or(0);
            while buf.len() < head_end + content_length {
                let n = tokio::io::AsyncReadExt::read(&mut stream, &mut chunk)
                    .await
                    .unwrap_or(0);
                if n == 0 {
                    break;
                }
                buf.extend_from_slice(&chunk[..n]);
            }

            let served = routes.iter().find(|(pattern, _)| {
                if pattern.contains('?') {
                    target == pattern.as_str()
                } else {
                    match pattern.strip_suffix('*') {
                        Some(prefix) => path.starts_with(prefix),
                        None => path == pattern.as_str(),
                    }
                }
            });
            let (status, body) = served
                .map(|(_, (status, body))| (*status, body.clone()))
                .unwrap_or((404, "{\"error\":\"not found\"}".to_string()));
            let reason = match status {
                200 => "OK",
                500 => "Internal Server Error",
                _ => "Error",
            };
            let response = format!(
                "HTTP/1.1 {status} {reason}\r\nContent-Type: application/json\r\n\
                 Content-Length: {}\r\nConnection: close\r\n\r\n{body}",
                body.len()
            );
            use tokio::io::AsyncWriteExt;
            let _ = stream.write_all(response.as_bytes()).await;
            let _ = stream.shutdown().await;
        }
    });

    port
}

/// The `/docs/openapi.json` body a well-documented engine serves: every
/// endpoint the client calls is present.
fn openapi_document() -> String {
    let mut paths = serde_json::Map::new();
    for endpoint in EXPECTED_ENDPOINTS {
        paths.insert(endpoint.to_string(), serde_json::json!({}));
    }
    serde_json::json!({
        "openapi": "3.1.0",
        "info": { "title": "opencode", "version": "2.0.26" },
        "paths": paths,
    })
    .to_string()
}

/// A supervisor pointed at a canned server, with a vault that touches
/// neither the real profile nor the real credential names.
fn supervisor_on(port: u16) -> (EngineSupervisor, xeloxy_security::test_support::VaultGuard) {
    // The Windows credential store is machine-global, so the test takes the
    // shared guard and uses a vault that removes its own entries when it
    // goes. A test that leaves a credential behind leaves it behind for good.
    let guard = vault_guard();
    let index_dir = std::env::temp_dir().join(format!("xeloxy-engine-test-{port}"));
    let vault = test_vault("engine", index_dir);
    let supervisor = EngineSupervisor::new(
        EngineConfig {
            port,
            hostname: "127.0.0.1".into(),
            startup_timeout_ms: 5_000,
            ..Default::default()
        },
        EventBus::new(16),
    )
    .with_vault(vault);
    (supervisor, guard)
}

/// The session a canned engine hands out: no model field, exactly like a
/// session whose provider is not connected.
fn session_created() -> String {
    serde_json::json!({ "data": { "id": "ses_test", "title": "canned" } }).to_string()
}

/// The answer the event stream carries for one session.
///
/// The terminal event is the one the V2 server actually sends:
/// `session.execution.succeeded`.
fn event_stream_with(session_id: &str, text: &str) -> String {
    format!(
        "data: {}\n\ndata: {}\n\n",
        serde_json::json!({
            "type": "session.text.delta",
            "data": {
                "sessionID": session_id,
                "assistantMessageID": "msg_assistant",
                "ordinal": 0,
                "delta": text,
            }
        }),
        serde_json::json!({
            "type": "session.execution.succeeded",
            "data": { "sessionID": session_id }
        })
    )
}

#[tokio::test]
async fn a_session_without_a_working_model_is_not_model_ready() {
    let mut routes = HashMap::new();
    routes.insert(
        "/api/info".to_string(),
        (200, "{\"version\":\"2.0.26\"}".to_string()),
    );
    routes.insert("/openapi.json".to_string(), (200, openapi_document()));
    routes.insert("/api/session".to_string(), (200, session_created()));
    // The prompt is refused: there is no provider behind the session.
    routes.insert(
        "/api/session/ses_test/prompt*".to_string(),
        (500, "{\"error\":\"no provider is connected\"}".to_string()),
    );

    let port = spawn_canned_server(routes).await;
    let (supervisor, _guard) = supervisor_on(port);
    supervisor
        .wait_ready(Duration::from_secs(5))
        .await
        .expect("the ladder walks");

    let report = supervisor.report().await;
    assert_eq!(
        report.state,
        Readiness::ApiAuthenticated,
        "a session without an answering model must not be reported as model-ready"
    );
    let detail = report.detail.expect("an honest reason");
    assert!(
        detail.contains("minimal model request failed"),
        "the reason must say what failed: {detail}"
    );
    assert!(!report.provider_connected);
    assert_eq!(report.active_model, None);
    // The version comes from the server's own description of itself.
    assert_eq!(report.server_version.as_deref(), Some("2.0.26"));
    // The document was validated and recorded.
    let compat = report.api_compat.expect("api compat recorded");
    assert!(compat.missing.is_empty());
    // No transport was claimed, because no prompt was carried.
    assert_eq!(report.prompt_transport, "unknown");
}

#[tokio::test]
async fn an_answering_model_is_reported_model_ready_with_the_transport_it_used() {
    let mut routes = HashMap::new();
    routes.insert(
        "/api/info".to_string(),
        (200, "{\"version\":\"2.0.26\"}".to_string()),
    );
    routes.insert("/openapi.json".to_string(), (200, openapi_document()));
    routes.insert("/api/session".to_string(), (200, session_created()));
    // The prompt is admitted into the session's inbox.
    routes.insert(
        "/api/session/ses_test/prompt*".to_string(),
        (
            200,
            serde_json::json!({
                "data": {
                    "id": "msg_user",
                    "sessionID": "ses_test",
                    "type": "user",
                    "delivery": "steer",
                    "time": { "created": 1 }
                }
            })
            .to_string(),
        ),
    );
    // The answer arrives on the event stream, not in the prompt's reply.
    routes.insert(
        "/api/event".to_string(),
        (200, event_stream_with("ses_test", "ready")),
    );

    let port = spawn_canned_server(routes).await;
    let (supervisor, _guard) = supervisor_on(port);
    supervisor
        .set_probe_model("opencode", "deepseek-v4.1-flash-free")
        .await;
    supervisor
        .wait_ready(Duration::from_secs(5))
        .await
        .expect("the ladder walks");

    let report = supervisor.report().await;
    assert_eq!(report.state, Readiness::ModelReady);
    assert!(report.state.is_usable());
    assert!(report.provider_connected);
    assert_eq!(
        report.active_model.as_deref(),
        Some("opencode/deepseek-v4.1-flash-free"),
        "the model that answered is the one reported"
    );
    // The prompt was carried over the V2 contract, and that is what is
    // reported.
    assert_eq!(report.prompt_transport, "v2");
    assert!(
        report.prompt_transport_reason.contains("V2"),
        "the reason must name the transport: {}",
        report.prompt_transport_reason
    );
}

#[test]
fn the_minimal_prompt_is_answerable_without_tools() {
    assert!(MINIMAL_PROMPT.contains("ready"));
    assert!(MINIMAL_PROMPT.len() < 80);
}

/// The run ends on the event the V2 server actually sends.
///
/// The answer arrives on `session.text.delta` and the run ends on
/// `session.execution.succeeded`. Waiting for an event the server does not
/// send is what made every run take the whole timeout, so the wait has to
/// end on the execution event.
#[tokio::test]
async fn a_run_ends_on_the_execution_event() {
    let mut routes = HashMap::new();
    routes.insert(
        "/api/event".to_string(),
        (200, event_stream_with("ses_test", "ready")),
    );
    let port = spawn_canned_server(routes).await;

    let client = EngineClient::new(format!("http://127.0.0.1:{port}"));
    let stream = client.open_events().await.expect("the stream opens");
    let started = std::time::Instant::now();
    let reply = client
        .read_reply(stream, "ses_test", Duration::from_secs(30))
        .await
        .expect("the run finishes");

    assert_eq!(reply.as_deref(), Some("ready"));
    assert!(
        started.elapsed() < Duration::from_secs(10),
        "the wait must end on the execution event, not on the timeout"
    );
}

/// A run the server reports as failed gives the reason, not a timeout.
#[tokio::test]
async fn a_failed_run_gives_the_reason() {
    let body = format!(
        "data: {}\n\n",
        serde_json::json!({
            "type": "session.execution.failed",
            "data": {
                "sessionID": "ses_test",
                "error": { "message": "the provider refused the request" }
            }
        })
    );
    let mut routes = HashMap::new();
    routes.insert("/api/event".to_string(), (200, body));
    let port = spawn_canned_server(routes).await;

    let client = EngineClient::new(format!("http://127.0.0.1:{port}"));
    let stream = client.open_events().await.expect("the stream opens");
    let error = client
        .read_reply(stream, "ses_test", Duration::from_secs(30))
        .await
        .expect_err("a failed run is an error");

    let message = error.to_string();
    assert!(
        message.contains("the provider refused the request"),
        "the reason must reach the person: {message}"
    );
}

/// The permissions the sidecar remembered are listed with the shape the
/// client expects.
#[tokio::test]
async fn the_saved_permissions_are_listed() {
    let mut routes = HashMap::new();
    routes.insert(
        "/api/permission/saved".to_string(),
        (
            200,
            serde_json::json!({
                "data": [{
                    "id": "per_saved_1",
                    "projectID": "proj_1",
                    "action": "bash",
                    "resource": "*",
                }],
            })
            .to_string(),
        ),
    );

    let port = spawn_canned_server(routes).await;
    let client = EngineClient::new(format!("http://127.0.0.1:{port}"));

    let saved = client
        .saved_permissions(Some("proj_1"))
        .await
        .expect("the saved permissions are read");
    assert_eq!(saved.len(), 1);
    assert_eq!(saved[0].id, "per_saved_1");
    assert_eq!(saved[0].project_id, "proj_1");
    assert_eq!(saved[0].action, "bash");
}

/// A saved permission is forgotten when it is removed.
#[tokio::test]
async fn a_saved_permission_is_forgotten() {
    let mut routes = HashMap::new();
    routes.insert(
        "/api/permission/saved/per_saved_1".to_string(),
        (204, String::new()),
    );

    let port = spawn_canned_server(routes).await;
    let client = EngineClient::new(format!("http://127.0.0.1:{port}"));

    client
        .remove_saved_permission("per_saved_1")
        .await
        .expect("the saved permission is removed");
}

/// The sidecar's own id for a project is read from the location it
/// reports, because that is the only way to find the permissions it
/// saved for a directory.
#[tokio::test]
async fn the_project_of_a_directory_is_read_from_the_location() {
    let mut routes = HashMap::new();
    routes.insert(
        "/api/location".to_string(),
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
        ),
    );

    let port = spawn_canned_server(routes).await;
    let client = EngineClient::new(format!("http://127.0.0.1:{port}"));

    let project = client
        .permission_project("E:\\work")
        .await
        .expect("the location is read");
    assert_eq!(project.as_deref(), Some("proj_1"));
}

/// A permission request is read from the location-scoped queue, in the
/// shape the V2 contract documents.
#[tokio::test]
async fn a_permission_request_is_read_in_the_v2_shape() {
    let mut routes = HashMap::new();
    routes.insert(
        "/api/permission/request".to_string(),
        (
            200,
            serde_json::json!({
                "location": { "directory": "E:\\work" },
                "data": [{
                    "id": "per_1",
                    "sessionID": "ses_1",
                    "action": "shell",
                    "resources": ["git push *"],
                }],
            })
            .to_string(),
        ),
    );

    let port = spawn_canned_server(routes).await;
    let client = EngineClient::new(format!("http://127.0.0.1:{port}"));

    let requests = client
        .permission_requests("E:\\work")
        .await
        .expect("the queue is read");
    assert_eq!(requests.len(), 1);
    assert_eq!(requests[0].action, "shell");
    assert_eq!(requests[0].resources, vec!["git push *".to_string()]);
    assert_eq!(requests[0].session_id.as_deref(), Some("ses_1"));
}

/// Child sessions are listed through the exact `parentID` filter and the
/// result keeps the page cursor and the terminal session fields.
#[tokio::test]
async fn child_sessions_are_listed_by_parent_id() {
    let mut routes = HashMap::new();
    routes.insert(
        "/api/session?parentID=ses_parent&limit=25".to_string(),
        (
            200,
            serde_json::json!({
                "data": [{
                    "id": "ses_child",
                    "parentID": "ses_parent",
                    "agent": "reviewer",
                    "title": "Review the change",
                    "outcome": "succeeded",
                    "time": { "created": 10, "updated": 20 },
                }],
                "cursor": { "next": "next-page" },
            })
            .to_string(),
        ),
    );

    let port = spawn_canned_server(routes).await;
    let client = EngineClient::new(format!("http://127.0.0.1:{port}"));
    let page = client
        .list_sessions_page(Some("ses_parent"), Some(25), None)
        .await
        .expect("the child page is read");

    assert_eq!(page.data.len(), 1);
    assert_eq!(page.data[0].parent_id.as_deref(), Some("ses_parent"));
    assert_eq!(page.data[0].outcome.as_deref(), Some("succeeded"));
    assert_eq!(
        page.data[0].time.as_ref().map(|time| time.created),
        Some(10.0)
    );
    assert_eq!(page.cursor.next.as_deref(), Some("next-page"));
}

/// The foreground sessions that are running are listed from the V2 active
/// map. An empty map means nothing is active.
#[tokio::test]
async fn active_sessions_are_read_from_the_v2_map() {
    let mut routes = HashMap::new();
    routes.insert(
        "/api/session/active".to_string(),
        (
            200,
            serde_json::json!({
                "data": {
                    "ses_child": { "type": "running" },
                    "ses_parent": { "type": "running" },
                }
            })
            .to_string(),
        ),
    );

    let port = spawn_canned_server(routes).await;
    let client = EngineClient::new(format!("http://127.0.0.1:{port}"));
    let active = client
        .active_sessions()
        .await
        .expect("the active map is read");
    assert_eq!(
        active,
        vec!["ses_child".to_string(), "ses_parent".to_string()]
    );
}

/// A pending permission is read for one session, not from the global
/// location queue.
#[tokio::test]
async fn a_session_permission_is_read_from_its_own_route() {
    let mut routes = HashMap::new();
    routes.insert(
        "/api/session/ses_child/permission".to_string(),
        (
            200,
            serde_json::json!({
                "data": [{
                    "id": "per_child",
                    "sessionID": "ses_child",
                    "action": "edit",
                    "resources": ["src/lib.rs"],
                }]
            })
            .to_string(),
        ),
    );

    let port = spawn_canned_server(routes).await;
    let client = EngineClient::new(format!("http://127.0.0.1:{port}"));
    let requests = client
        .session_permissions("ses_child")
        .await
        .expect("the session permission is read");
    assert_eq!(requests.len(), 1);
    assert_eq!(requests[0].session_id.as_deref(), Some("ses_child"));
    assert_eq!(requests[0].action, "edit");
}

/// A pending form is read for one session and keeps the fields the person
/// is expected to answer.
#[tokio::test]
async fn a_session_form_is_read_from_its_own_route() {
    let mut routes = HashMap::new();
    routes.insert(
        "/api/session/ses_child/form".to_string(),
        (
            200,
            serde_json::json!({
                "data": [{
                    "id": "frm_child",
                    "sessionID": "ses_child",
                    "title": "Choose a target",
                    "metadata": {},
                    "fields": [{ "name": "target" }],
                }]
            })
            .to_string(),
        ),
    );

    let port = spawn_canned_server(routes).await;
    let client = EngineClient::new(format!("http://127.0.0.1:{port}"));
    let forms = client
        .session_forms("ses_child")
        .await
        .expect("the session form is read");
    assert_eq!(forms.len(), 1);
    assert_eq!(forms[0].session_id.as_deref(), Some("ses_child"));
    assert_eq!(forms[0].title.as_deref(), Some("Choose a target"));
}

/// The child transcript is read as a bounded page and keeps the opaque
/// continuation cursor.
#[tokio::test]
async fn session_messages_are_read_as_a_bounded_page() {
    let mut routes = HashMap::new();
    routes.insert(
        "/api/session/ses_child/message?limit=50".to_string(),
        (
            200,
            serde_json::json!({
                "data": [
                    { "id": "msg_user", "role": "user", "content": "Review it" },
                    { "id": "msg_assistant", "role": "assistant", "content": "Reviewed" },
                ],
                "cursor": { "next": "more-messages" },
            })
            .to_string(),
        ),
    );

    let port = spawn_canned_server(routes).await;
    let client = EngineClient::new(format!("http://127.0.0.1:{port}"));
    let page = client
        .session_messages("ses_child", Some(50), None)
        .await
        .expect("the message page is read");
    assert_eq!(page.data.len(), 2);
    assert_eq!(
        page.data[0].get("content").and_then(|value| value.as_str()),
        Some("Review it")
    );
    assert_eq!(page.cursor.next.as_deref(), Some("more-messages"));
}

/// Interrupting a child says whether the server actually stopped it.
#[tokio::test]
async fn an_interrupt_reports_whether_the_session_was_stopped() {
    let mut routes = HashMap::new();
    routes.insert(
        "/api/session/ses_child/interrupt".to_string(),
        (200, serde_json::json!({ "interrupted": true }).to_string()),
    );

    let port = spawn_canned_server(routes).await;
    let client = EngineClient::new(format!("http://127.0.0.1:{port}"));
    let interrupted = client
        .interrupt("ses_child")
        .await
        .expect("the interrupt is accepted");
    assert!(interrupted);
}
