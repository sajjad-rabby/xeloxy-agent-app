//! Engine crate tests.

use std::time::Duration;

use xeloxy_core::EventBus;

use crate::client::{extract_reply, EngineClient};
use crate::config::EngineConfig;
use crate::events::{parse_sse_block, parse_sse_line};
use crate::readiness::Readiness;
use crate::supervisor::{backoff_delays, EngineSupervisor};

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
