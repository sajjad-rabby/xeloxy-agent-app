//! Contract tests for the Rust-owned computer takeover and crew broker.

use std::sync::Arc;
use std::time::Duration;

use tokio::sync::oneshot;
use xeloxy_ui::computer_broker::*;

const ADAPTER: &str = "fake-windows";
const ROOT: &str = "ses_root";
const CHILD: &str = "ses_child";
const OTHER: &str = "ses_other";
const CHAT_ROOT: &str = "chat_root";
const CHAT_CHILD: &str = "chat_child";

fn root_scope() -> TrustedRequester {
    TrustedRequester::root(ROOT, CHAT_ROOT)
}

fn child_scope() -> TrustedRequester {
    TrustedRequester::child(CHILD, ROOT, Some(ROOT.to_owned()), CHAT_CHILD)
}

fn other_scope() -> TrustedRequester {
    TrustedRequester::child(OTHER, ROOT, Some(ROOT.to_owned()), "chat_other")
}

fn profile(name: &str) -> MemberProfile {
    MemberProfile::new(name, "Windows app", "review the window")
}

fn broker_with(adapter: Arc<FakeComputerAdapter>, ttl: Duration) -> ComputerBroker {
    ComputerBroker::with_observation_ttl(vec![adapter], ttl)
        .expect("the fake adapter is registered")
}

fn broker() -> (ComputerBroker, Arc<FakeComputerAdapter>) {
    let adapter = Arc::new(FakeComputerAdapter::new(ADAPTER));
    let broker = broker_with(adapter.clone(), DEFAULT_OBSERVATION_TTL);
    (broker, adapter)
}

async fn granted_broker() -> (ComputerBroker, Arc<FakeComputerAdapter>) {
    let (broker, adapter) = broker();
    broker
        .grant_root(&root_scope(), profile("Root"))
        .expect("the root is granted");
    broker
        .join_crew(&child_scope(), profile("Child"))
        .expect("the child joins the root");
    (broker, adapter)
}

async fn open_lease(
    broker: &ComputerBroker,
    scope: &TrustedRequester,
    computer_id: &str,
) -> LeaseId {
    let receipt = broker
        .execute(
            scope,
            OperationRequest::Open(OpenArgs::new(ADAPTER, computer_id, "notepad")),
        )
        .await
        .expect("the native lease opens");
    receipt.lease_ids[0].clone()
}

async fn observe(
    broker: &ComputerBroker,
    scope: &TrustedRequester,
    lease_id: &LeaseId,
) -> Observation {
    broker
        .execute(
            scope,
            OperationRequest::Observe(ObserveArgs::new(lease_id.clone())),
        )
        .await
        .expect("the native window is observed")
        .observation
        .expect("the receipt contains an observation")
}

#[tokio::test]
async fn grants_are_one_per_session_and_bad_ancestry_fails_closed() {
    let (broker, _adapter) = broker();
    broker
        .grant_root(&root_scope(), profile("Root"))
        .expect("the root is granted");

    let duplicate = broker.grant_root(&root_scope(), profile("Root again"));
    assert_eq!(
        duplicate.expect_err("a duplicate root is rejected").code,
        BrokerErrorCode::InvalidArguments
    );

    broker
        .join_crew(&child_scope(), profile("Child"))
        .expect("the child joins once");
    let duplicate_child = broker.join_crew(&child_scope(), profile("Child again"));
    assert_eq!(
        duplicate_child.expect_err("a child cannot join twice").code,
        BrokerErrorCode::InvalidArguments
    );

    let self_cycle = broker.join_crew(
        &TrustedRequester::child(
            "ses_cycle",
            ROOT,
            Some("ses_cycle".to_owned()),
            "chat_cycle",
        ),
        profile("Cycle"),
    );
    assert_eq!(
        self_cycle.expect_err("self ancestry is rejected").code,
        BrokerErrorCode::InvalidArguments
    );

    let foreign_root = broker.join_crew(
        &TrustedRequester::child("ses_foreign", "ses_not_root", None, "chat_foreign"),
        profile("Foreign"),
    );
    assert_eq!(
        foreign_root
            .expect_err("an unknown root hint is rejected")
            .code,
        BrokerErrorCode::SessionUnknown
    );
}

#[tokio::test]
async fn a_computer_has_one_native_lease_even_when_opens_race() {
    let (broker, _adapter) = granted_broker().await;
    let root = root_scope();
    let child = child_scope();
    let (left, right) = tokio::join!(
        broker.execute(
            &root,
            OperationRequest::Open(OpenArgs::new(ADAPTER, "computer-1", "notepad")),
        ),
        broker.execute(
            &child,
            OperationRequest::Open(OpenArgs::new(ADAPTER, "computer-1", "paint")),
        ),
    );
    let (opened, busy) = match (left, right) {
        (Ok(receipt), Err(error)) => (receipt, error),
        (Err(error), Ok(receipt)) => (receipt, error),
        (left, right) => panic!("one open must win and one must fail: {left:?} / {right:?}"),
    };
    assert_eq!(opened.lease_ids.len(), 1);
    assert_eq!(busy.code, BrokerErrorCode::ComputerBusy);
}

#[tokio::test]
async fn one_grant_may_own_multiple_apps_on_different_computers() {
    let (broker, _adapter) = granted_broker().await;
    let scope = child_scope();
    let first = open_lease(&broker, &scope, "computer-1").await;
    let second = open_lease(&broker, &scope, "computer-2").await;
    let leases = broker
        .leases_for_session(&scope)
        .expect("the child grants are visible");
    assert_eq!(leases.len(), 2);
    assert!(leases.iter().any(|lease| lease.lease_id == first));
    assert!(leases.iter().any(|lease| lease.lease_id == second));
}

#[tokio::test]
async fn focus_waiters_are_fifo_and_an_aborted_waiter_leaves_the_queue() {
    let (broker, _adapter) = granted_broker().await;
    let scope = child_scope();
    open_lease(&broker, &scope, "computer-1").await;

    let holder = broker
        .acquire_focus(&scope, "computer-1")
        .await
        .expect("the first caller owns focus");
    let first = tokio::spawn({
        let broker = broker.clone();
        let scope = scope.clone();
        async move { broker.acquire_focus(&scope, "computer-1").await }
    });
    wait_for_waiters(&broker, "computer-1", 1).await;
    let second = tokio::spawn({
        let broker = broker.clone();
        let scope = scope.clone();
        async move { broker.acquire_focus(&scope, "computer-1").await }
    });
    wait_for_waiters(&broker, "computer-1", 2).await;

    drop(holder);
    let first_permit = first
        .await
        .expect("the first task joins")
        .expect("the first waiter gets focus");
    assert_eq!(broker.focus_waiter_count("computer-1"), 1);
    drop(first_permit);
    let second_permit = second
        .await
        .expect("the second task joins")
        .expect("the second waiter gets focus");
    drop(second_permit);

    let holder = broker
        .acquire_focus(&scope, "computer-1")
        .await
        .expect("focus is free again");
    let aborted = tokio::spawn({
        let broker = broker.clone();
        let scope = scope.clone();
        async move { broker.acquire_focus(&scope, "computer-1").await }
    });
    wait_for_waiters(&broker, "computer-1", 1).await;
    aborted.abort();
    assert!(aborted
        .await
        .expect_err("the waiter was aborted")
        .is_cancelled());
    wait_for_waiters(&broker, "computer-1", 0).await;
    drop(holder);

    let next = tokio::time::timeout(
        Duration::from_secs(1),
        broker.acquire_focus(&scope, "computer-1"),
    )
    .await
    .expect("an aborted waiter cannot block the queue")
    .expect("the next caller gets focus");
    drop(next);
}

async fn wait_for_waiters(broker: &ComputerBroker, computer_id: &str, expected: usize) {
    tokio::time::timeout(Duration::from_secs(1), async {
        loop {
            if broker.focus_waiter_count(computer_id) == expected {
                return;
            }
            tokio::task::yield_now().await;
        }
    })
    .await
    .expect("the focus queue reaches the expected size");
}

#[tokio::test]
async fn operations_for_one_chat_are_serialized() {
    let adapter = Arc::new(FakeComputerAdapter::new(ADAPTER));
    adapter.set_observe_delay(Duration::from_millis(80));
    let broker = broker_with(adapter.clone(), DEFAULT_OBSERVATION_TTL);
    broker
        .grant_root(&root_scope(), profile("Root"))
        .expect("the root is granted");
    let scope = root_scope();
    let lease = open_lease(&broker, &scope, "computer-1").await;

    let first = tokio::spawn({
        let broker = broker.clone();
        let scope = scope.clone();
        let lease = lease.clone();
        async move {
            broker
                .execute(&scope, OperationRequest::Observe(ObserveArgs::new(lease)))
                .await
        }
    });
    wait_for_observe_calls(&adapter, 1).await;
    let second = tokio::spawn({
        let broker = broker.clone();
        let scope = scope.clone();
        let lease = lease.clone();
        async move {
            broker
                .execute(&scope, OperationRequest::Observe(ObserveArgs::new(lease)))
                .await
        }
    });
    tokio::time::sleep(Duration::from_millis(20)).await;
    assert_eq!(observe_call_count(&adapter), 1);
    first
        .await
        .expect("the first task joins")
        .expect("the first observe works");
    second
        .await
        .expect("the second task joins")
        .expect("the second observe works");
    assert_eq!(observe_call_count(&adapter), 2);
}

async fn wait_for_observe_calls(adapter: &Arc<FakeComputerAdapter>, expected: usize) {
    tokio::time::timeout(Duration::from_secs(1), async {
        loop {
            if observe_call_count(adapter) == expected {
                return;
            }
            tokio::task::yield_now().await;
        }
    })
    .await
    .expect("the adapter reaches the expected observe count");
}

fn observe_call_count(adapter: &Arc<FakeComputerAdapter>) -> usize {
    adapter
        .calls()
        .iter()
        .filter(|call| matches!(call, FakeAdapterCall::Observe { .. }))
        .count()
}

#[tokio::test]
async fn a_late_observation_is_withheld_after_takeover() {
    let adapter = Arc::new(FakeComputerAdapter::new(ADAPTER));
    adapter.set_observe_delay(Duration::from_millis(120));
    let broker = broker_with(adapter.clone(), DEFAULT_OBSERVATION_TTL);
    broker
        .grant_root(&root_scope(), profile("Root"))
        .expect("the root is granted");
    broker
        .join_crew(&child_scope(), profile("Child"))
        .expect("the child joins");
    let child = child_scope();
    let lease = open_lease(&broker, &child, "computer-1").await;

    let observing = tokio::spawn({
        let broker = broker.clone();
        let scope = child.clone();
        let lease = lease.clone();
        async move {
            broker
                .execute(&scope, OperationRequest::Observe(ObserveArgs::new(lease)))
                .await
        }
    });
    wait_for_observe_calls(&adapter, 1).await;
    broker
        .execute(&root_scope(), OperationRequest::Takeover)
        .await
        .expect("takeover succeeds");

    let error = observing
        .await
        .expect("the observe task joins")
        .expect_err("the late observation is withheld");
    assert_eq!(error.code, BrokerErrorCode::ObservationRequired);
    assert_eq!(error.fresh_observation_required, Some(true));
}

#[tokio::test]
async fn observations_expire_and_actions_consume_them() {
    let adapter = Arc::new(FakeComputerAdapter::new(ADAPTER));
    let broker = broker_with(adapter.clone(), Duration::from_millis(20));
    broker
        .grant_root(&root_scope(), profile("Root"))
        .expect("the root is granted");
    let scope = root_scope();
    let lease = open_lease(&broker, &scope, "computer-1").await;

    let expired_observation = observe(&broker, &scope, &lease).await;
    tokio::time::sleep(Duration::from_millis(40)).await;
    let expired = broker
        .execute(
            &scope,
            OperationRequest::Act(ActArgs::new(
                lease.clone(),
                expired_observation.observation_id.clone(),
                ComputerAction::Click {
                    point: Point::new(10, 10),
                },
            )),
        )
        .await
        .expect_err("an expired observation cannot act");
    assert_eq!(expired.code, BrokerErrorCode::ObservationExpired);

    let observation = observe(&broker, &scope, &lease).await;
    broker
        .execute(
            &scope,
            OperationRequest::Act(ActArgs::new(
                lease.clone(),
                observation.observation_id.clone(),
                ComputerAction::Click {
                    point: Point::new(10, 10),
                },
            )),
        )
        .await
        .expect("the first action consumes the observation");
    let consumed = broker
        .execute(
            &scope,
            OperationRequest::Act(ActArgs::new(
                lease.clone(),
                observation.observation_id,
                ComputerAction::Click {
                    point: Point::new(10, 10),
                },
            )),
        )
        .await
        .expect_err("an observation cannot be reused");
    assert_eq!(consumed.code, BrokerErrorCode::ObservationRequired);
}

#[tokio::test]
async fn takeover_aborts_input_pauses_and_is_idempotent() {
    let (broker, adapter) = granted_broker().await;
    let child = child_scope();
    open_lease(&broker, &child, "computer-1").await;

    let first = broker
        .execute(&root_scope(), OperationRequest::Takeover)
        .await
        .expect("takeover succeeds");
    let generation = first
        .handoff_generation
        .expect("the handoff generation is reported");
    let second = broker
        .execute(&root_scope(), OperationRequest::Takeover)
        .await
        .expect("the second takeover is idempotent");
    assert_eq!(second.handoff_generation, Some(generation));
    assert_eq!(
        adapter
            .calls()
            .iter()
            .filter(|call| matches!(call, FakeAdapterCall::AbortInput { .. }))
            .count(),
        1
    );
    assert!(adapter
        .calls()
        .iter()
        .any(|call| matches!(call, FakeAdapterCall::Pause { .. })));
}

#[tokio::test]
async fn continue_requires_the_matching_live_paused_lease() {
    let (broker, adapter) = granted_broker().await;
    let child = child_scope();
    let lease = open_lease(&broker, &child, "computer-1").await;
    let takeover = broker
        .execute(&root_scope(), OperationRequest::Takeover)
        .await
        .expect("takeover succeeds");
    let generation = takeover
        .handoff_generation
        .expect("the generation is reported");

    let wrong = broker
        .execute(
            &child,
            OperationRequest::Continue(ContinueArgs::new(
                lease.clone(),
                generation.wrapping_add(1),
            )),
        )
        .await
        .expect_err("a stale generation cannot continue");
    assert_eq!(wrong.code, BrokerErrorCode::SessionPaused);

    adapter.set_can_continue(false);
    let cannot = broker
        .execute(
            &child,
            OperationRequest::Continue(ContinueArgs::new(lease.clone(), generation)),
        )
        .await
        .expect_err("the native helper must allow continuation");
    assert_eq!(cannot.code, BrokerErrorCode::PersonInterrupted);

    adapter.set_can_continue(true);
    broker
        .execute(
            &child,
            OperationRequest::Continue(ContinueArgs::new(lease.clone(), generation)),
        )
        .await
        .expect("the matching lease continues");
    broker
        .execute(
            &child,
            OperationRequest::Continue(ContinueArgs::new(lease, generation)),
        )
        .await
        .expect_err("an ended or resumed lease is not resurrected");
}

#[tokio::test]
async fn takeover_after_a_completed_continue_starts_a_new_generation() {
    let (broker, adapter) = granted_broker().await;
    let child = child_scope();
    let lease = open_lease(&broker, &child, "computer-1").await;

    let first = broker
        .execute(&root_scope(), OperationRequest::Takeover)
        .await
        .expect("takeover succeeds");
    let first_generation = first
        .handoff_generation
        .expect("the handoff generation is reported");
    let child_member = broker
        .inventory(&root_scope())
        .expect("the crew inventory is visible")
        .members
        .into_iter()
        .find(|member| member.trusted_session_id == CHILD)
        .expect("the child is visible");
    assert_eq!(child_member.state, MemberState::Paused);

    broker
        .execute(
            &child,
            OperationRequest::Continue(ContinueArgs::new(lease.clone(), first_generation)),
        )
        .await
        .expect("the matching lease continues");

    let second = broker
        .execute(&root_scope(), OperationRequest::Takeover)
        .await
        .expect("a later takeover starts a new handoff");
    let second_generation = second
        .handoff_generation
        .expect("the new handoff generation is reported");
    assert_ne!(second_generation, first_generation);
    assert_eq!(
        adapter
            .calls()
            .iter()
            .filter(|call| matches!(call, FakeAdapterCall::AbortInput { .. }))
            .count(),
        2
    );
}

#[tokio::test]
async fn end_turn_releases_only_the_addressed_session() {
    let (broker, _adapter) = granted_broker().await;
    let root = root_scope();
    let child = child_scope();
    let root_lease = open_lease(&broker, &root, "computer-root").await;
    let child_lease = open_lease(&broker, &child, "computer-child").await;
    let takeover = broker
        .execute(&root, OperationRequest::Takeover)
        .await
        .expect("takeover succeeds");
    let generation = takeover
        .handoff_generation
        .expect("the generation is reported");

    broker
        .execute(&child, OperationRequest::EndTurn)
        .await
        .expect("the child ends its turn");

    assert!(broker
        .leases_for_session(&child)
        .expect("the child grant remains")
        .is_empty());
    let root_leases = broker
        .leases_for_session(&root)
        .expect("the root grant remains");
    assert_eq!(root_leases.len(), 1);
    assert_eq!(root_leases[0].lease_id, root_lease);
    assert!(root_leases[0].paused);
    assert_ne!(root_leases[0].lease_id, child_lease);
    broker
        .execute(
            &root,
            OperationRequest::Continue(ContinueArgs::new(root_lease, generation)),
        )
        .await
        .expect("end-turn retained the crew handoff state");
}

#[tokio::test]
async fn stop_is_crew_wide_and_disables_every_grant() {
    let (broker, adapter) = granted_broker().await;
    let root = root_scope();
    let child = child_scope();
    open_lease(&broker, &root, "computer-root").await;
    open_lease(&broker, &child, "computer-child").await;

    let receipt = broker
        .execute(&root, OperationRequest::Stop)
        .await
        .expect("stop succeeds");
    assert_eq!(receipt.status, ReceiptStatus::Completed);
    assert_eq!(adapter.active_session_count(), 0);
    let error = broker
        .execute(
            &child,
            OperationRequest::Observe(ObserveArgs::new(
                LeaseId::parse("does-not-matter").expect("a test id"),
            )),
        )
        .await
        .expect_err("a stopped child grant is disabled");
    assert_eq!(error.code, BrokerErrorCode::SessionRequired);
}

#[tokio::test]
async fn uncertain_cleanup_retains_the_reservation() {
    let (broker, adapter) = granted_broker().await;
    adapter.set_cleanup_uncertain(true);
    let root = root_scope();
    open_lease(&broker, &root, "computer-1").await;
    let receipt = broker
        .execute(&root, OperationRequest::Stop)
        .await
        .expect("stop returns a partial receipt");
    assert_eq!(receipt.status, ReceiptStatus::Uncertain);
    assert!(receipt.may_have_acted);
    assert!(!receipt.actions_replayed);
    assert_eq!(
        receipt.error.expect("cleanup has a stable error").code,
        BrokerErrorCode::CleanupPending
    );
    assert_eq!(adapter.active_session_count(), 1);

    let other_root = TrustedRequester::root(OTHER, "chat_other");
    broker
        .grant_root(&other_root, profile("Other root"))
        .expect("an independent root is granted");
    let busy = broker
        .execute(
            &other_root,
            OperationRequest::Open(OpenArgs::new(ADAPTER, "computer-1", "paint")),
        )
        .await
        .expect_err("the uncertain native lease still owns its computer");
    assert_eq!(busy.code, BrokerErrorCode::ComputerBusy);
}

#[tokio::test]
async fn duplicate_receipts_are_idempotent_and_conflicts_dispatch_nothing() {
    let (broker, adapter) = granted_broker().await;
    let scope = child_scope();
    let args = OpenArgs::new(ADAPTER, "computer-1", "notepad");
    let first = broker
        .execute(&scope, OperationRequest::Open(args.clone()))
        .await
        .expect("the first open succeeds");
    let opens_before = adapter
        .calls()
        .iter()
        .filter(|call| matches!(call, FakeAdapterCall::Open { .. }))
        .count();
    let duplicate = broker
        .execute_with_request(
            &scope,
            &first.request_id,
            OperationRequest::Open(args.clone()),
        )
        .await
        .expect("the duplicate returns the original receipt");
    assert_eq!(duplicate, first);
    assert_eq!(
        adapter
            .calls()
            .iter()
            .filter(|call| matches!(call, FakeAdapterCall::Open { .. }))
            .count(),
        opens_before
    );

    let conflict = broker
        .execute_with_request(
            &scope,
            &first.request_id,
            OperationRequest::Open(OpenArgs::new(ADAPTER, "computer-2", "paint")),
        )
        .await
        .expect_err("the same id cannot carry different input");
    assert_eq!(conflict.code, BrokerErrorCode::RequestConflict);
    assert_eq!(
        adapter
            .calls()
            .iter()
            .filter(|call| matches!(call, FakeAdapterCall::Open { .. }))
            .count(),
        opens_before
    );
}

#[tokio::test]
async fn out_of_bounds_actions_are_not_dispatched() {
    let (broker, adapter) = granted_broker().await;
    let scope = child_scope();
    let lease = open_lease(&broker, &scope, "computer-1").await;
    let observation = observe(&broker, &scope, &lease).await;
    let error = broker
        .execute(
            &scope,
            OperationRequest::Act(ActArgs::new(
                lease,
                observation.observation_id,
                ComputerAction::Click {
                    point: Point::new(2000, 2000),
                },
            )),
        )
        .await
        .expect_err("the point is outside the observed frame");
    assert_eq!(error.code, BrokerErrorCode::OutOfBounds);
    assert!(!adapter
        .calls()
        .iter()
        .any(|call| matches!(call, FakeAdapterCall::Act { .. })));
}

#[tokio::test]
async fn root_sees_the_crew_but_a_child_sees_only_itself() {
    let (broker, _adapter) = granted_broker().await;
    let root_inventory = broker
        .inventory(&root_scope())
        .expect("the root inventory is visible");
    assert_eq!(root_inventory.members.len(), 2);
    assert!(root_inventory
        .members
        .iter()
        .any(|member| member.trusted_session_id == ROOT));
    assert!(root_inventory
        .members
        .iter()
        .any(|member| member.trusted_session_id == CHILD));

    let child_inventory = broker
        .inventory(&child_scope())
        .expect("the child inventory is visible");
    assert_eq!(child_inventory.members.len(), 1);
    assert_eq!(child_inventory.members[0].trusted_session_id, CHILD);
    assert_eq!(child_inventory.viewer_session_id, CHILD);
}

#[tokio::test]
async fn operation_arguments_do_not_accept_native_root_or_receipt_ids() {
    // The model-visible operation payload carries only broker lease and
    // observation ids plus ordinary operation data.  Native session ids are
    // adapter output, the canonical root is trusted scope, and a receipt id
    // can only be obtained from a broker receipt (RequestId has no public
    // constructor or parser).
    let args = OpenArgs::new(ADAPTER, "computer-1", "notepad");
    let operation = OperationRequest::Open(args);
    assert_eq!(operation.kind(), OperationKind::Open);

    let trusted = TrustedRequester::child(CHILD, ROOT, Some(ROOT.to_owned()), CHAT_CHILD);
    assert_eq!(trusted.canonical_root_session_id(), ROOT);
    assert_eq!(trusted.session_id(), CHILD);

    let serialized = serde_json::to_value(&operation).unwrap_or({
        // OperationRequest intentionally need not be serializable.  Its type
        // boundary is still checked by the compiler above.
        serde_json::Value::Null
    });
    if !serialized.is_null() {
        let object = serialized
            .as_object()
            .expect("an operation serializes as an object");
        assert!(!object.contains_key("native_session_id"));
        assert!(!object.contains_key("root_id"));
        assert!(!object.contains_key("request_id"));
    }
}

#[tokio::test]
async fn the_error_envelope_is_stable_and_machine_readable() {
    let error = BrokerError::observation_expired("expired");
    let json = serde_json::to_value(&error).expect("the error serializes");
    assert_eq!(json["ok"], false);
    assert_eq!(json["code"], "observation_expired");
    assert_eq!(json["message"], "expired");
    assert_eq!(json["next"], "observe");
    assert_eq!(json["fresh_observation_required"], true);
}

#[tokio::test]
async fn a_channel_can_carry_a_receipt_without_exposing_a_constructor() {
    let (broker, _adapter) = granted_broker().await;
    let (sender, receiver) = oneshot::channel();
    let scope = child_scope();
    tokio::spawn(async move {
        let receipt = broker
            .execute(
                &scope,
                OperationRequest::Open(OpenArgs::new(ADAPTER, "computer-1", "notepad")),
            )
            .await
            .expect("the open succeeds");
        sender.send(receipt).expect("the receipt is delivered");
    });
    let receipt = receiver.await.expect("the receipt arrives");
    assert!(!receipt.request_id.as_str().is_empty());
}

#[tokio::test]
async fn operations_are_bound_to_the_grant_canonical_chat() {
    let (broker, _adapter) = granted_broker().await;
    let root = root_scope();
    let lease = open_lease(&broker, &root, "computer-1").await;

    // A different chat id bound to the same session is rejected: the grant is
    // bound to its canonical conversation.
    let foreign = TrustedRequester::root(ROOT, "foreign_chat");
    let err = broker
        .execute(
            &foreign,
            OperationRequest::Observe(ObserveArgs::new(lease.clone())),
        )
        .await
        .expect_err("a foreign chat cannot use the grant");
    assert_eq!(err.code, BrokerErrorCode::SessionUnknown);

    // The original chat still works.
    broker
        .execute(&root, OperationRequest::Observe(ObserveArgs::new(lease)))
        .await
        .expect("the original chat can observe");
}

#[tokio::test]
async fn bounded_ancestry_depth_rejects_deep_chains() {
    let (broker, _adapter) = broker();
    broker
        .grant_root(&root_scope(), profile("Root"))
        .expect("the root is granted");

    // Build a chain up to the maximum allowed depth.
    let mut parent = Some(ROOT.to_owned());
    for i in 0..MAX_ANCESTRY_DEPTH {
        let child = format!("child_{i}");
        let scope = TrustedRequester::child(&child, ROOT, parent.clone(), format!("chat_{i}"));
        broker
            .join_crew(&scope, profile(&child))
            .expect("child joins within the depth bound");
        parent = Some(child);
    }

    // One more level exceeds the bound and is rejected.
    let too_deep = TrustedRequester::child("too_deep", ROOT, parent.clone(), "chat_too_deep");
    let err = broker
        .join_crew(&too_deep, profile("Too Deep"))
        .expect_err("excess ancestry depth is rejected");
    assert_eq!(err.code, BrokerErrorCode::InvalidArguments);
}

#[tokio::test]
async fn discover_and_status_are_model_operations() {
    let (broker, _adapter) = granted_broker().await;
    let scope = child_scope();
    let lease = open_lease(&broker, &scope, "computer-1").await;

    let discover = broker
        .execute_model(&scope, ModelOperationRequest::Discover(DiscoverArgs::new()))
        .await
        .expect("discover is a model operation");
    assert_eq!(discover.operation, OperationKind::Discover);

    let status = broker
        .execute_model(
            &scope,
            ModelOperationRequest::Status(StatusArgs::new(lease.clone())),
        )
        .await
        .expect("status is a model operation");
    assert_eq!(status.operation, OperationKind::Status);
    assert_eq!(status.lease_ids, vec![lease]);
}

#[tokio::test]
async fn zoom_is_read_only_observation_bound_and_non_consuming() {
    let (broker, _adapter) = granted_broker().await;
    let scope = child_scope();
    let lease = open_lease(&broker, &scope, "computer-1").await;
    let obs = observe(&broker, &scope, &lease).await;

    // Zoom is observation-bound: it must be anchored to a live observation.
    let zoom = broker
        .execute(
            &scope,
            OperationRequest::Zoom(ZoomArgs::new(
                lease.clone(),
                obs.observation_id.clone(),
                ObservationRect::new(0, 0, 320, 180),
            )),
        )
        .await
        .expect("zoom succeeds");
    assert_eq!(zoom.operation, OperationKind::Zoom);
    // The crop is not an actionable observation of its own.
    assert!(zoom.observation.is_none());
    let image = zoom.image.expect("zoom returns image metadata");
    assert_eq!(image.source_observation_id, obs.observation_id);
    assert_eq!(image.frame.width, 320);
    assert_eq!(image.frame.height, 180);
    assert_eq!(image.mime_type, "image/png");
    assert!(image.byte_len > 0);

    // The bytes are claimed separately, and they are the exact crop.
    let claimed = broker
        .claim_image(&scope, &image.image_id)
        .expect("the owner claims the image");
    assert_eq!(claimed.image_id, image.image_id);
    assert_eq!(claimed.png.len(), image.byte_len);
    assert!(claimed.png.starts_with(b"\x89PNG\r\n\x1a\n"));

    // Zoom is non-consuming: the input observation is still usable to act.
    broker
        .execute(
            &scope,
            OperationRequest::Act(ActArgs::new(
                lease.clone(),
                obs.observation_id.clone(),
                ComputerAction::Click {
                    point: Point::new(5, 5),
                },
            )),
        )
        .await
        .expect("the observation is still usable after a read-only zoom");
}

#[tokio::test]
async fn a_zoom_rectangle_outside_the_observed_frame_is_refused() {
    let (broker, adapter) = granted_broker().await;
    let scope = child_scope();
    let lease = open_lease(&broker, &scope, "computer-1").await;
    let obs = observe(&broker, &scope, &lease).await;

    let err = broker
        .execute(
            &scope,
            OperationRequest::Zoom(ZoomArgs::new(
                lease.clone(),
                obs.observation_id.clone(),
                ObservationRect::new(1900, 0, 64, 64),
            )),
        )
        .await
        .expect_err("a rectangle outside the frame is refused");
    assert_eq!(err.code, BrokerErrorCode::OutOfBounds);
    // The adapter was never asked to crop.
    assert!(!adapter
        .calls()
        .iter()
        .any(|call| matches!(call, FakeAdapterCall::Zoom { .. })));
}

#[tokio::test]
async fn a_takeover_withholds_an_image_that_was_observed_before_it() {
    let (broker, _adapter) = granted_broker().await;
    let scope = child_scope();
    let lease = open_lease(&broker, &scope, "computer-1").await;
    let receipt = broker
        .execute(
            &scope,
            OperationRequest::Observe(ObserveArgs::new(lease.clone())),
        )
        .await
        .expect("the native window is observed");
    let image = receipt
        .image
        .expect("the observation carries image metadata");

    // The root takes over, which invalidates the child's observations.
    broker
        .execute(&root_scope(), OperationRequest::Takeover)
        .await
        .expect("the root takes over");

    let err = broker
        .claim_image(&scope, &image.image_id)
        .expect_err("the image is withheld after a takeover");
    assert_eq!(err.code, BrokerErrorCode::ObservationRequired);
}

#[tokio::test]
async fn another_session_cannot_claim_an_image() {
    let (broker, _adapter) = granted_broker().await;
    let scope = child_scope();
    let lease = open_lease(&broker, &scope, "computer-1").await;
    let receipt = broker
        .execute(
            &scope,
            OperationRequest::Observe(ObserveArgs::new(lease.clone())),
        )
        .await
        .expect("the native window is observed");
    let image = receipt
        .image
        .expect("the observation carries image metadata");

    let err = broker
        .claim_image(&other_scope(), &image.image_id)
        .expect_err("another session cannot claim the image");
    assert_eq!(err.code, BrokerErrorCode::SessionUnknown);
}

#[tokio::test]
async fn a_receipt_never_carries_the_image_bytes() {
    let (broker, _adapter) = granted_broker().await;
    let scope = child_scope();
    let lease = open_lease(&broker, &scope, "computer-1").await;
    let receipt = broker
        .execute(
            &scope,
            OperationRequest::Observe(ObserveArgs::new(lease.clone())),
        )
        .await
        .expect("the native window is observed");
    let encoded = serde_json::to_string(&receipt).expect("the receipt serializes");
    assert!(!encoded.contains("png_base64"));
    assert!(!encoded.contains("iVBORw0KGgo"));
    assert!(receipt.image.is_some());
}

#[tokio::test]
async fn a_consumed_observation_withholds_its_image() {
    let (broker, _adapter) = granted_broker().await;
    let scope = child_scope();
    let lease = open_lease(&broker, &scope, "computer-1").await;
    let receipt = broker
        .execute(
            &scope,
            OperationRequest::Observe(ObserveArgs::new(lease.clone())),
        )
        .await
        .expect("the native window is observed");
    let observation = receipt.observation.expect("an observation");
    let image = receipt.image.expect("image metadata");

    broker
        .execute(
            &scope,
            OperationRequest::Act(ActArgs::new(
                lease.clone(),
                observation.observation_id,
                ComputerAction::Click {
                    point: Point::new(5, 5),
                },
            )),
        )
        .await
        .expect("the observation is consumed");

    let err = broker
        .claim_image(&scope, &image.image_id)
        .expect_err("a consumed observation withholds its image");
    assert_eq!(err.code, BrokerErrorCode::ObservationRequired);
}

#[tokio::test]
async fn a_cleanup_in_flight_blocks_new_observations() {
    let (broker, adapter) = granted_broker().await;
    let scope = child_scope();
    let lease = open_lease(&broker, &scope, "computer-1").await;

    // The fake adapter is uncertain, so the lease stays reserved as
    // `CleanupPending` after the close.
    adapter.set_cleanup_uncertain(true);
    let close = broker
        .execute(
            &scope,
            OperationRequest::Close(CloseArgs::new(lease.clone())),
        )
        .await
        .expect("close returns a receipt");
    assert_eq!(close.status, ReceiptStatus::Uncertain);

    let err = broker
        .execute(
            &scope,
            OperationRequest::Observe(ObserveArgs::new(lease.clone())),
        )
        .await
        .expect_err("a pending cleanup blocks a new observation");
    assert_eq!(err.code, BrokerErrorCode::CleanupPending);
}

#[tokio::test]
async fn trusted_cleanup_retry_remains_usable_after_stop_disables_grant() {
    let (broker, adapter) = granted_broker().await;
    adapter.set_cleanup_uncertain(true);
    let root = root_scope();
    let lease = open_lease(&broker, &root, "computer-1").await;

    let stop = broker
        .execute(&root, OperationRequest::Stop)
        .await
        .expect("stop returns uncertain");
    assert_eq!(stop.status, ReceiptStatus::Uncertain);

    // The grant is disabled, so ordinary operations are rejected.
    let err = broker
        .execute(
            &root,
            OperationRequest::Observe(ObserveArgs::new(lease.clone())),
        )
        .await
        .expect_err("a disabled grant rejects observe");
    assert_eq!(err.code, BrokerErrorCode::SessionRequired);

    // The trusted cleanup retry remains usable despite the disabled grant.
    adapter.set_cleanup_uncertain(false);
    let retry = broker
        .retry_lease_cleanup(&root, &lease)
        .await
        .expect("retry cleanup works");
    assert_eq!(retry.status, ReceiptStatus::Completed);
    assert!(retry.lease_ids.is_empty());
    assert_eq!(adapter.active_session_count(), 0);
}

#[tokio::test]
async fn failed_open_retains_its_reservation() {
    let (broker, adapter) = granted_broker().await;
    adapter.set_open_busy(true);
    let scope = child_scope();

    let err = broker
        .execute(
            &scope,
            OperationRequest::Open(OpenArgs::new(ADAPTER, "computer-1", "notepad")),
        )
        .await
        .expect_err("the open fails");
    assert_eq!(err.code, BrokerErrorCode::WindowBusy);

    // The reservation is retained, so the computer stays busy.
    let busy = broker
        .execute(
            &scope,
            OperationRequest::Open(OpenArgs::new(ADAPTER, "computer-1", "paint")),
        )
        .await
        .expect_err("the failed open still reserves the computer");
    assert_eq!(busy.code, BrokerErrorCode::ComputerBusy);
}
