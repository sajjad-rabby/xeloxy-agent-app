//! End-to-end checks for independent engine readiness.

mod common;

use common::{get_json, install_fake_provider, test_state, FakeProvider};

#[tokio::test]
async fn status_and_engines_keep_engine_health_independent_and_share_the_rig_probe() {
    let _vault_guard = xeloxy_security::test_support::vault_guard();
    let dir = tempfile::tempdir().expect("a temporary directory");
    let provider = FakeProvider::start().await;
    let state = test_state(dir.path()).await;
    install_fake_provider(&state, &provider).await;

    let status = get_json(&state, "/api/status").await;
    assert_eq!(status["engines"]["opencode"]["ready"], false);
    assert_eq!(status["engines"]["rig"]["ready"], true);
    assert_eq!(status["engines"]["rig"]["state"], "ready");
    assert_eq!(status["app"]["ready"], true);
    assert_eq!(status["app"]["path"], "rig");

    let engines = get_json(&state, "/api/engines").await;
    let cards = engines["engines"].as_array().expect("the engine cards");
    let opencode = cards
        .iter()
        .find(|card| card["id"] == "opencode")
        .expect("the OpenCode card");
    let rig = cards
        .iter()
        .find(|card| card["id"] == "rig")
        .expect("the Rig card");

    assert_eq!(opencode["ready"], false);
    assert_eq!(rig["ready"], true);
    assert_eq!(rig["state"], "ready");
    assert_eq!(rig["label"], status["engines"]["rig"]["label"]);

    assert_eq!(
        provider.unary_requests(),
        1,
        "the two API routes share one cached Rig probe"
    );
    assert_eq!(provider.stream_requests(), 0);
}
