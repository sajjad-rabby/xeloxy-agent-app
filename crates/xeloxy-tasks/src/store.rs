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

use std::path::{Path, PathBuf};
use std::sync::Arc;

use redb::{Database, ReadableTable, TableDefinition};
use xeloxy_core::{Result, XeloxyError};

use crate::state::{Checkpoint, Task, TaskEvent, TaskState};

const TASKS: TableDefinition<&str, &[u8]> = TableDefinition::new("tasks");
const CHECKPOINTS: TableDefinition<&str, &[u8]> = TableDefinition::new("checkpoints");
const EVENTS: TableDefinition<&str, &[u8]> = TableDefinition::new("task_events");
const IDEMPOTENCY: TableDefinition<&str, &str> = TableDefinition::new("idempotency");

/// Key for a checkpoint row: `<task_id>#<seq>`.
fn checkpoint_key(task_id: &str, seq: u64) -> String {
    format!("{task_id}#{seq:020}")
}

/// Key for an event row: `<task_id>#<seq>#<millis>` so rows sort by time.
fn event_key(task_id: &str, seq: u64, at_ms: i64) -> String {
    format!("{task_id}#{seq:020}#{at_ms}")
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
        }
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
}
