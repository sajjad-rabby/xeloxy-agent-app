//! Engine crate tests.

use std::time::Duration;

use xeloxy_core::EventBus;

use crate::client::{extract_reply, EngineClient};
use crate::config::EngineConfig;
use crate::events::{parse_sse_block, parse_sse_line};
use crate::readiness::Readiness;
use crate::supervisor::{backoff_delays, free_port, port_is_taken, EngineSupervisor};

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

    let auto = EngineConfig::default();
    // The machine has opencode on PATH, so auto-detection must succeed.
    assert!(auto.resolve_binary().is_some());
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
