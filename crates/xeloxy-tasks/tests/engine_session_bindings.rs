use std::path::Path;

use xeloxy_tasks::{Conversation, EngineSession, TaskStore};

fn store() -> (tempfile::TempDir, TaskStore) {
    let dir = tempfile::tempdir().expect("temporary directory");
    let store = TaskStore::open(dir.path().join("tasks.redb")).expect("task store");
    (dir, store)
}

fn engine_session(conversation_id: &str, engine: &str, session_id: &str) -> EngineSession {
    EngineSession {
        conversation_id: conversation_id.to_string(),
        engine: engine.to_string(),
        session_id: session_id.to_string(),
        synced_messages: 0,
        created_at_ms: 10,
        last_used_ms: 20,
    }
}

#[test]
fn an_engine_session_resolves_to_its_canonical_conversation() {
    let (_dir, store) = store();
    store
        .put_engine_session(&engine_session("cnv_one", "opencode", "ses_shared"))
        .expect("bind the first conversation");
    store
        .put_engine_session(&engine_session("cnv_two", "rig", "ses_shared"))
        .expect("bind the second conversation");

    assert_eq!(
        store
            .conversation_for_engine_session("opencode", "ses_shared")
            .expect("resolve the OpenCode session"),
        Some("cnv_one".to_string())
    );
    assert_eq!(
        store
            .conversation_for_engine_session(" OpenCode ", "ses_shared")
            .expect("resolve with a differently cased engine"),
        Some("cnv_one".to_string())
    );
    assert_eq!(
        store
            .conversation_for_engine_session("rig", "ses_shared")
            .expect("resolve the Rig session"),
        Some("cnv_two".to_string())
    );
    assert_eq!(
        store
            .conversation_for_engine_session("opencode", "ses_missing")
            .expect("resolve an unknown session"),
        None
    );
}

#[test]
fn the_same_conversation_can_bind_the_same_engine_session_idempotently() {
    let (_dir, store) = store();
    let mut first = engine_session("cnv_one", "opencode", "ses_one");
    store.put_engine_session(&first).expect("bind the session");

    first.synced_messages = 7;
    first.last_used_ms = 30;
    store
        .put_engine_session(&first)
        .expect("repeat the same binding");

    assert_eq!(
        store
            .conversation_for_engine_session("opencode", "ses_one")
            .expect("resolve the session"),
        Some("cnv_one".to_string())
    );
    let loaded = store
        .engine_session("cnv_one", "opencode")
        .expect("read the forward binding")
        .expect("the forward binding exists");
    assert_eq!(loaded.synced_messages, 7);
    assert_eq!(loaded.last_used_ms, 30);
}

#[test]
fn an_engine_session_cannot_be_rebound_to_another_conversation() {
    let (_dir, store) = store();
    store
        .put_engine_session(&engine_session("cnv_one", "opencode", "ses_one"))
        .expect("bind the first conversation");

    let error = store
        .put_engine_session(&engine_session("cnv_two", "opencode", "ses_one"))
        .expect_err("the duplicate binding must be rejected");
    assert!(error.to_string().contains("ses_one"));
    assert!(error.to_string().contains("cnv_one"));

    assert_eq!(
        store
            .conversation_for_engine_session("opencode", "ses_one")
            .expect("resolve the original session"),
        Some("cnv_one".to_string())
    );
    assert!(store
        .engine_session("cnv_two", "opencode")
        .expect("read the rejected forward binding")
        .is_none());
}

#[test]
fn replacing_or_clearing_a_forward_binding_keeps_the_reverse_binding_in_step() {
    let (_dir, store) = store();
    store
        .put_engine_session(&engine_session("cnv_one", "opencode", "ses_one"))
        .expect("bind the first session");

    store
        .put_engine_session(&engine_session("cnv_one", "opencode", "ses_two"))
        .expect("replace the forward binding");
    assert_eq!(
        store
            .conversation_for_engine_session("opencode", "ses_one")
            .expect("resolve the replaced session"),
        None
    );
    assert_eq!(
        store
            .conversation_for_engine_session("opencode", "ses_two")
            .expect("resolve the replacement session"),
        Some("cnv_one".to_string())
    );

    assert!(store
        .clear_engine_session("cnv_one", "opencode")
        .expect("clear the binding"));
    assert_eq!(
        store
            .conversation_for_engine_session("opencode", "ses_two")
            .expect("resolve the cleared session"),
        None
    );
    assert!(store
        .engine_session("cnv_one", "opencode")
        .expect("read the cleared forward binding")
        .is_none());
}

#[test]
fn a_rejected_replacement_leaves_the_previous_binding_untouched() {
    let (_dir, store) = store();
    store
        .put_engine_session(&engine_session("cnv_one", "opencode", "ses_one"))
        .expect("bind the first conversation");
    store
        .put_engine_session(&engine_session("cnv_two", "opencode", "ses_two"))
        .expect("bind the second conversation");

    assert!(store
        .put_engine_session(&engine_session("cnv_one", "opencode", "ses_two"))
        .is_err());

    let first = store
        .engine_session("cnv_one", "opencode")
        .expect("read the first forward binding")
        .expect("the first forward binding exists");
    assert_eq!(first.session_id, "ses_one");
    assert_eq!(
        store
            .conversation_for_engine_session("opencode", "ses_one")
            .expect("resolve the first session"),
        Some("cnv_one".to_string())
    );
    assert_eq!(
        store
            .conversation_for_engine_session("opencode", "ses_two")
            .expect("resolve the second session"),
        Some("cnv_two".to_string())
    );
}

#[test]
fn removing_a_conversation_removes_its_reverse_binding() {
    let (_dir, store) = store();
    let conversation = Conversation::new("Talk", "C:\\work", None, None, Default::default());
    store
        .put_conversation(&conversation)
        .expect("store the conversation");
    store
        .put_engine_session(&engine_session(&conversation.id, "opencode", "ses_one"))
        .expect("bind the session");

    assert!(store
        .remove_conversation(&conversation.id)
        .expect("remove the conversation"));
    assert_eq!(
        store
            .conversation_for_engine_session("opencode", "ses_one")
            .expect("resolve the removed session"),
        None
    );
}

fn seed_legacy_engine_sessions(path: &Path, sessions: &[EngineSession]) {
    let database = redb::Database::create(path).expect("create the legacy database");
    let write = database.begin_write().expect("begin the legacy write");
    {
        let table: redb::TableDefinition<&str, &[u8]> =
            redb::TableDefinition::new("engine_sessions");
        let mut table = write.open_table(table).expect("open the legacy table");
        for session in sessions {
            let bytes = serde_json::to_vec(session).expect("encode the legacy session");
            let key = format!(
                "{}|{}",
                session.conversation_id,
                session.engine.trim().to_ascii_lowercase()
            );
            table
                .insert(key.as_str(), bytes.as_slice())
                .expect("write the legacy session");
        }
    }
    write.commit().expect("commit the legacy database");
}

#[test]
fn an_existing_forward_store_is_migrated_to_the_reverse_lookup() {
    let dir = tempfile::tempdir().expect("temporary directory");
    let path = dir.path().join("tasks.redb");
    seed_legacy_engine_sessions(
        &path,
        &[engine_session("cnv_one", "opencode", "ses_legacy")],
    );

    let store = TaskStore::open(&path).expect("open and migrate the legacy database");
    let forward = store
        .engine_session("cnv_one", "opencode")
        .expect("read the migrated forward binding")
        .expect("the forward binding exists");
    assert_eq!(forward.session_id, "ses_legacy");
    assert_eq!(
        store
            .conversation_for_engine_session("opencode", "ses_legacy")
            .expect("resolve the migrated session"),
        Some("cnv_one".to_string())
    );
}

#[test]
fn conflicting_legacy_bindings_fail_deterministically_instead_of_being_rebound() {
    let dir = tempfile::tempdir().expect("temporary directory");
    let path = dir.path().join("tasks.redb");
    seed_legacy_engine_sessions(
        &path,
        &[
            engine_session("cnv_one", "opencode", "ses_legacy"),
            engine_session("cnv_two", "opencode", "ses_legacy"),
        ],
    );

    let first_error = TaskStore::open(&path)
        .expect_err("the conflicting legacy rows must be rejected")
        .to_string();
    assert!(first_error.contains("ses_legacy"));
    assert!(first_error.contains("cnv_one"));
    assert!(first_error.contains("cnv_two"));

    let second_error = TaskStore::open(&path)
        .expect_err("the same conflict must fail the same way")
        .to_string();
    assert_eq!(second_error, first_error);
}
