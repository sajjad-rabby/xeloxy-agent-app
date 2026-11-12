//! MCP hub tests.

use std::path::PathBuf;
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
