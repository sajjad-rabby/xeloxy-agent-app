//! MCP hub tests.

use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use serde_json::json;
use xeloxy_core::EventBus;

use crate::capabilities::{frontmatter_value, CapabilityHub};
use crate::protocol::JsonRpcRequest;
use crate::registry::{McpRegistry, McpServerConfig};
use crate::supervisor::{heartbeat_interval_ms, restart_backoff, McpSupervisor};
use crate::transport::{parse_tools, TransportKind};

fn temp_dir(tag: &str) -> PathBuf {
    let unique = format!(
        "xeloxy-mcp-{tag}-{}-{}",
        std::process::id(),
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_nanos())
            .unwrap_or(0)
    );
    let dir = std::env::temp_dir().join(unique);
    std::fs::create_dir_all(&dir).expect("temp dir");
    dir
}

#[test]
fn json_rpc_request_serialises_as_one_line() {
    let request = JsonRpcRequest::new(7, "tools/list", json!({}));
    let line = request.to_line();
    assert!(!line.contains('\n'));
    let parsed: serde_json::Value = serde_json::from_str(&line).expect("json");
    assert_eq!(parsed["jsonrpc"], "2.0");
    assert_eq!(parsed["id"], 7);
    assert_eq!(parsed["method"], "tools/list");
}

#[test]
fn registry_round_trips_through_disk() {
    let dir = temp_dir("registry");
    let file = dir.join("servers.json");

    let mut registry = McpRegistry::new();
    let mut drive = McpServerConfig::restricted(
        "drive",
        "Google Drive",
        TransportKind::Http {
            url: "https://example.test/mcp".into(),
        },
    );
    drive.network = crate::permissions::NetworkPolicy::PublicOnly;
    drive.reviewed = true;
    registry.add(drive);
    registry.save(&file).expect("save");

    let loaded = McpRegistry::load(&file).expect("load");
    assert_eq!(loaded.servers().len(), 1);
    assert_eq!(
        loaded.get("drive").map(|s| s.name.as_str()),
        Some("Google Drive")
    );

    let mut loaded = loaded;
    assert!(loaded.remove("drive"));
    assert!(loaded.servers().is_empty());

    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn missing_registry_file_is_empty() {
    let dir = temp_dir("missing");
    let registry = McpRegistry::load(&dir.join("nope.json")).expect("load");
    assert!(registry.servers().is_empty());
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn backoff_grows_and_caps() {
    assert_eq!(restart_backoff(0), Duration::from_millis(1_000));
    assert_eq!(restart_backoff(1), Duration::from_millis(2_000));
    assert_eq!(restart_backoff(2), Duration::from_millis(4_000));
    assert!(restart_backoff(20) <= Duration::from_secs(60));
    assert_eq!(heartbeat_interval_ms(), 10_000);
}

#[test]
fn tools_are_parsed_from_a_list_result() {
    let result = json!({
        "tools": [
            { "name": "search", "description": "Search files", "inputSchema": { "type": "object" } },
            { "name": "write" }
        ]
    });
    let tools = parse_tools(&result);
    assert_eq!(tools.len(), 2);
    assert_eq!(tools[0].name, "search");
    assert_eq!(tools[0].description, "Search files");
    assert_eq!(tools[1].description, "");
}

#[tokio::test]
async fn capability_hub_lists_and_reads_skills() {
    let dir = temp_dir("skills");
    let skill_dir = dir.join("research");
    std::fs::create_dir_all(&skill_dir).expect("skill dir");
    std::fs::write(
        skill_dir.join("SKILL.md"),
        "---\nname: research\ndescription: Find and summarise papers\n---\n\n# Research\n\nSteps.\n",
    )
    .expect("write skill");

    let supervisor = McpSupervisor::new(McpRegistry::new(), EventBus::new(8));
    let hub = CapabilityHub::new(supervisor, dir.clone());

    let skills = hub.list_skills().expect("list");
    assert_eq!(skills.len(), 1);
    assert_eq!(skills[0].name, "research");
    assert_eq!(skills[0].description, "Find and summarise papers");

    let content = hub.get_skill("research").expect("get");
    assert!(content.contains("# Research"));

    let matches = hub.search_capabilities("papers").await.expect("search");
    assert_eq!(matches.len(), 1);
    assert_eq!(matches[0].kind, "skill");

    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn frontmatter_values_are_extracted() {
    let text = "---\nname: demo\ndescription: \"A demo skill\"\n---\nbody";
    assert_eq!(frontmatter_value(text, "name").as_deref(), Some("demo"));
    assert_eq!(
        frontmatter_value(text, "description").as_deref(),
        Some("A demo skill")
    );
    assert!(frontmatter_value(text, "missing").is_none());
}

#[test]
fn an_authentication_challenge_is_not_a_broken_server() {
    use crate::supervisor::classify_start_failure;
    use xeloxy_core::XeloxyError;

    let unauthorised = XeloxyError::Mcp("MCP HTTP returned 401".to_string());
    let (state, reason) = classify_start_failure(&unauthorised);
    assert_eq!(state, crate::supervisor::McpServerState::NeedsSignIn);
    assert_eq!(reason, "the server wants a sign-in");

    let forbidden = XeloxyError::Mcp("MCP HTTP returned 403 Forbidden".to_string());
    assert_eq!(
        classify_start_failure(&forbidden).0,
        crate::supervisor::McpServerState::NeedsSignIn
    );

    let broken = XeloxyError::Mcp("failed to spawn MCP server `nope`".to_string());
    let (state, reason) = classify_start_failure(&broken);
    assert_eq!(state, crate::supervisor::McpServerState::Failed);
    assert_eq!(reason, "unable to connect");

    let quiet = XeloxyError::Mcp("the server did not answer".to_string());
    assert_eq!(
        classify_start_failure(&quiet).1,
        "the server did not answer"
    );
}

#[tokio::test]
async fn a_refused_server_keeps_its_reason_and_its_state() {
    use crate::supervisor::McpServerState;

    let supervisor = McpSupervisor::new(McpRegistry::new(), EventBus::new(8));
    let config = McpServerConfig {
        id: "broken".to_string(),
        name: "Broken".to_string(),
        // A remote server with no network policy is refused by the guard.
        transport: TransportKind::Http {
            url: "https://example.com/mcp".to_string(),
        },
        enabled: true,
        permissions: Vec::new(),
        network: crate::permissions::NetworkPolicy::Disabled,
        origin: crate::registry::McpOrigin::UserConfigured,
        reviewed: true,
        read_only_tools: Vec::new(),
    };

    let err = supervisor
        .start_server(&config)
        .await
        .expect_err("the server must be refused");
    assert!(err.to_string().contains("refused"), "{err}");

    let status = supervisor
        .server_status("broken")
        .expect("the status must be recorded");
    assert_eq!(status.state, McpServerState::Failed);
    assert_eq!(
        status.reason.as_deref(),
        Some("the configuration was refused")
    );
    let detail = status.detail.clone().unwrap_or_default();
    assert!(
        detail.contains("refused"),
        "the reason must be kept: {detail}"
    );
}

#[tokio::test]
async fn a_probe_leaves_no_server_behind() {
    use crate::supervisor::McpServerState;

    let supervisor = McpSupervisor::new(McpRegistry::new(), EventBus::new(8));
    let config = McpServerConfig {
        id: "probe-me".to_string(),
        name: "Probe me".to_string(),
        transport: TransportKind::Http {
            url: "http://127.0.0.1:1/mcp".to_string(),
        },
        enabled: true,
        permissions: Vec::new(),
        network: crate::permissions::NetworkPolicy::Disabled,
        origin: crate::registry::McpOrigin::UserConfigured,
        reviewed: true,
        read_only_tools: Vec::new(),
    };

    let err = supervisor
        .probe(&config)
        .await
        .expect_err("nothing is listening on that port");
    assert!(err.to_string().contains("MCP"), "{err}");

    /* A probe must not register, start or keep a server. */
    assert!(supervisor.running_servers().is_empty());
    assert!(supervisor.server_status("probe-me").is_none());
    assert!(supervisor.server_statuses().is_empty());
    assert_eq!(McpServerState::Idle.id(), "idle");
}

#[tokio::test]
async fn executing_an_unknown_capability_fails_cleanly() {
    let dir = temp_dir("unknown");
    let supervisor = McpSupervisor::new(McpRegistry::new(), EventBus::new(8));
    let hub = CapabilityHub::new(supervisor, dir.clone());
    let err = hub
        .execute_capability("nope", json!({}))
        .await
        .expect_err("must fail");
    assert!(err.to_string().contains("nope"));
    let _ = std::fs::remove_dir_all(&dir);
}

/// A server that only answers when the right token is sent with the request.
async fn start_guarded_mcp_server() -> (String, Arc<Mutex<Vec<bool>>>) {
    use axum::extract::State;
    use axum::http::HeaderMap;
    use axum::routing::post;
    use axum::Json;
    use axum::Router;

    #[derive(Clone)]
    struct Guard {
        seen: Arc<Mutex<Vec<bool>>>,
    }

    async fn mcp(
        State(state): State<Guard>,
        headers: HeaderMap,
        body: String,
    ) -> (axum::http::StatusCode, Json<serde_json::Value>) {
        let authorised = headers
            .get(axum::http::header::AUTHORIZATION)
            .and_then(|value| value.to_str().ok())
            .map(|value| value == "Bearer the-token")
            .unwrap_or(false);
        state.seen.lock().expect("the lock").push(authorised);

        if !authorised {
            return (
                axum::http::StatusCode::UNAUTHORIZED,
                Json(json!({ "error": "sign in first" })),
            );
        }

        let request: serde_json::Value = serde_json::from_str(&body).unwrap_or_else(|_| json!({}));
        let id = request.get("id").cloned().unwrap_or(json!(1));
        let method = request
            .get("method")
            .and_then(|value| value.as_str())
            .unwrap_or("");
        let result = match method {
            "initialize" => json!({
                "protocolVersion": "2025-06-18",
                "capabilities": {},
                "serverInfo": { "name": "guarded", "version": "1" }
            }),
            "tools/list" => json!({ "tools": [] }),
            _ => json!({}),
        };
        (
            axum::http::StatusCode::OK,
            Json(json!({ "jsonrpc": "2.0", "id": id, "result": result })),
        )
    }

    let listener = tokio::net::TcpListener::bind("127.0.0.1:0")
        .await
        .expect("the fake server binds");
    let address = listener.local_addr().expect("the address");
    let seen = Arc::new(Mutex::new(Vec::new()));
    let app = Router::new()
        .route("/mcp", post(mcp))
        .with_state(Guard { seen: seen.clone() });
    tokio::spawn(async move {
        let _ = axum::serve(listener, app).await;
    });
    (format!("http://{address}/mcp"), seen)
}

#[tokio::test]
async fn a_server_is_replaced_after_a_sign_in_so_the_new_token_is_used() {
    use crate::supervisor::McpServerState;

    let (url, seen) = start_guarded_mcp_server().await;

    let mut registry = McpRegistry::new();
    let mut config = McpServerConfig::restricted(
        "guarded",
        "Guarded",
        TransportKind::Http { url: url.clone() },
    );
    /* The fake server is on this computer, so the policy has to allow a
    private address. */
    config.network = crate::permissions::NetworkPolicy::AllowPrivate {
        origins: vec!["127.0.0.1".to_string()],
    };
    config.reviewed = true;
    registry.add(config.clone());

    /* The token is not there yet, so the server asks for a sign-in. */
    let token: Arc<Mutex<Option<String>>> = Arc::new(Mutex::new(None));
    let resolver_token = token.clone();
    let supervisor = McpSupervisor::with_credentials(
        registry,
        EventBus::new(8),
        Arc::new(move |_config: &McpServerConfig| resolver_token.lock().expect("the lock").clone()),
    );

    let err = supervisor
        .start_server(&config)
        .await
        .expect_err("the server wants a sign-in");
    assert!(err.to_string().contains("401"), "{err}");
    let status = supervisor
        .server_status("guarded")
        .expect("the status must be recorded");
    assert_eq!(status.state, McpServerState::NeedsSignIn);

    /* The person signs in, so the token is in the vault. */
    *token.lock().expect("the lock") = Some("the-token".to_string());

    /* A plain reconcile leaves a running server where it is, so the server
    would keep asking for a sign-in. The server has to be replaced. */
    supervisor.reconcile().await.expect("the reconcile runs");
    let status = supervisor
        .server_status("guarded")
        .expect("the status must be recorded");
    assert_eq!(
        status.state,
        McpServerState::NeedsSignIn,
        "a reconcile must not leave the old transport in place"
    );

    supervisor
        .restart_now("guarded")
        .await
        .expect("the server comes back with the new token");
    let status = supervisor
        .server_status("guarded")
        .expect("the status must be recorded");
    assert_eq!(status.state, McpServerState::Connected);

    let seen = seen.lock().expect("the lock").clone();
    assert!(
        seen.contains(&true),
        "the new transport must carry the token: {seen:?}"
    );
}

/// The lifecycle of a server is written down.
///
/// A server that starts and stops leaves a record, so a command that was
/// run on this computer can be traced afterwards.
#[tokio::test]
async fn the_lifecycle_of_a_server_is_audited() {
    use xeloxy_security::audit::AuditLog;
    use xeloxy_security::redact::Redactor;

    let (url, _seen) = start_guarded_mcp_server().await;
    let dir = temp_dir("audit");

    let mut registry = McpRegistry::new();
    let mut config = McpServerConfig::restricted(
        "guarded",
        "Guarded",
        TransportKind::Http { url: url.clone() },
    );
    config.network = crate::permissions::NetworkPolicy::AllowPrivate {
        origins: vec!["127.0.0.1".to_string()],
    };
    config.reviewed = true;
    registry.add(config.clone());

    let supervisor = McpSupervisor::with_credentials(
        registry,
        EventBus::new(8),
        Arc::new(|_config: &McpServerConfig| Some("the-token".to_string())),
    )
    .with_audit(AuditLog::new(dir.join("audit.jsonl"), Redactor::new()));

    supervisor
        .start_server(&config)
        .await
        .expect("the server starts");
    supervisor.stop_all().await.expect("the servers stop");

    let log = std::fs::read_to_string(dir.join("audit.jsonl")).expect("the audit log is there");
    assert!(log.contains("started"), "the start is in the log: {log}");
    assert!(log.contains("stopped"), "the stop is in the log: {log}");
    assert!(log.contains("guarded"), "the server is named: {log}");

    let _ = std::fs::remove_dir_all(&dir);
}

/// A gate that answers with a fixed answer and remembers what it was asked.
struct TestGate {
    answer: xeloxy_security::ApprovalAnswer,
    seen: Mutex<Vec<xeloxy_security::ApprovalPrompt>>,
}

impl TestGate {
    fn new(answer: xeloxy_security::ApprovalAnswer) -> Arc<Self> {
        Arc::new(Self {
            answer,
            seen: Mutex::new(Vec::new()),
        })
    }
}

impl xeloxy_security::ApprovalGate for TestGate {
    fn request(&self, prompt: xeloxy_security::ApprovalPrompt) -> xeloxy_security::ApprovalFuture {
        self.seen.lock().expect("the lock").push(prompt);
        let answer = self.answer;
        Box::pin(async move { answer })
    }
}

/// A hub with one server that declares the given permissions.
fn hub_with_server(
    dir: &Path,
    permissions: Vec<crate::permissions::McpPermission>,
) -> CapabilityHub {
    let mut registry = McpRegistry::new();
    let mut config = McpServerConfig::restricted(
        "files",
        "Files",
        TransportKind::Stdio {
            command: "echo".to_string(),
            args: Vec::new(),
            env: Vec::new(),
        },
    );
    config.permissions = permissions;
    config.reviewed = true;
    registry.add(config);

    let supervisor = McpSupervisor::new(registry, EventBus::new(8));
    CapabilityHub::new(supervisor, dir.to_path_buf())
}

/// A tool call that needs approval is refused when no gate is connected.
///
/// The refusal is the point: a capability that needs a decision and has
/// nowhere to ask is not allowed.
#[tokio::test]
async fn a_tool_that_needs_approval_is_refused_without_a_gate() {
    let dir = temp_dir("gate-missing");
    let hub = hub_with_server(&dir, vec![crate::permissions::McpPermission::Filesystem]);

    let outcome = hub
        .check_permission("files", "write_file", &json!({"path": "a.txt"}))
        .await;
    let err = outcome.expect_err("the call must be refused");
    assert!(
        err.to_string().contains("no approval gate is connected"),
        "the refusal says why: {err}"
    );

    let _ = std::fs::remove_dir_all(&dir);
}

/// A tool call that needs approval is put to the person.
///
/// The gate is asked, and the answer is what decides.
#[tokio::test]
async fn a_tool_that_needs_approval_is_put_to_the_person() {
    let dir = temp_dir("gate-ask");
    let gate = TestGate::new(xeloxy_security::ApprovalAnswer::Reject);
    let hub = hub_with_server(&dir, vec![crate::permissions::McpPermission::Filesystem])
        .with_gate(gate.clone())
        .with_project("E:\\work");

    let outcome = hub
        .check_permission("files", "write_file", &json!({"path": "a.txt"}))
        .await;
    let err = outcome.expect_err("the person refused the call");
    assert!(
        err.to_string().contains("refused"),
        "the refusal says why: {err}"
    );

    let seen = gate.seen.lock().expect("the lock").clone();
    assert_eq!(seen.len(), 1, "the person was asked once");
    assert_eq!(seen[0].project, "E:\\work");
    assert_eq!(
        seen[0].request.capability,
        xeloxy_security::Capability::FsWrite
    );

    let _ = std::fs::remove_dir_all(&dir);
}

/// A tool the person allowed runs.
///
/// The answer is the permission, so a call that was allowed goes through.
#[tokio::test]
async fn a_tool_the_person_allowed_runs() {
    let dir = temp_dir("gate-allow");
    let gate = TestGate::new(xeloxy_security::ApprovalAnswer::Once);
    let hub =
        hub_with_server(&dir, vec![crate::permissions::McpPermission::Filesystem]).with_gate(gate);

    let outcome = hub
        .check_permission("files", "write_file", &json!({"path": "a.txt"}))
        .await;
    assert!(outcome.is_ok(), "the call was allowed: {outcome:?}");

    let _ = std::fs::remove_dir_all(&dir);
}

/// A read-only tool of a write server is not asked about.
///
/// The server holds the write permission, but this tool only reads, so it
/// needs the read capability and nothing is asked.
#[tokio::test]
async fn a_read_only_tool_of_a_write_server_is_not_asked_about() {
    let dir = temp_dir("gate-read");
    let mut registry = McpRegistry::new();
    let mut config = McpServerConfig::restricted(
        "files",
        "Files",
        TransportKind::Stdio {
            command: "echo".to_string(),
            args: Vec::new(),
            env: Vec::new(),
        },
    );
    config.permissions = vec![crate::permissions::McpPermission::Filesystem];
    config.read_only_tools = vec!["read_file".to_string()];
    config.reviewed = true;
    registry.add(config);

    let supervisor = McpSupervisor::new(registry, EventBus::new(8));
    let hub = CapabilityHub::new(supervisor, dir.clone());

    let outcome = hub
        .check_permission("files", "read_file", &json!({"path": "a.txt"}))
        .await;
    assert!(outcome.is_ok(), "the read was allowed: {outcome:?}");

    let _ = std::fs::remove_dir_all(&dir);
}

/// A server that declares nothing is treated as a connector.
///
/// An undeclared tool is never treated as harmless, so it is asked about.
#[tokio::test]
async fn a_server_that_declares_nothing_is_asked_about() {
    let dir = temp_dir("gate-undeclared");
    let gate = TestGate::new(xeloxy_security::ApprovalAnswer::Reject);
    let hub = hub_with_server(&dir, Vec::new()).with_gate(gate.clone());

    let outcome = hub.check_permission("files", "mystery", &json!({})).await;
    assert!(outcome.is_err(), "the call was refused");

    let seen = gate.seen.lock().expect("the lock").clone();
    assert_eq!(seen.len(), 1, "the person was asked once");
    assert_eq!(
        seen[0].request.capability,
        xeloxy_security::Capability::Connector
    );

    let _ = std::fs::remove_dir_all(&dir);
}
