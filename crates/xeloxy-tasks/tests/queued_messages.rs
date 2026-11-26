use xeloxy_tasks::{QueuedMessage, TaskStore};

fn store() -> (tempfile::TempDir, TaskStore) {
    let dir = tempfile::tempdir().expect("temporary directory");
    let store = TaskStore::open(dir.path().join("tasks.redb")).expect("task store");
    (dir, store)
}

fn queued_message(
    id: &str,
    conversation_id: &str,
    delivery: &str,
    created_at_ms: u64,
    steer_order: Option<u64>,
) -> QueuedMessage {
    QueuedMessage {
        id: id.to_string(),
        conversation_id: conversation_id.to_string(),
        text: format!("text for {id}"),
        delivery: delivery.to_string(),
        run_id: "run-1".to_string(),
        model: None,
        effort: None,
        engine: None,
        workspace: None,
        owner_run_id: None,
        steer_order,
        created_at_ms,
        status: "queued".to_string(),
        reason: None,
        admission_message_id: None,
        attempts: 0,
        updated_at_ms: created_at_ms,
    }
}

#[test]
fn queued_messages_round_trip_and_are_ordered() {
    let (_dir, store) = store();
    let ordinary_old = queued_message("qmsg_old", "cnv_one", "queue", 10, None);
    let ordinary_new = queued_message("qmsg_new", "cnv_one", "queue", 20, None);
    let steer_second = queued_message("qmsg_steer_2", "cnv_one", "steer", 30, Some(2));
    let steer_first = queued_message("qmsg_steer_1", "cnv_one", "steer", 40, Some(1));
    let other = queued_message("qmsg_other", "cnv_two", "queue", 5, None);

    for message in [
        &ordinary_old,
        &ordinary_new,
        &steer_second,
        &steer_first,
        &other,
    ] {
        store.put_queued_message(message).expect("queue message");
    }

    let mut replacement = ordinary_old.clone();
    replacement.text = "replacement text".to_string();
    store
        .put_queued_message(&replacement)
        .expect("upsert message");
    let loaded = store
        .queued_message("qmsg_old")
        .expect("read message")
        .expect("message exists");
    assert_eq!(loaded.text, "replacement text");

    let listed = store.queued_messages("cnv_one").expect("list messages");
    let ids: Vec<&str> = listed.iter().map(|message| message.id.as_str()).collect();
    assert_eq!(
        ids,
        ["qmsg_steer_1", "qmsg_steer_2", "qmsg_old", "qmsg_new"]
    );

    let mut updated = store
        .queued_message("qmsg_new")
        .expect("read message")
        .expect("message exists");
    updated.status = "unknown".to_string();
    updated.reason = Some("admission was not confirmed".to_string());
    updated.admission_message_id = Some("msg_1".to_string());
    updated.attempts = 2;
    store
        .update_queued_message(&updated)
        .expect("update message");
    let updated = store
        .queued_message("qmsg_new")
        .expect("read message")
        .expect("message exists");
    assert_eq!(updated.status, "unknown");
    assert_eq!(
        updated.reason.as_deref(),
        Some("admission was not confirmed")
    );
    assert_eq!(updated.admission_message_id.as_deref(), Some("msg_1"));
    assert_eq!(updated.attempts, 2);

    assert!(store
        .remove_queued_message("qmsg_old")
        .expect("remove message"));
    assert!(!store
        .remove_queued_message("qmsg_old")
        .expect("remove message"));
    assert!(store
        .queued_message("qmsg_old")
        .expect("read message")
        .is_none());
}

#[test]
fn queue_generations_are_durable_and_monotonic() {
    let (_dir, store) = store();
    assert_eq!(
        store.queue_generation("cnv_one").expect("read generation"),
        0
    );
    assert_eq!(
        store
            .bump_queue_generation("cnv_one")
            .expect("bump generation"),
        1
    );
    assert_eq!(
        store.queue_generation("cnv_one").expect("read generation"),
        1
    );
    assert_eq!(
        store
            .bump_queue_generation("cnv_one")
            .expect("bump generation"),
        2
    );
    assert_eq!(
        store.queue_generation("cnv_one").expect("read generation"),
        2
    );
    assert_eq!(
        store.queue_generation("cnv_two").expect("read generation"),
        0
    );
}

#[test]
fn a_queued_message_can_be_claimed_once() {
    let (_dir, store) = store();
    let message = queued_message("qmsg_claim", "cnv_one", "queue", 10, None);
    store.put_queued_message(&message).expect("queue message");

    let generation = store.queue_generation("cnv_one").expect("read generation");
    assert!(store
        .claim_queued_message(&message.id, generation)
        .expect("claim message"));

    let claimed = store
        .queued_message(&message.id)
        .expect("read message")
        .expect("message exists");
    assert_eq!(claimed.status, "sending");
    assert_eq!(claimed.attempts, 1);

    assert!(!store
        .claim_queued_message(&message.id, generation)
        .expect("claim message again"));
}

#[test]
fn a_generation_mismatched_claim_leaves_the_message_queued() {
    let (_dir, store) = store();
    let message = queued_message("qmsg_stale", "cnv_one", "queue", 10, None);
    store.put_queued_message(&message).expect("queue message");

    let old_generation = store.queue_generation("cnv_one").expect("read generation");
    let new_generation = store
        .bump_queue_generation("cnv_one")
        .expect("bump generation");
    assert_ne!(old_generation, new_generation);

    assert!(!store
        .claim_queued_message(&message.id, old_generation)
        .expect("claim stale message"));
    let unchanged = store
        .queued_message(&message.id)
        .expect("read message")
        .expect("message exists");
    assert_eq!(unchanged.status, "queued");
    assert_eq!(unchanged.attempts, 0);
}

#[test]
fn an_existing_database_opens_with_the_new_queue_tables() {
    let dir = tempfile::tempdir().expect("temporary directory");
    let path = dir.path().join("tasks.redb");

    let old_database = redb::Database::create(&path).expect("create old database");
    let write = old_database.begin_write().expect("begin write");
    {
        let tasks: redb::TableDefinition<&str, &[u8]> = redb::TableDefinition::new("tasks");
        let mut table = write.open_table(tasks).expect("open old table");
        table
            .insert("old", b"row".as_slice())
            .expect("write old row");
    }
    write.commit().expect("commit old database");
    drop(old_database);

    let store = TaskStore::open(&path).expect("open existing database");
    assert_eq!(
        store.queue_generation("cnv_one").expect("read generation"),
        0
    );
    let message = queued_message("qmsg_after_open", "cnv_one", "queue", 10, None);
    store.put_queued_message(&message).expect("queue message");
    assert!(store
        .queued_message(&message.id)
        .expect("read message")
        .is_some());
}
