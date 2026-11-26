//! The shutdown path has to be honest about the native helpers.
//!
//! A helper process that is still running when the window has gone is not a
//! finished native session, so the report keeps the two apart: the helpers
//! that confirmed their cleanup, and the ones that did not.

use std::sync::Arc;

use xeloxy_ui::computer_broker::{
    cleanup_counts, ComputerAdapter, ComputerBroker, FakeComputerAdapter,
};

fn broker_with(adapter: Arc<FakeComputerAdapter>) -> ComputerBroker {
    ComputerBroker::new(vec![adapter]).expect("the broker takes one adapter with a distinct id")
}

#[test]
fn a_helper_that_confirmed_its_cleanup_is_counted_as_stopped() {
    let (stopped, pending) = cleanup_counts(&[("native-1".to_owned(), true)]);
    assert_eq!(stopped, 1);
    assert_eq!(pending, 0);
}

#[test]
fn a_helper_that_did_not_confirm_its_cleanup_is_counted_as_pending() {
    let (stopped, pending) = cleanup_counts(&[
        ("native-1".to_owned(), true),
        ("native-2".to_owned(), false),
    ]);
    assert_eq!(stopped, 1);
    assert_eq!(pending, 1);
}

#[test]
fn an_application_that_never_started_a_helper_stops_nothing() {
    let (stopped, pending) = cleanup_counts(&[]);
    assert_eq!(stopped, 0);
    assert_eq!(pending, 0);
}

#[tokio::test]
async fn the_broker_asks_every_adapter_to_stop_its_helpers() {
    let adapter = Arc::new(FakeComputerAdapter::new("fake-shutdown"));
    adapter.set_shutdown_report(vec![
        ("native-1".to_owned(), true),
        ("native-2".to_owned(), false),
    ]);
    let broker = broker_with(Arc::clone(&adapter));

    let results = broker.shutdown_all().await;

    assert_eq!(
        results.len(),
        2,
        "the adapter's report was not passed through"
    );
    let (stopped, pending) = cleanup_counts(&results);
    assert_eq!(stopped, 1);
    assert_eq!(pending, 1);
}

#[tokio::test]
async fn a_broker_with_no_helper_reports_nothing_pending() {
    let adapter = Arc::new(FakeComputerAdapter::new("fake-clean-shutdown"));
    let broker = broker_with(Arc::clone(&adapter));

    let results = broker.shutdown_all().await;

    assert!(results.is_empty());
    let (stopped, pending) = cleanup_counts(&results);
    assert_eq!(stopped, 0);
    assert_eq!(pending, 0);
}

#[tokio::test]
async fn the_production_adapter_reports_no_helper_when_none_is_running() {
    let adapter =
        xeloxy_ui::computer_ndjson_adapter::NdjsonComputerAdapter::new("ndjson-shutdown", {
            // The path does not have to exist: an adapter that owns no
            // process has nothing to stop.
            std::path::PathBuf::from("xeloxy-helper-that-is-not-running.exe")
        });

    assert_eq!(adapter.live_session_count().await, 0);
    let results = ComputerAdapter::shutdown_all(&adapter).await;
    assert!(results.is_empty());
    let (stopped, pending) = cleanup_counts(&results);
    assert_eq!(stopped, 0);
    assert_eq!(pending, 0);
}

/// The ending can be asked for more than once.
///
/// The window's close and the tray's Quit are the same ending, and the
/// command line's interrupt is another way in. The second asking must not
/// publish a second report, and it must not answer with counts that
/// describe a helper that has already gone as one that was never started.
#[tokio::test]
async fn asking_twice_for_the_ending_gives_the_same_answer() {
    let dir = tempfile::tempdir().expect("a temporary directory");
    let paths = xeloxy_core::XeloxyPaths::new(dir.path().join("profile"));
    paths.ensure().expect("the profile is created");
    let state = xeloxy_ui::state::AppState::bootstrap(paths)
        .await
        .expect("the state is built");

    let first = state.shut_down().await;
    let second = state.shut_down().await;

    assert_eq!(first, second);
    assert_eq!(first.stopped, 0);
    assert_eq!(first.cleanup_pending, 0);
}
