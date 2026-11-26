//! Transactional durable store for tasks, checkpoints and events.
//!
//! Authoritative task/session/project metadata lives in an embedded
//! transactional database. XELOXY uses `redb`, a pure-Rust ACID store: the
//! project has no C toolchain available, and the directive asks for an
//! *embedded transactional database* — SQLite is named as an example, not a
//! requirement. This deviation is recorded in `BUILD_STATUS.md`.
//!
//! Every mutation happens inside a write transaction, so a crash between two
//! related writes cannot leave the store half-updated.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use redb::{Database, ReadableTable, TableDefinition};
use xeloxy_core::{Result, XeloxyError};

use crate::conversation::{
    Conversation, ConversationMessage, EngineSession, MessagePart, QueuedMessage, RunBinding,
};
use crate::state::{Checkpoint, Task, TaskEvent, TaskState};

const TASKS: TableDefinition<&str, &[u8]> = TableDefinition::new("tasks");
const CHECKPOINTS: TableDefinition<&str, &[u8]> = TableDefinition::new("checkpoints");
const EVENTS: TableDefinition<&str, &[u8]> = TableDefinition::new("task_events");
const IDEMPOTENCY: TableDefinition<&str, &str> = TableDefinition::new("idempotency");
const CONVERSATIONS: TableDefinition<&str, &[u8]> = TableDefinition::new("conversations");
const MESSAGES: TableDefinition<&str, &[u8]> = TableDefinition::new("messages");
const RUNS: TableDefinition<&str, &[u8]> = TableDefinition::new("runs");
const WORKSPACES: TableDefinition<&str, &str> = TableDefinition::new("workspaces");
const ENGINE_SESSIONS: TableDefinition<&str, &[u8]> = TableDefinition::new("engine_sessions");
const ENGINE_SESSION_BINDINGS: TableDefinition<&str, &str> =
    TableDefinition::new("engine_session_bindings");
const QUEUED_MESSAGES: TableDefinition<&str, &[u8]> = TableDefinition::new("queued_messages");
const QUEUE_GENERATIONS: TableDefinition<&str, u64> =
    TableDefinition::new("conversation_queue_generations");

/// Key for a checkpoint row: `<task_id>#<seq>`.
fn checkpoint_key(task_id: &str, seq: u64) -> String {
    format!("{task_id}#{seq:020}")
}

/// Key for an event row: `<task_id>#<seq>#<millis>` so rows sort by time.
fn event_key(task_id: &str, seq: u64, at_ms: i64) -> String {
    format!("{task_id}#{seq:020}#{at_ms}")
}

/// Key for a message row: `<conversation_id>#<seq>`.
fn message_key(conversation_id: &str, seq: u64) -> String {
    format!("{conversation_id}#{seq:020}")
}

/// Key for an engine session row: `<conversation_id>|<engine>`.
fn engine_session_key(conversation_id: &str, engine: &str) -> String {
    format!("{conversation_id}|{}", engine.trim().to_ascii_lowercase())
}

/// Key for a reverse engine-session binding: `<engine>|<engine session id>`.
fn engine_session_binding_key(engine: &str, engine_session_id: &str) -> String {
    format!(
        "{}|{}",
        engine.trim().to_ascii_lowercase(),
        engine_session_id
    )
}

/// The error for an engine session that is already owned by another conversation.
fn engine_session_binding_conflict(
    engine: &str,
    engine_session_id: &str,
    existing_conversation_id: &str,
    requested_conversation_id: &str,
) -> XeloxyError {
    XeloxyError::Config(format!(
        "engine session `{engine_session_id}` for engine `{engine}` is already bound to conversation \
         `{existing_conversation_id}`, not conversation `{requested_conversation_id}`"
    ))
}

/// Build the reverse index from the authoritative forward rows.
///
/// Existing databases have only the forward table. Conflicting legacy rows
/// are rejected instead of assigning the engine session to an arbitrary
/// conversation. An existing reverse row that disagrees with the forward
/// rows is likewise treated as store corruption, not as permission to
/// rebind it.
fn migrate_engine_session_bindings(write: &redb::WriteTransaction) -> Result<()> {
    let sessions = write.open_table(ENGINE_SESSIONS).map_err(db_error)?;
    let mut bindings = write
        .open_table(ENGINE_SESSION_BINDINGS)
        .map_err(db_error)?;

    let mut records = Vec::new();
    for entry in sessions.iter().map_err(db_error)? {
        let (key, value) = entry.map_err(db_error)?;
        let session: EngineSession = serde_json::from_slice(value.value()).map_err(serde_error)?;
        let expected_key = engine_session_key(&session.conversation_id, &session.engine);
        let row_key = key.value();
        if row_key != expected_key {
            return Err(XeloxyError::Config(format!(
                "engine session row `{row_key}` does not match conversation `{}` and engine `{}`",
                session.conversation_id, session.engine
            )));
        }
        records.push(session);
    }

    records.sort_by(|left, right| {
        engine_session_binding_key(&left.engine, &left.session_id)
            .cmp(&engine_session_binding_key(
                &right.engine,
                &right.session_id,
            ))
            .then_with(|| left.conversation_id.cmp(&right.conversation_id))
    });

    let mut expected: BTreeMap<String, String> = BTreeMap::new();
    for session in records {
        let key = engine_session_binding_key(&session.engine, &session.session_id);
        if let Some(existing_conversation_id) = expected.get(&key) {
            if existing_conversation_id != &session.conversation_id {
                return Err(engine_session_binding_conflict(
                    &session.engine,
                    &session.session_id,
                    existing_conversation_id,
                    &session.conversation_id,
                ));
            }
        } else {
            expected.insert(key, session.conversation_id);
        }
    }

    let mut existing: BTreeMap<String, String> = BTreeMap::new();
    for entry in bindings.iter().map_err(db_error)? {
        let (key, value) = entry.map_err(db_error)?;
        existing.insert(key.value().to_string(), value.value().to_string());
    }

    for (key, owner) in &existing {
        match expected.get(key) {
            Some(expected_owner) if expected_owner == owner => {}
            Some(expected_owner) => {
                return Err(XeloxyError::Config(format!(
                    "engine session binding `{key}` names conversation `{owner}`, but its forward \
                     row names conversation `{expected_owner}`"
                )));
            }
            None => {
                return Err(XeloxyError::Config(format!(
                    "engine session binding `{key}` names conversation `{owner}`, but no forward \
                     row exists"
                )));
            }
        }
    }

    for (key, conversation_id) in expected {
        if !existing.contains_key(&key) {
            bindings
                .insert(key.as_str(), conversation_id.as_str())
                .map_err(db_error)?;
        }
    }

    Ok(())
}

/// A durable, transactional task store.
#[derive(Clone)]
pub struct TaskStore {
    db: Arc<Database>,
    path: PathBuf,
}

impl std::fmt::Debug for TaskStore {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("TaskStore")
            .field("path", &self.path)
            .finish()
    }
}

impl TaskStore {
    /// Open (or create) the store at `path`.
    pub fn open(path: impl AsRef<Path>) -> Result<Self> {
        let path = path.as_ref().to_path_buf();
        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent).map_err(|e| XeloxyError::Io {
                path: parent.to_path_buf(),
                source: e,
            })?;
        }
        let db = Database::create(&path).map_err(|e| {
            XeloxyError::Config(format!(
                "could not open the task store at {}: {e}",
                path.display()
            ))
        })?;
        // Create the tables up front so a read-only caller never fails.
        let write = db.begin_write().map_err(db_error)?;
        {
            write.open_table(TASKS).map_err(db_error)?;
            write.open_table(CHECKPOINTS).map_err(db_error)?;
            write.open_table(EVENTS).map_err(db_error)?;
            write.open_table(IDEMPOTENCY).map_err(db_error)?;
            write.open_table(CONVERSATIONS).map_err(db_error)?;
            write.open_table(MESSAGES).map_err(db_error)?;
            write.open_table(RUNS).map_err(db_error)?;
            write.open_table(WORKSPACES).map_err(db_error)?;
            write.open_table(ENGINE_SESSIONS).map_err(db_error)?;
            write
                .open_table(ENGINE_SESSION_BINDINGS)
                .map_err(db_error)?;
            write.open_table(QUEUED_MESSAGES).map_err(db_error)?;
            write.open_table(QUEUE_GENERATIONS).map_err(db_error)?;
        }
        migrate_engine_session_bindings(&write)?;
        write.commit().map_err(db_error)?;
        Ok(Self {
            db: Arc::new(db),
            path,
        })
    }

    /// Where the store lives.
    pub fn path(&self) -> &Path {
        &self.path
    }

    // -- tasks -----------------------------------------------------------

    /// Insert or replace a task inside one transaction.
    pub fn put_task(&self, task: &Task) -> Result<()> {
        let bytes = serde_json::to_vec(task).map_err(serde_error)?;
        let write = self.db.begin_write().map_err(db_error)?;
        {
            let mut table = write.open_table(TASKS).map_err(db_error)?;
            table
                .insert(task.id.as_str(), bytes.as_slice())
                .map_err(db_error)?;
        }
        write.commit().map_err(db_error)?;
        Ok(())
    }

    /// Read one task.
    pub fn get_task(&self, task_id: &str) -> Result<Option<Task>> {
        let read = self.db.begin_read().map_err(db_error)?;
        let table = read.open_table(TASKS).map_err(db_error)?;
        match table.get(task_id).map_err(db_error)? {
            Some(guard) => {
                let bytes = guard.value();
                let task = serde_json::from_slice(bytes).map_err(serde_error)?;
                Ok(Some(task))
            }
            None => Ok(None),
        }
    }

    /// Delete one task.
    pub fn delete_task(&self, task_id: &str) -> Result<bool> {
        let write = self.db.begin_write().map_err(db_error)?;
        let removed = {
            let mut table = write.open_table(TASKS).map_err(db_error)?;
            let existed = table.remove(task_id).map_err(db_error)?.is_some();
            existed
        };
        write.commit().map_err(db_error)?;
        Ok(removed)
    }

    /// List every task, newest first.
    pub fn list_tasks(&self) -> Result<Vec<Task>> {
        let read = self.db.begin_read().map_err(db_error)?;
        let table = read.open_table(TASKS).map_err(db_error)?;
        let mut tasks = Vec::new();
        for entry in table.iter().map_err(db_error)? {
            let (_, value) = entry.map_err(db_error)?;
            let task: Task = serde_json::from_slice(value.value()).map_err(serde_error)?;
            tasks.push(task);
        }
        tasks.sort_by(|a, b| b.created_at.cmp(&a.created_at).then(a.id.cmp(&b.id)));
        Ok(tasks)
    }

    /// List tasks filtered by state.
    pub fn list_tasks_in_state(&self, state: TaskState) -> Result<Vec<Task>> {
        Ok(self
            .list_tasks()?
            .into_iter()
            .filter(|task| task.state == state)
            .collect())
    }

    /// List tasks belonging to a project.
    pub fn list_tasks_for_project(&self, project_id: &str) -> Result<Vec<Task>> {
        Ok(self
            .list_tasks()?
            .into_iter()
            .filter(|task| task.project_id == project_id)
            .collect())
    }

    /// Apply a state transition transactionally.
    ///
    /// The transition is validated against the state machine *inside* the
    /// write transaction, so two racing callers cannot both move the task.
    /// A [`TaskEvent`] is appended in the same transaction.
    pub fn transition(&self, task_id: &str, to: TaskState, detail: Option<&str>) -> Result<Task> {
        let write = self.db.begin_write().map_err(db_error)?;
        let task = {
            let mut tasks = write.open_table(TASKS).map_err(db_error)?;
            let mut events = write.open_table(EVENTS).map_err(db_error)?;

            let current: Task = match tasks.get(task_id).map_err(db_error)? {
                Some(guard) => serde_json::from_slice(guard.value()).map_err(serde_error)?,
                None => {
                    return Err(XeloxyError::NotFound(format!("task {task_id}")));
                }
            };

            if !current.state.can_transition_to(to) {
                return Err(XeloxyError::Config(format!(
                    "illegal transition {} -> {} for task {task_id}",
                    current.state.as_str(),
                    to.as_str()
                )));
            }

            let mut updated = current.clone();
            let now = chrono::Utc::now().timestamp_millis();
            updated.state = to;
            updated.updated_at = now;
            match to {
                TaskState::Running if updated.started_at.is_none() => {
                    updated.started_at = Some(now);
                }
                TaskState::Completed | TaskState::Failed | TaskState::Cancelled => {
                    updated.finished_at = Some(now);
                }
                _ => {}
            }

            // Event rows sort by time; the nanosecond stamp keeps keys unique
            // even when several transitions land in the same millisecond.
            let event_seq = std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map(|d| d.subsec_nanos() as u64)
                .unwrap_or(0);
            let event = TaskEvent {
                task_id: task_id.to_string(),
                from: current.state,
                to,
                at: now,
                detail: detail.map(str::to_string),
            };
            let event_bytes = serde_json::to_vec(&event).map_err(serde_error)?;
            events
                .insert(
                    event_key(task_id, event_seq, now).as_str(),
                    event_bytes.as_slice(),
                )
                .map_err(db_error)?;

            let task_bytes = serde_json::to_vec(&updated).map_err(serde_error)?;
            tasks
                .insert(task_id, task_bytes.as_slice())
                .map_err(db_error)?;
            updated
        };
        write.commit().map_err(db_error)?;
        Ok(task)
    }

    /// Patch the mutable parts of a task transactionally.
    pub fn update_task<F>(&self, task_id: &str, mutate: F) -> Result<Task>
    where
        F: FnOnce(&mut Task),
    {
        let write = self.db.begin_write().map_err(db_error)?;
        let updated = {
            let mut tasks = write.open_table(TASKS).map_err(db_error)?;
            let mut task: Task = match tasks.get(task_id).map_err(db_error)? {
                Some(guard) => serde_json::from_slice(guard.value()).map_err(serde_error)?,
                None => return Err(XeloxyError::NotFound(format!("task {task_id}"))),
            };
            mutate(&mut task);
            task.updated_at = chrono::Utc::now().timestamp_millis();
            let bytes = serde_json::to_vec(&task).map_err(serde_error)?;
            tasks.insert(task_id, bytes.as_slice()).map_err(db_error)?;
            task
        };
        write.commit().map_err(db_error)?;
        Ok(updated)
    }

    // -- checkpoints -----------------------------------------------------

    /// Save a checkpoint. Returns its sequence number.
    pub fn save_checkpoint(&self, checkpoint: &Checkpoint) -> Result<u64> {
        let write = self.db.begin_write().map_err(db_error)?;
        let seq = {
            let mut table = write.open_table(CHECKPOINTS).map_err(db_error)?;
            let bytes = serde_json::to_vec(checkpoint).map_err(serde_error)?;
            table
                .insert(
                    checkpoint_key(&checkpoint.task_id, checkpoint.seq).as_str(),
                    bytes.as_slice(),
                )
                .map_err(db_error)?;
            checkpoint.seq
        };
        write.commit().map_err(db_error)?;
        Ok(seq)
    }

    /// The newest checkpoint for a task.
    pub fn latest_checkpoint(&self, task_id: &str) -> Result<Option<Checkpoint>> {
        let read = self.db.begin_read().map_err(db_error)?;
        let table = read.open_table(CHECKPOINTS).map_err(db_error)?;
        let mut best: Option<Checkpoint> = None;
        for entry in table.iter().map_err(db_error)? {
            let (key, value) = entry.map_err(db_error)?;
            if key.value().starts_with(task_id) {
                let checkpoint: Checkpoint =
                    serde_json::from_slice(value.value()).map_err(serde_error)?;
                if best
                    .as_ref()
                    .map(|current| checkpoint.seq > current.seq)
                    .unwrap_or(true)
                {
                    best = Some(checkpoint);
                }
            }
        }
        Ok(best)
    }

    /// Every checkpoint for a task, oldest first.
    pub fn checkpoints(&self, task_id: &str) -> Result<Vec<Checkpoint>> {
        let read = self.db.begin_read().map_err(db_error)?;
        let table = read.open_table(CHECKPOINTS).map_err(db_error)?;
        let mut found = Vec::new();
        for entry in table.iter().map_err(db_error)? {
            let (key, value) = entry.map_err(db_error)?;
            if key.value().starts_with(task_id) {
                let checkpoint: Checkpoint =
                    serde_json::from_slice(value.value()).map_err(serde_error)?;
                found.push(checkpoint);
            }
        }
        found.sort_by_key(|checkpoint| checkpoint.seq);
        Ok(found)
    }

    // -- events ----------------------------------------------------------

    /// Every recorded transition for a task, oldest first.
    pub fn events(&self, task_id: &str) -> Result<Vec<TaskEvent>> {
        let read = self.db.begin_read().map_err(db_error)?;
        let table = read.open_table(EVENTS).map_err(db_error)?;
        let mut found = Vec::new();
        for entry in table.iter().map_err(db_error)? {
            let (key, value) = entry.map_err(db_error)?;
            if key.value().starts_with(task_id) {
                let event: TaskEvent =
                    serde_json::from_slice(value.value()).map_err(serde_error)?;
                found.push(event);
            }
        }
        found.sort_by_key(|event| event.at);
        Ok(found)
    }

    // -- idempotency -----------------------------------------------------

    /// Record an idempotency key. Returns `false` when the key was already
    /// claimed, in which case the caller must not repeat the side effect.
    pub fn claim_idempotency_key(&self, key: &str, task_id: &str) -> Result<bool> {
        let write = self.db.begin_write().map_err(db_error)?;
        let claimed = {
            let mut table = write.open_table(IDEMPOTENCY).map_err(db_error)?;
            if table.get(key).map_err(db_error)?.is_some() {
                false
            } else {
                table.insert(key, task_id).map_err(db_error)?;
                true
            }
        };
        write.commit().map_err(db_error)?;
        Ok(claimed)
    }

    /// The task an idempotency key belongs to.
    pub fn idempotency_owner(&self, key: &str) -> Result<Option<String>> {
        let read = self.db.begin_read().map_err(db_error)?;
        let table = read.open_table(IDEMPOTENCY).map_err(db_error)?;
        match table.get(key).map_err(db_error)? {
            Some(guard) => Ok(Some(guard.value().to_string())),
            None => Ok(None),
        }
    }

    /// Release an idempotency key (used when a task is deleted).
    pub fn release_idempotency_key(&self, key: &str) -> Result<bool> {
        let write = self.db.begin_write().map_err(db_error)?;
        let removed = {
            let mut table = write.open_table(IDEMPOTENCY).map_err(db_error)?;
            let existed = table.remove(key).map_err(db_error)?.is_some();
            existed
        };
        write.commit().map_err(db_error)?;
        Ok(removed)
    }

    // -- conversations ----------------------------------------------------

    /// Insert or replace a conversation.
    pub fn put_conversation(&self, conversation: &Conversation) -> Result<()> {
        let bytes = serde_json::to_vec(conversation).map_err(serde_error)?;
        let write = self.db.begin_write().map_err(db_error)?;
        {
            let mut table = write.open_table(CONVERSATIONS).map_err(db_error)?;
            table
                .insert(conversation.id.as_str(), bytes.as_slice())
                .map_err(db_error)?;
        }
        write.commit().map_err(db_error)?;
        Ok(())
    }

    /// Read one conversation.
    pub fn get_conversation(&self, id: &str) -> Result<Option<Conversation>> {
        let read = self.db.begin_read().map_err(db_error)?;
        let table = read.open_table(CONVERSATIONS).map_err(db_error)?;
        match table.get(id).map_err(db_error)? {
            Some(guard) => {
                let bytes = guard.value();
                let conversation = serde_json::from_slice(bytes).map_err(serde_error)?;
                Ok(Some(conversation))
            }
            None => Ok(None),
        }
    }

    /// Every conversation, newest first.
    pub fn list_conversations(&self) -> Result<Vec<Conversation>> {
        let read = self.db.begin_read().map_err(db_error)?;
        let table = read.open_table(CONVERSATIONS).map_err(db_error)?;
        let mut conversations = Vec::new();
        for entry in table.iter().map_err(db_error)? {
            let (_, value) = entry.map_err(db_error)?;
            let conversation: Conversation =
                serde_json::from_slice(value.value()).map_err(serde_error)?;
            conversations.push(conversation);
        }
        conversations.sort_by(|a, b| b.updated_at_ms.cmp(&a.updated_at_ms).then(a.id.cmp(&b.id)));
        Ok(conversations)
    }

    /// Patch the mutable parts of a conversation transactionally.
    pub fn update_conversation<F>(&self, id: &str, mutate: F) -> Result<Conversation>
    where
        F: FnOnce(&mut Conversation),
    {
        self.patch_conversation(id, mutate, true)
    }

    /// Patch a conversation without touching its recency.
    ///
    /// A rename or a pin is about how the list reads, not about new work,
    /// so the conversation keeps its place in "newest first".
    pub fn update_conversation_meta<F>(&self, id: &str, mutate: F) -> Result<Conversation>
    where
        F: FnOnce(&mut Conversation),
    {
        self.patch_conversation(id, mutate, false)
    }

    fn patch_conversation<F>(&self, id: &str, mutate: F, bump: bool) -> Result<Conversation>
    where
        F: FnOnce(&mut Conversation),
    {
        let write = self.db.begin_write().map_err(db_error)?;
        let updated = {
            let mut table = write.open_table(CONVERSATIONS).map_err(db_error)?;
            let mut conversation: Conversation = match table.get(id).map_err(db_error)? {
                Some(guard) => serde_json::from_slice(guard.value()).map_err(serde_error)?,
                None => {
                    return Err(XeloxyError::NotFound(format!("conversation {id}")));
                }
            };
            mutate(&mut conversation);
            if bump {
                conversation.updated_at_ms = xeloxy_core::now_ms();
            }
            let bytes = serde_json::to_vec(&conversation).map_err(serde_error)?;
            table.insert(id, bytes.as_slice()).map_err(db_error)?;
            conversation
        };
        write.commit().map_err(db_error)?;
        Ok(updated)
    }

    /// Remove a conversation and its transcript.
    pub fn remove_conversation(&self, id: &str) -> Result<bool> {
        let write = self.db.begin_write().map_err(db_error)?;
        let removed = {
            let mut conversations = write.open_table(CONVERSATIONS).map_err(db_error)?;
            let existed = conversations.remove(id).map_err(db_error)?.is_some();
            let mut messages = write.open_table(MESSAGES).map_err(db_error)?;
            let prefix = format!("{id}#");
            let keys: Vec<String> = messages
                .iter()
                .map_err(db_error)?
                .filter_map(|entry| entry.ok())
                .map(|(key, _)| key.value().to_string())
                .filter(|key| key.starts_with(&prefix))
                .collect();
            for key in keys {
                messages.remove(key.as_str()).map_err(db_error)?;
            }
            // The engine sessions belong to the conversation, so they go
            // with it: a later conversation must not inherit them.
            let mut engine_sessions = write.open_table(ENGINE_SESSIONS).map_err(db_error)?;
            let engine_prefix = format!("{id}|");
            let engine_keys: Vec<String> = engine_sessions
                .iter()
                .map_err(db_error)?
                .filter_map(|entry| entry.ok())
                .map(|(key, _)| key.value().to_string())
                .filter(|key| key.starts_with(&engine_prefix))
                .collect();
            for key in engine_keys {
                engine_sessions.remove(key.as_str()).map_err(db_error)?;
            }

            // The reverse bindings belong to the conversation too. Removing
            // them in this transaction prevents a deleted conversation from
            // keeping an engine session out of reach.
            let mut bindings = write
                .open_table(ENGINE_SESSION_BINDINGS)
                .map_err(db_error)?;
            let binding_keys: Vec<String> = bindings
                .iter()
                .map_err(db_error)?
                .filter_map(|entry| entry.ok())
                .filter(|(_, value)| value.value() == id)
                .map(|(key, _)| key.value().to_string())
                .collect();
            for key in binding_keys {
                bindings.remove(key.as_str()).map_err(db_error)?;
            }
            existed
        };
        write.commit().map_err(db_error)?;
        Ok(removed)
    }

    /// Append a message to a conversation.
    ///
    /// The message and the conversation's update stamp land in one
    /// transaction, so a transcript never shows a message the conversation
    /// does not know about.
    pub fn append_message(
        &self,
        conversation_id: &str,
        role: &str,
        content: &str,
    ) -> Result<ConversationMessage> {
        self.append_message_parts(
            conversation_id,
            role,
            content,
            vec![MessagePart::Text {
                text: content.to_string(),
            }],
        )
    }

    /// Append a message made of parts.
    ///
    /// `content` is the flat text the interface shows; `parts` is what
    /// happened, kept so a tool call or an attachment survives an engine
    /// switch. A message with no parts is stored as one text part.
    pub fn append_message_parts(
        &self,
        conversation_id: &str,
        role: &str,
        content: &str,
        parts: Vec<MessagePart>,
    ) -> Result<ConversationMessage> {
        let write = self.db.begin_write().map_err(db_error)?;
        let message = {
            let mut conversations = write.open_table(CONVERSATIONS).map_err(db_error)?;
            let mut conversation: Conversation =
                match conversations.get(conversation_id).map_err(db_error)? {
                    Some(guard) => serde_json::from_slice(guard.value()).map_err(serde_error)?,
                    None => {
                        return Err(XeloxyError::NotFound(format!(
                            "conversation {conversation_id}"
                        )));
                    }
                };

            let mut messages = write.open_table(MESSAGES).map_err(db_error)?;
            let prefix = format!("{conversation_id}#");
            let seq = messages
                .iter()
                .map_err(db_error)?
                .filter_map(|entry| entry.ok())
                .filter(|(key, _)| key.value().starts_with(&prefix))
                .count() as u64;

            let parts = if parts.is_empty() {
                vec![MessagePart::Text {
                    text: content.to_string(),
                }]
            } else {
                parts
            };
            let message = ConversationMessage {
                seq,
                role: role.to_string(),
                content: content.to_string(),
                parts,
                at_ms: xeloxy_core::now_ms(),
            };
            let bytes = serde_json::to_vec(&message).map_err(serde_error)?;
            messages
                .insert(message_key(conversation_id, seq).as_str(), bytes.as_slice())
                .map_err(db_error)?;

            conversation.updated_at_ms = message.at_ms;
            let conversation_bytes = serde_json::to_vec(&conversation).map_err(serde_error)?;
            conversations
                .insert(conversation_id, conversation_bytes.as_slice())
                .map_err(db_error)?;
            message
        };
        write.commit().map_err(db_error)?;
        Ok(message)
    }

    /// The transcript of a conversation, oldest first.
    ///
    /// The order is the stored sequence, not the clock: two messages can be
    /// written in the same millisecond, and a transcript that reordered them
    /// would show an answer before the question.
    pub fn messages(&self, conversation_id: &str) -> Result<Vec<ConversationMessage>> {
        let read = self.db.begin_read().map_err(db_error)?;
        let table = read.open_table(MESSAGES).map_err(db_error)?;
        let prefix = format!("{conversation_id}#");
        let mut found = Vec::new();
        for entry in table.iter().map_err(db_error)? {
            let (key, value) = entry.map_err(db_error)?;
            if key.value().starts_with(&prefix) {
                let mut message: ConversationMessage =
                    serde_json::from_slice(value.value()).map_err(serde_error)?;
                // An older row has no sequence of its own; its key does.
                if let Some(seq) = key
                    .value()
                    .rsplit_once('#')
                    .and_then(|(_, seq)| seq.parse::<u64>().ok())
                {
                    message.seq = seq;
                }
                found.push(message);
            }
        }
        found.sort_by_key(|message| message.seq);
        Ok(found)
    }

    /// How many messages a conversation holds.
    pub fn message_count(&self, conversation_id: &str) -> Result<usize> {
        Ok(self.messages(conversation_id)?.len())
    }

    // -- queued messages --------------------------------------------------

    /// Insert or replace a queued message.
    pub fn put_queued_message(&self, message: &QueuedMessage) -> Result<()> {
        let bytes = serde_json::to_vec(message).map_err(serde_error)?;
        let write = self.db.begin_write().map_err(db_error)?;
        {
            let mut table = write.open_table(QUEUED_MESSAGES).map_err(db_error)?;
            table
                .insert(message.id.as_str(), bytes.as_slice())
                .map_err(db_error)?;
        }
        write.commit().map_err(db_error)?;
        Ok(())
    }

    /// Read one queued message by its stable id.
    pub fn queued_message(&self, id: &str) -> Result<Option<QueuedMessage>> {
        let read = self.db.begin_read().map_err(db_error)?;
        let table = read.open_table(QUEUED_MESSAGES).map_err(db_error)?;
        match table.get(id).map_err(db_error)? {
            Some(guard) => {
                let message = serde_json::from_slice(guard.value()).map_err(serde_error)?;
                Ok(Some(message))
            }
            None => Ok(None),
        }
    }

    /// Every queued message for a conversation.
    ///
    /// Steer messages come first. Steer messages follow their own monotonic
    /// order, and all other messages follow creation time.
    pub fn queued_messages(&self, conversation_id: &str) -> Result<Vec<QueuedMessage>> {
        let read = self.db.begin_read().map_err(db_error)?;
        let table = read.open_table(QUEUED_MESSAGES).map_err(db_error)?;
        let mut messages = Vec::new();
        for entry in table.iter().map_err(db_error)? {
            let (_, value) = entry.map_err(db_error)?;
            let message: QueuedMessage =
                serde_json::from_slice(value.value()).map_err(serde_error)?;
            if message.conversation_id == conversation_id {
                messages.push(message);
            }
        }
        messages.sort_by(|a, b| {
            let a_is_steer = a.delivery == "steer";
            let b_is_steer = b.delivery == "steer";
            let a_steer_order = if a_is_steer {
                a.steer_order.unwrap_or(u64::MAX)
            } else {
                0
            };
            let b_steer_order = if b_is_steer {
                b.steer_order.unwrap_or(u64::MAX)
            } else {
                0
            };
            b_is_steer
                .cmp(&a_is_steer)
                .then_with(|| a_steer_order.cmp(&b_steer_order))
                .then_with(|| a.created_at_ms.cmp(&b.created_at_ms))
                .then_with(|| a.id.cmp(&b.id))
        });
        Ok(messages)
    }

    /// Every queued message in the store.
    ///
    /// Startup recovery uses this to find ambiguous rows even when their
    /// conversation is no longer in the normal conversation list.
    pub fn all_queued_messages(&self) -> Result<Vec<QueuedMessage>> {
        let read = self.db.begin_read().map_err(db_error)?;
        let table = read.open_table(QUEUED_MESSAGES).map_err(db_error)?;
        let mut messages = Vec::new();
        for entry in table.iter().map_err(db_error)? {
            let (_, value) = entry.map_err(db_error)?;
            let message: QueuedMessage =
                serde_json::from_slice(value.value()).map_err(serde_error)?;
            messages.push(message);
        }
        Ok(messages)
    }

    /// Remove one queued message.
    pub fn remove_queued_message(&self, id: &str) -> Result<bool> {
        let write = self.db.begin_write().map_err(db_error)?;
        let removed = {
            let mut table = write.open_table(QUEUED_MESSAGES).map_err(db_error)?;
            let removed = table.remove(id).map_err(db_error)?.is_some();
            removed
        };
        write.commit().map_err(db_error)?;
        Ok(removed)
    }

    /// Replace one queued message and refresh its update stamp.
    pub fn update_queued_message(&self, message: &QueuedMessage) -> Result<()> {
        let write = self.db.begin_write().map_err(db_error)?;
        {
            let mut table = write.open_table(QUEUED_MESSAGES).map_err(db_error)?;
            if table.get(message.id.as_str()).map_err(db_error)?.is_none() {
                return Err(XeloxyError::NotFound(format!(
                    "queued message {}",
                    message.id
                )));
            }
            let mut updated = message.clone();
            updated.updated_at_ms = xeloxy_core::now_ms();
            let bytes = serde_json::to_vec(&updated).map_err(serde_error)?;
            table
                .insert(updated.id.as_str(), bytes.as_slice())
                .map_err(db_error)?;
        }
        write.commit().map_err(db_error)?;
        Ok(())
    }

    /// The current delivery generation for a conversation.
    ///
    /// A conversation that has never stopped has generation zero.
    pub fn queue_generation(&self, conversation_id: &str) -> Result<u64> {
        let read = self.db.begin_read().map_err(db_error)?;
        let table = read.open_table(QUEUE_GENERATIONS).map_err(db_error)?;
        let generation = match table.get(conversation_id).map_err(db_error)? {
            Some(guard) => guard.value(),
            None => 0,
        };
        Ok(generation)
    }

    /// Advance and return the delivery generation for a conversation.
    pub fn bump_queue_generation(&self, conversation_id: &str) -> Result<u64> {
        let write = self.db.begin_write().map_err(db_error)?;
        let next = {
            let mut table = write.open_table(QUEUE_GENERATIONS).map_err(db_error)?;
            let current = match table.get(conversation_id).map_err(db_error)? {
                Some(guard) => guard.value(),
                None => 0,
            };
            let next = current.checked_add(1).ok_or_else(|| {
                XeloxyError::Config(format!(
                    "queue generation overflow for conversation {conversation_id}"
                ))
            })?;
            table.insert(conversation_id, next).map_err(db_error)?;
            next
        };
        write.commit().map_err(db_error)?;
        Ok(next)
    }

    /// Claim one queued message for delivery at an expected generation.
    ///
    /// The claim succeeds only for a queued item whose conversation still has
    /// the expected generation. A successful claim changes the status to
    /// `sending` and increments the attempt count in the same transaction.
    pub fn claim_queued_message(&self, id: &str, expected_generation: u64) -> Result<bool> {
        let write = self.db.begin_write().map_err(db_error)?;
        let claimed = {
            let mut table = write.open_table(QUEUED_MESSAGES).map_err(db_error)?;
            let message: QueuedMessage = {
                let guard = match table.get(id).map_err(db_error)? {
                    Some(guard) => guard,
                    None => return Ok(false),
                };
                serde_json::from_slice(guard.value()).map_err(serde_error)?
            };
            if message.status != "queued" {
                return Ok(false);
            }

            let current_generation = {
                let generations = write.open_table(QUEUE_GENERATIONS).map_err(db_error)?;
                let current_generation = match generations
                    .get(message.conversation_id.as_str())
                    .map_err(db_error)?
                {
                    Some(guard) => guard.value(),
                    None => 0,
                };
                current_generation
            };
            if current_generation != expected_generation {
                return Ok(false);
            }

            let mut claimed = message;
            claimed.status = "sending".to_string();
            claimed.attempts = claimed.attempts.saturating_add(1);
            claimed.updated_at_ms = xeloxy_core::now_ms();
            let bytes = serde_json::to_vec(&claimed).map_err(serde_error)?;
            table.insert(id, bytes.as_slice()).map_err(db_error)?;
            true
        };
        write.commit().map_err(db_error)?;
        Ok(claimed)
    }

    // -- engine sessions --------------------------------------------------

    /// The engine session that serves a conversation, when one was recorded.
    pub fn engine_session(
        &self,
        conversation_id: &str,
        engine: &str,
    ) -> Result<Option<EngineSession>> {
        let read = self.db.begin_read().map_err(db_error)?;
        let table = read.open_table(ENGINE_SESSIONS).map_err(db_error)?;
        let key = engine_session_key(conversation_id, engine);
        match table.get(key.as_str()).map_err(db_error)? {
            Some(guard) => {
                let session = serde_json::from_slice(guard.value()).map_err(serde_error)?;
                Ok(Some(session))
            }
            None => Ok(None),
        }
    }

    /// The canonical conversation bound to an engine's own session id.
    ///
    /// The `(engine, engine session id)` pair is unique. A trusted resolver
    /// can use this lookup to turn an engine-side scope into XELOXY's
    /// canonical conversation id without scanning the forward rows.
    pub fn conversation_for_engine_session(
        &self,
        engine: &str,
        engine_session_id: &str,
    ) -> Result<Option<String>> {
        let read = self.db.begin_read().map_err(db_error)?;
        let table = read.open_table(ENGINE_SESSION_BINDINGS).map_err(db_error)?;
        let key = engine_session_binding_key(engine, engine_session_id);
        match table.get(key.as_str()).map_err(db_error)? {
            Some(guard) => Ok(Some(guard.value().to_string())),
            None => Ok(None),
        }
    }

    /// Record the engine session that serves a conversation.
    ///
    /// A conversation has at most one session per engine: a follow-up lands
    /// in the session the previous turn used, which is what keeps the
    /// engine's own context alive. The forward and reverse bindings are
    /// written in one transaction. An engine session already owned by another
    /// conversation is refused rather than silently rebound.
    pub fn put_engine_session(&self, session: &EngineSession) -> Result<()> {
        let bytes = serde_json::to_vec(session).map_err(serde_error)?;
        let key = engine_session_key(&session.conversation_id, &session.engine);
        let binding_key = engine_session_binding_key(&session.engine, &session.session_id);
        let write = self.db.begin_write().map_err(db_error)?;
        {
            let mut sessions = write.open_table(ENGINE_SESSIONS).map_err(db_error)?;
            let mut bindings = write
                .open_table(ENGINE_SESSION_BINDINGS)
                .map_err(db_error)?;

            let existing_owner = match bindings.get(binding_key.as_str()).map_err(db_error)? {
                Some(guard) => Some(guard.value().to_string()),
                None => None,
            };
            if let Some(existing_owner) = existing_owner {
                if existing_owner != session.conversation_id {
                    return Err(engine_session_binding_conflict(
                        &session.engine,
                        &session.session_id,
                        &existing_owner,
                        &session.conversation_id,
                    ));
                }
            }

            let existing_session = match sessions.get(key.as_str()).map_err(db_error)? {
                Some(guard) => Some(
                    serde_json::from_slice::<EngineSession>(guard.value()).map_err(serde_error)?,
                ),
                None => None,
            };
            if let Some(existing_session) = existing_session {
                if existing_session.session_id != session.session_id {
                    let old_binding_key = engine_session_binding_key(
                        &existing_session.engine,
                        &existing_session.session_id,
                    );
                    let old_owner =
                        match bindings.get(old_binding_key.as_str()).map_err(db_error)? {
                            Some(guard) => Some(guard.value().to_string()),
                            None => None,
                        };
                    if let Some(old_owner) = old_owner {
                        if old_owner != session.conversation_id {
                            return Err(XeloxyError::Config(format!(
                                "engine session binding `{old_binding_key}` names conversation \
                                 `{old_owner}`, not conversation `{}`",
                                session.conversation_id
                            )));
                        }
                        bindings
                            .remove(old_binding_key.as_str())
                            .map_err(db_error)?;
                    }
                }
            }

            sessions
                .insert(key.as_str(), bytes.as_slice())
                .map_err(db_error)?;
            bindings
                .insert(binding_key.as_str(), session.conversation_id.as_str())
                .map_err(db_error)?;
        }
        write.commit().map_err(db_error)?;
        Ok(())
    }

    /// Forget the engine session of a conversation, e.g. after the engine
    /// says it no longer exists.
    pub fn clear_engine_session(&self, conversation_id: &str, engine: &str) -> Result<bool> {
        let key = engine_session_key(conversation_id, engine);
        let write = self.db.begin_write().map_err(db_error)?;
        let removed = {
            let mut sessions = write.open_table(ENGINE_SESSIONS).map_err(db_error)?;
            let mut bindings = write
                .open_table(ENGINE_SESSION_BINDINGS)
                .map_err(db_error)?;
            let existing_session = match sessions.get(key.as_str()).map_err(db_error)? {
                Some(guard) => Some(
                    serde_json::from_slice::<EngineSession>(guard.value()).map_err(serde_error)?,
                ),
                None => None,
            };
            if let Some(existing_session) = existing_session {
                let binding_key = engine_session_binding_key(
                    &existing_session.engine,
                    &existing_session.session_id,
                );
                let owner = match bindings.get(binding_key.as_str()).map_err(db_error)? {
                    Some(guard) => Some(guard.value().to_string()),
                    None => None,
                };
                if let Some(owner) = owner {
                    if owner != conversation_id {
                        return Err(XeloxyError::Config(format!(
                            "engine session binding `{binding_key}` names conversation `{owner}`, \
                             not conversation `{conversation_id}`"
                        )));
                    }
                    bindings.remove(binding_key.as_str()).map_err(db_error)?;
                }
            }
            let removed = sessions.remove(key.as_str()).map_err(db_error)?.is_some();
            removed
        };
        write.commit().map_err(db_error)?;
        Ok(removed)
    }

    // -- run bindings -----------------------------------------------------

    /// Bind an engine run to XELOXY's own task and conversation records.
    pub fn bind_run(&self, binding: &RunBinding) -> Result<()> {
        let bytes = serde_json::to_vec(binding).map_err(serde_error)?;
        let write = self.db.begin_write().map_err(db_error)?;
        {
            let mut table = write.open_table(RUNS).map_err(db_error)?;
            table
                .insert(binding.run_id.as_str(), bytes.as_slice())
                .map_err(db_error)?;
        }
        write.commit().map_err(db_error)?;
        Ok(())
    }

    /// The binding of one engine run.
    pub fn run_binding(&self, run_id: &str) -> Result<Option<RunBinding>> {
        let read = self.db.begin_read().map_err(db_error)?;
        let table = read.open_table(RUNS).map_err(db_error)?;
        match table.get(run_id).map_err(db_error)? {
            Some(guard) => {
                let bytes = guard.value();
                let binding = serde_json::from_slice(bytes).map_err(serde_error)?;
                Ok(Some(binding))
            }
            None => Ok(None),
        }
    }

    /// Every run bound to a conversation.
    pub fn runs_for_conversation(&self, conversation_id: &str) -> Result<Vec<RunBinding>> {
        let read = self.db.begin_read().map_err(db_error)?;
        let table = read.open_table(RUNS).map_err(db_error)?;
        let mut found = Vec::new();
        for entry in table.iter().map_err(db_error)? {
            let (_, value) = entry.map_err(db_error)?;
            let binding: RunBinding = serde_json::from_slice(value.value()).map_err(serde_error)?;
            if binding.conversation_id.as_deref() == Some(conversation_id) {
                found.push(binding);
            }
        }
        found.sort_by_key(|binding| binding.started_at_ms);
        Ok(found)
    }

    // -- workspaces -------------------------------------------------------

    /// Add a workspace folder.
    ///
    /// The folder has to exist: a conversation bound to a folder that is not
    /// there would point at nothing.
    pub fn add_workspace(&self, path: &str) -> Result<String> {
        let trimmed = path.trim();
        if trimmed.is_empty() {
            return Err(XeloxyError::Config(
                "the workspace path is empty".to_string(),
            ));
        }
        let folder = std::path::PathBuf::from(trimmed);
        if !folder.is_dir() {
            return Err(XeloxyError::Config(format!(
                "`{trimmed}` is not a folder on this machine."
            )));
        }
        let canonical = folder
            .canonicalize()
            .unwrap_or(folder)
            .to_string_lossy()
            .to_string();
        let canonical = crate::conversation::plain_path(&canonical);

        let write = self.db.begin_write().map_err(db_error)?;
        {
            let mut table = write.open_table(WORKSPACES).map_err(db_error)?;
            table
                .insert(canonical.as_str(), canonical.as_str())
                .map_err(db_error)?;
        }
        write.commit().map_err(db_error)?;
        Ok(canonical)
    }

    /// The known workspace folders.
    pub fn workspaces(&self) -> Result<Vec<String>> {
        let read = self.db.begin_read().map_err(db_error)?;
        let table = read.open_table(WORKSPACES).map_err(db_error)?;
        let mut found = Vec::new();
        for entry in table.iter().map_err(db_error)? {
            let (_, value) = entry.map_err(db_error)?;
            found.push(value.value().to_string());
        }
        found.sort();
        Ok(found)
    }

    /// Forget a workspace folder.
    ///
    /// The conversations bound to it are kept: a folder that is no longer
    /// offered is not a reason to lose the history that was made in it.
    pub fn remove_workspace(&self, path: &str) -> Result<bool> {
        let trimmed = path.trim();
        if trimmed.is_empty() {
            return Ok(false);
        }
        let folder = std::path::PathBuf::from(trimmed);
        let canonical = folder
            .canonicalize()
            .unwrap_or(folder)
            .to_string_lossy()
            .to_string();
        let canonical = crate::conversation::plain_path(&canonical);

        let write = self.db.begin_write().map_err(db_error)?;
        let removed = {
            let mut table = write.open_table(WORKSPACES).map_err(db_error)?;
            let gone = table
                .remove(canonical.as_str())
                .map_err(db_error)?
                .is_some();
            gone
        };
        write.commit().map_err(db_error)?;
        Ok(removed)
    }
}

fn db_error<E: std::fmt::Display>(error: E) -> XeloxyError {
    XeloxyError::Config(format!("task store error: {error}"))
}

fn serde_error(error: serde_json::Error) -> XeloxyError {
    XeloxyError::Json(error)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::automation::RunStatus;
    use crate::state::TaskState;

    fn store() -> (tempfile::TempDir, TaskStore) {
        let dir = tempfile::tempdir().unwrap();
        let store = TaskStore::open(dir.path().join("tasks.redb")).unwrap();
        (dir, store)
    }

    #[test]
    fn put_get_delete_round_trip() {
        let (_dir, store) = store();
        let task = Task::new("p1", "write tests", "add unit tests");
        store.put_task(&task).unwrap();

        let loaded = store.get_task(&task.id).unwrap().unwrap();
        assert_eq!(loaded.title, "write tests");
        assert_eq!(loaded.state, TaskState::Queued);

        assert!(store.delete_task(&task.id).unwrap());
        assert!(store.get_task(&task.id).unwrap().is_none());
    }

    #[test]
    fn list_is_sorted_newest_first() {
        let (_dir, store) = store();
        let mut first = Task::new("p1", "first", "a");
        first.created_at = 100;
        let mut second = Task::new("p1", "second", "b");
        second.created_at = 200;
        store.put_task(&first).unwrap();
        store.put_task(&second).unwrap();

        let tasks = store.list_tasks().unwrap();
        assert_eq!(tasks.len(), 2);
        assert_eq!(tasks[0].title, "second");
    }

    #[test]
    fn transition_validates_and_records() {
        let (_dir, store) = store();
        let task = Task::new("p1", "t", "p");
        store.put_task(&task).unwrap();

        // queued -> completed is illegal.
        assert!(store
            .transition(&task.id, TaskState::Completed, None)
            .is_err());

        let updated = store
            .transition(&task.id, TaskState::Running, Some("begin"))
            .unwrap();
        assert_eq!(updated.state, TaskState::Running);
        assert!(updated.started_at.is_some());

        let events = store.events(&task.id).unwrap();
        assert_eq!(events.len(), 1);
        assert_eq!(events[0].from, TaskState::Queued);
        assert_eq!(events[0].to, TaskState::Running);
    }

    #[test]
    fn transition_rejects_unknown_task() {
        let (_dir, store) = store();
        assert!(store
            .transition("tsk_missing", TaskState::Running, None)
            .is_err());
    }

    #[test]
    fn update_task_mutates_transactionally() {
        let (_dir, store) = store();
        let task = Task::new("p1", "t", "p");
        store.put_task(&task).unwrap();

        let updated = store
            .update_task(&task.id, |task| {
                task.model = Some("nvidia/m1".to_string());
                task.session_id = Some("ses_1".to_string());
            })
            .unwrap();
        assert_eq!(updated.model.as_deref(), Some("nvidia/m1"));
        assert_eq!(updated.session_id.as_deref(), Some("ses_1"));
    }

    #[test]
    fn checkpoints_round_trip_and_sort() {
        let (_dir, store) = store();
        let task = Task::new("p1", "t", "p");
        store.put_task(&task).unwrap();

        for seq in [2u64, 0, 1] {
            store
                .save_checkpoint(&Checkpoint {
                    task_id: task.id.clone(),
                    seq,
                    step_id: None,
                    payload: serde_json::json!({"seq": seq}),
                    completed_effects: vec![format!("effect-{seq}")],
                    created_at: 0,
                })
                .unwrap();
        }

        let all = store.checkpoints(&task.id).unwrap();
        assert_eq!(all.len(), 3);
        assert_eq!(all[0].seq, 0);
        assert_eq!(all[2].seq, 2);

        let latest = store.latest_checkpoint(&task.id).unwrap().unwrap();
        assert_eq!(latest.seq, 2);
        assert_eq!(latest.completed_effects, vec!["effect-2".to_string()]);
    }

    #[test]
    fn idempotency_keys_are_claimed_once() {
        let (_dir, store) = store();
        assert!(store.claim_idempotency_key("effect-1", "tsk_a").unwrap());
        assert!(!store.claim_idempotency_key("effect-1", "tsk_b").unwrap());
        assert_eq!(
            store.idempotency_owner("effect-1").unwrap(),
            Some("tsk_a".to_string())
        );
        assert!(store.release_idempotency_key("effect-1").unwrap());
        assert!(store.claim_idempotency_key("effect-1", "tsk_b").unwrap());
    }

    #[test]
    fn project_filtering_works() {
        let (_dir, store) = store();
        let a = Task::new("proj-a", "a", "a");
        let b = Task::new("proj-b", "b", "b");
        store.put_task(&a).unwrap();
        store.put_task(&b).unwrap();

        let for_a = store.list_tasks_for_project("proj-a").unwrap();
        assert_eq!(for_a.len(), 1);
        assert_eq!(for_a[0].project_id, "proj-a");
    }

    #[test]
    fn a_conversation_and_its_transcript_round_trip() {
        let (_dir, store) = store();
        let conversation = Conversation::new(
            "Fix the parser",
            "C:\\work",
            Some("nvidia-nim/m".into()),
            Some("high".into()),
            xeloxy_core::EngineChoice::Rig,
        );
        store.put_conversation(&conversation).unwrap();

        store
            .append_message(&conversation.id, "user", "hello")
            .unwrap();
        store
            .append_message(&conversation.id, "assistant", "hi")
            .unwrap();

        let loaded = store.get_conversation(&conversation.id).unwrap().unwrap();
        assert_eq!(loaded.title, "Fix the parser");
        assert_eq!(loaded.engine, xeloxy_core::EngineChoice::Rig);
        assert_eq!(loaded.effort.as_deref(), Some("high"));

        let messages = store.messages(&conversation.id).unwrap();
        assert_eq!(messages.len(), 2);
        assert_eq!(messages[0].content, "hello");
        assert_eq!(messages[1].role, "assistant");
        assert_eq!(store.message_count(&conversation.id).unwrap(), 2);
    }

    #[test]
    fn a_transcript_is_numbered_and_keeps_its_parts() {
        let (_dir, store) = store();
        let conversation = Conversation::new("Talk", "C:\\work", None, None, Default::default());
        store.put_conversation(&conversation).unwrap();

        store
            .append_message(&conversation.id, "user", "read a.txt")
            .unwrap();
        store
            .append_message_parts(
                &conversation.id,
                "assistant",
                "the file says hello",
                vec![
                    MessagePart::ToolCall {
                        id: "call-1".to_string(),
                        name: "read_file".to_string(),
                        arguments: serde_json::json!({"path": "a.txt"}),
                    },
                    MessagePart::ToolResult {
                        id: "call-1".to_string(),
                        output: "hello".to_string(),
                        is_error: false,
                    },
                    MessagePart::Text {
                        text: "the file says hello".to_string(),
                    },
                ],
            )
            .unwrap();

        let messages = store.messages(&conversation.id).unwrap();
        assert_eq!(messages.len(), 2);
        assert_eq!(messages[0].seq, 0);
        assert_eq!(messages[1].seq, 1);
        // A message written without parts is still readable as text.
        assert_eq!(messages[0].parts().len(), 1);
        assert_eq!(messages[1].parts.len(), 3);
        // The model reads the words, not the tool plumbing.
        assert_eq!(messages[1].model_text(), "the file says hello");
    }

    #[test]
    fn an_engine_session_is_kept_per_conversation_and_engine() {
        let (_dir, store) = store();
        let conversation = Conversation::new("Talk", "C:\\work", None, None, Default::default());
        store.put_conversation(&conversation).unwrap();

        let opencode = EngineSession {
            conversation_id: conversation.id.clone(),
            engine: "opencode".to_string(),
            session_id: "ses_xeloxy_1".to_string(),
            synced_messages: 4,
            created_at_ms: 10,
            last_used_ms: 20,
        };
        store.put_engine_session(&opencode).unwrap();

        let loaded = store
            .engine_session(&conversation.id, "opencode")
            .unwrap()
            .expect("the session");
        assert_eq!(loaded.session_id, "ses_xeloxy_1");
        assert_eq!(loaded.synced_messages, 4);
        // The engine name is matched without regard to case.
        assert!(store
            .engine_session(&conversation.id, "OpenCode")
            .unwrap()
            .is_some());
        // The other engine has its own session, and none is recorded yet.
        assert!(store
            .engine_session(&conversation.id, "rig")
            .unwrap()
            .is_none());

        assert!(store
            .clear_engine_session(&conversation.id, "opencode")
            .unwrap());
        assert!(!store
            .clear_engine_session(&conversation.id, "opencode")
            .unwrap());
    }

    #[test]
    fn removing_a_conversation_removes_its_engine_sessions() {
        let (_dir, store) = store();
        let conversation = Conversation::new("Talk", "C:\\work", None, None, Default::default());
        store.put_conversation(&conversation).unwrap();
        store
            .put_engine_session(&EngineSession {
                conversation_id: conversation.id.clone(),
                engine: "opencode".to_string(),
                session_id: "ses_xeloxy_1".to_string(),
                synced_messages: 0,
                created_at_ms: 10,
                last_used_ms: 20,
            })
            .unwrap();

        store.remove_conversation(&conversation.id).unwrap();
        assert!(store
            .engine_session(&conversation.id, "opencode")
            .unwrap()
            .is_none());
    }

    /// Two messages written in the same millisecond keep their order.
    ///
    /// The order is the stored sequence, not the clock: a transcript that
    /// reordered them would show an answer before the question.
    #[test]
    fn messages_written_in_the_same_millisecond_keep_their_order() {
        let (_dir, store) = store();
        let conversation = Conversation::new("Talk", "C:\\work", None, None, Default::default());
        store.put_conversation(&conversation).unwrap();

        // The rows are written the way an older build wrote them: the same
        // stamp on both, and the order carried by the key.
        let write = store.db.begin_write().unwrap();
        {
            let mut messages = write.open_table(MESSAGES).unwrap();
            for (seq, content) in [(0u64, "first"), (1u64, "second")] {
                let row = serde_json::json!({
                    "role": "user",
                    "content": content,
                    "at_ms": 1_700_000_000_000u64,
                });
                let bytes = serde_json::to_vec(&row).unwrap();
                messages
                    .insert(
                        message_key(&conversation.id, seq).as_str(),
                        bytes.as_slice(),
                    )
                    .unwrap();
            }
        }
        write.commit().unwrap();

        let messages = store.messages(&conversation.id).unwrap();
        assert_eq!(messages.len(), 2);
        assert_eq!(messages[0].content, "first");
        assert_eq!(messages[1].content, "second");
        // The number comes from the key, so a row written before the number
        // existed still reads back in its place.
        assert_eq!(messages[0].seq, 0);
        assert_eq!(messages[1].seq, 1);
        // A row with no parts is still readable as text.
        assert_eq!(messages[0].parts().len(), 1);
        assert_eq!(messages[0].model_text(), "first");
    }

    #[test]
    fn a_message_for_an_unknown_conversation_is_refused() {
        let (_dir, store) = store();
        assert!(store
            .append_message("cnv_missing", "user", "hello")
            .is_err());
    }

    #[test]
    fn removing_a_conversation_removes_its_transcript() {
        let (_dir, store) = store();
        let conversation = Conversation::new("Talk", "C:\\work", None, None, Default::default());
        store.put_conversation(&conversation).unwrap();
        store
            .append_message(&conversation.id, "user", "hello")
            .unwrap();

        assert!(store.remove_conversation(&conversation.id).unwrap());
        assert!(store.get_conversation(&conversation.id).unwrap().is_none());
        assert!(store.messages(&conversation.id).unwrap().is_empty());
        assert!(!store.remove_conversation(&conversation.id).unwrap());
    }

    #[test]
    fn conversations_are_listed_newest_first() {
        let (_dir, store) = store();
        let first = Conversation::new("First", "C:\\work", None, None, Default::default());
        let second = Conversation::new("Second", "C:\\work", None, None, Default::default());
        store.put_conversation(&first).unwrap();
        store.put_conversation(&second).unwrap();
        store
            .update_conversation(&first.id, |c| c.updated_at_ms = 10)
            .unwrap();
        store
            .update_conversation(&second.id, |c| c.updated_at_ms = 20)
            .unwrap();

        let listed = store.list_conversations().unwrap();
        assert_eq!(listed.len(), 2);
        assert_eq!(listed[0].id, second.id);
    }

    #[test]
    fn a_run_is_bound_to_its_task_and_conversation() {
        let (_dir, store) = store();
        let conversation = Conversation::new("Talk", "C:\\work", None, None, Default::default());
        store.put_conversation(&conversation).unwrap();

        let binding = RunBinding {
            run_id: "run-1".to_string(),
            task_id: Some("tsk-1".to_string()),
            conversation_id: Some(conversation.id.clone()),
            engine: "rig".to_string(),
            provider: Some("nvidia-nim".to_string()),
            model: Some("nvidia-nim/m".to_string()),
            effort: Some("high".to_string()),
            engine_session: Some("ses_engine_1".to_string()),
            started_at_ms: 42,
            status: RunStatus::Succeeded,
            error: None,
            finished_at_ms: Some(43),
        };
        store.bind_run(&binding).unwrap();

        let loaded = store.run_binding("run-1").unwrap().expect("the binding");
        assert_eq!(loaded.task_id.as_deref(), Some("tsk-1"));
        assert_eq!(loaded.effort.as_deref(), Some("high"));
        // The engine's own session id is kept as adapter metadata, so a run
        // can be traced back to the engine session that served it.
        assert_eq!(loaded.engine_session.as_deref(), Some("ses_engine_1"));

        let runs = store.runs_for_conversation(&conversation.id).unwrap();
        assert_eq!(runs.len(), 1);
        assert_eq!(runs[0].run_id, "run-1");
        assert_eq!(runs[0].status, RunStatus::Succeeded);

        let mut failed = binding;
        failed.status = RunStatus::Failed;
        failed.error = Some("the provider refused the request".to_string());
        failed.finished_at_ms = Some(44);
        store.bind_run(&failed).unwrap();
        let loaded = store.run_binding("run-1").unwrap().expect("the binding");
        assert_eq!(loaded.status, RunStatus::Failed);
        assert_eq!(
            loaded.error.as_deref(),
            Some("the provider refused the request")
        );
        assert_eq!(loaded.finished_at_ms, Some(44));
    }

    #[test]
    fn a_workspace_must_be_a_folder_that_exists() {
        let (_dir, store) = store();
        assert!(store.add_workspace("C:\\definitely\\not\\here").is_err());
        assert!(store.add_workspace("   ").is_err());
    }

    #[test]
    fn a_workspace_is_remembered_without_the_extended_prefix() {
        let (_dir, store) = store();
        let temp = std::env::temp_dir();
        let added = store.add_workspace(&temp.to_string_lossy()).expect("add");

        assert!(!added.starts_with(r"\\?\"), "got {added}");
        assert!(store.workspaces().unwrap().contains(&added));
    }

    #[test]
    fn a_workspace_can_be_forgotten_again() {
        let (_dir, store) = store();
        let temp = std::env::temp_dir();
        let added = store.add_workspace(&temp.to_string_lossy()).expect("add");

        assert!(store.remove_workspace(&added).expect("remove"));
        assert!(!store.workspaces().unwrap().contains(&added));
        /* A folder that was never there is not an error: there is nothing
        to forget. */
        assert!(!store.remove_workspace("   ").expect("remove"));
    }
}
