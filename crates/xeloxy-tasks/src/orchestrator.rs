//! Task orchestration.
//!
//! The orchestrator owns the *rules*, not the work itself:
//!
//! * transitions are validated against the state machine;
//! * retries are bounded with exponential backoff;
//! * deadlines fail a task instead of letting it run forever;
//! * approval-gated work parks the task in `awaiting_approval`;
//! * resume replays from the newest checkpoint and never repeats a side
//!   effect that its idempotency key says already completed.

use std::time::Duration;

use xeloxy_core::{Result, XeloxyError};
use xeloxy_security::AuditKind;

use crate::state::{Checkpoint, Task, TaskState};
use crate::store::TaskStore;

/// How the orchestrator is configured.
#[derive(Debug, Clone)]
pub struct OrchestratorConfig {
    /// Base delay for the first retry.
    pub retry_base: Duration,
    /// Maximum delay between retries.
    pub retry_cap: Duration,
    /// Whether a task needs explicit approval before it may run.
    pub require_approval_to_start: bool,
}

impl Default for OrchestratorConfig {
    fn default() -> Self {
        Self {
            retry_base: Duration::from_millis(500),
            retry_cap: Duration::from_secs(30),
            require_approval_to_start: false,
        }
    }
}

/// Delay before attempt `n` (1-based), exponential with a cap.
pub fn retry_delay(config: &OrchestratorConfig, attempt: u32) -> Duration {
    let exponent = attempt.saturating_sub(1).min(16);
    let millis = config
        .retry_base
        .as_millis()
        .saturating_mul(1u128 << exponent);
    Duration::from_millis(
        millis
            .min(config.retry_cap.as_millis())
            .min(u64::MAX as u128) as u64,
    )
}

/// What the orchestrator decided the caller should do next.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Directive {
    /// Run the task now.
    Run,
    /// Wait this long, then run (retry backoff).
    RunAfter(Duration),
    /// Ask the user for approval first.
    RequestApproval,
    /// The task is parked; nothing to do.
    Parked,
    /// The task is finished; nothing to do.
    Finished,
}

/// Drives tasks through their lifecycle on top of a [`TaskStore`].
pub struct Orchestrator {
    store: TaskStore,
    config: OrchestratorConfig,
    audit: xeloxy_security::AuditLog,
}

impl Orchestrator {
    /// Build an orchestrator over a store.
    pub fn new(
        store: TaskStore,
        config: OrchestratorConfig,
        audit: xeloxy_security::AuditLog,
    ) -> Self {
        Self {
            store,
            config,
            audit,
        }
    }

    /// The underlying store.
    pub fn store(&self) -> &TaskStore {
        &self.store
    }

    /// Create and persist a new task.
    pub fn submit(&self, mut task: Task) -> Result<Task> {
        if let Some(key) = task.idempotency_key.clone() {
            if !self.store.claim_idempotency_key(&key, &task.id)? {
                let owner = self.store.idempotency_owner(&key)?;
                return Err(XeloxyError::Config(format!(
                    "idempotency key `{key}` is already claimed by {}",
                    owner.as_deref().unwrap_or("another task")
                )));
            }
        }
        if self.config.require_approval_to_start {
            task.state = TaskState::AwaitingApproval;
        }
        self.store.put_task(&task)?;
        self.audit.record(
            AuditKind::Session,
            format!("task {} submitted", task.id),
            None,
            None,
            Some("allow"),
            serde_json::json!({"task_id": task.id, "title": task.title}),
        );
        Ok(task)
    }

    /// Decide what should happen to a task next, without changing it.
    pub fn directive(&self, task: &Task) -> Result<Directive> {
        let now = chrono::Utc::now().timestamp_millis();
        if task.state.is_terminal() {
            return Ok(Directive::Finished);
        }
        if task.is_expired(now) {
            return Ok(Directive::Finished);
        }
        match task.state {
            TaskState::Queued => {
                if self.config.require_approval_to_start {
                    Ok(Directive::RequestApproval)
                } else {
                    Ok(Directive::Run)
                }
            }
            TaskState::AwaitingApproval => Ok(Directive::RequestApproval),
            TaskState::Paused => Ok(Directive::Parked),
            TaskState::Retrying => Ok(Directive::RunAfter(retry_delay(
                &self.config,
                task.attempts.max(1),
            ))),
            _ => Ok(Directive::Run),
        }
    }

    /// Move a task into `running`.
    pub fn start(&self, task_id: &str) -> Result<Task> {
        let task = self.store.transition(task_id, TaskState::Running, None)?;
        Ok(task)
    }

    /// Move a task into `planning`.
    pub fn plan(&self, task_id: &str) -> Result<Task> {
        self.store.transition(task_id, TaskState::Planning, None)
    }

    /// Park a task until the user answers an approval request.
    pub fn await_approval(&self, task_id: &str, detail: Option<&str>) -> Result<Task> {
        let task = self
            .store
            .transition(task_id, TaskState::AwaitingApproval, detail)?;
        self.audit.record(
            AuditKind::Approval,
            format!("task {task_id} awaits approval"),
            None,
            None,
            Some("pending"),
            serde_json::json!({"task_id": task_id, "detail": detail}),
        );
        Ok(task)
    }

    /// Record the user's approval answer and resume or fail the task.
    pub fn resolve_approval(&self, task_id: &str, approved: bool) -> Result<Task> {
        if approved {
            self.audit.record(
                AuditKind::Approval,
                format!("task {task_id} approved"),
                None,
                None,
                Some("allow"),
                serde_json::json!({"task_id": task_id}),
            );
            self.store
                .transition(task_id, TaskState::Running, Some("approved"))
        } else {
            self.audit.record(
                AuditKind::Approval,
                format!("task {task_id} rejected"),
                None,
                None,
                Some("deny"),
                serde_json::json!({"task_id": task_id}),
            );
            self.store
                .transition(task_id, TaskState::Cancelled, Some("rejected by user"))
        }
    }

    /// Save a checkpoint with the side effects completed so far.
    pub fn checkpoint(
        &self,
        task_id: &str,
        step_id: Option<&str>,
        payload: serde_json::Value,
        completed_effects: Vec<String>,
    ) -> Result<Checkpoint> {
        let task = self
            .store
            .get_task(task_id)?
            .ok_or_else(|| XeloxyError::NotFound(format!("task {task_id}")))?;
        let seq = self
            .store
            .latest_checkpoint(task_id)?
            .map(|checkpoint| checkpoint.seq + 1)
            .unwrap_or(0);
        let checkpoint = Checkpoint {
            task_id: task_id.to_string(),
            seq,
            step_id: step_id.map(str::to_string),
            payload,
            completed_effects,
            created_at: chrono::Utc::now().timestamp_millis(),
        };
        self.store.save_checkpoint(&checkpoint)?;
        let _ = task;
        Ok(checkpoint)
    }

    /// Pause a running task.
    pub fn pause(&self, task_id: &str) -> Result<Task> {
        self.store.transition(task_id, TaskState::Paused, None)
    }

    /// Resume a paused task.
    pub fn resume(&self, task_id: &str) -> Result<Task> {
        self.store
            .transition(task_id, TaskState::Running, Some("resumed"))
    }

    /// Cancel a task.
    pub fn cancel(&self, task_id: &str, reason: Option<&str>) -> Result<Task> {
        let task = self
            .store
            .transition(task_id, TaskState::Cancelled, reason)?;
        self.audit.record(
            AuditKind::Session,
            format!("task {task_id} cancelled"),
            None,
            None,
            Some("allow"),
            serde_json::json!({"task_id": task_id, "reason": reason}),
        );
        Ok(task)
    }

    /// Record a failure and either schedule a retry or fail the task.
    ///
    /// Returns `Some(delay)` when the task will be retried.
    pub fn fail(&self, task_id: &str, error: &str) -> Result<Option<Duration>> {
        let task = self
            .store
            .get_task(task_id)?
            .ok_or_else(|| XeloxyError::NotFound(format!("task {task_id}")))?;

        self.audit.record(
            AuditKind::Error,
            format!("task {task_id} attempt {} failed", task.attempts + 1),
            None,
            None,
            Some("error"),
            serde_json::json!({"task_id": task_id, "error": error}),
        );

        if task.can_retry() {
            // Count this failed attempt first, then decide whether another
            // one is allowed: `max_attempts` bounds the *total* number of
            // attempts, including the first.
            let updated = self.store.update_task(task_id, |task| {
                task.attempts += 1;
                task.error = Some(error.to_string());
            })?;
            if updated.attempts < updated.max_attempts {
                let task = self
                    .store
                    .transition(task_id, TaskState::Retrying, Some(error))?;
                Ok(Some(retry_delay(&self.config, task.attempts.max(1))))
            } else {
                self.store
                    .transition(task_id, TaskState::Failed, Some(error))?;
                Ok(None)
            }
        } else {
            self.store
                .update_task(task_id, |task| task.error = Some(error.to_string()))?;
            self.store
                .transition(task_id, TaskState::Failed, Some(error))?;
            Ok(None)
        }
    }

    /// Mark a task completed.
    pub fn complete(&self, task_id: &str) -> Result<Task> {
        self.store.transition(task_id, TaskState::Completed, None)
    }

    /// Resume a task from its newest checkpoint.
    ///
    /// Returns the checkpoint to resume from, or `None` when the task has no
    /// checkpoint. Side effects listed in the checkpoint are *not* repeated:
    /// the caller checks `completed_effects` (or the idempotency store)
    /// before doing work.
    pub fn resume_from_checkpoint(&self, task_id: &str) -> Result<Option<Checkpoint>> {
        let task = self
            .store
            .get_task(task_id)?
            .ok_or_else(|| XeloxyError::NotFound(format!("task {task_id}")))?;

        if task.state.is_terminal() {
            return Err(XeloxyError::Config(format!(
                "task {task_id} is terminal and cannot be resumed"
            )));
        }

        let checkpoint = self.store.latest_checkpoint(task_id)?;
        if let Some(checkpoint) = &checkpoint {
            self.audit.record(
                AuditKind::Session,
                format!("task {task_id} resuming from checkpoint {}", checkpoint.seq),
                None,
                None,
                Some("allow"),
                serde_json::json!({
                    "task_id": task_id,
                    "checkpoint": checkpoint.seq,
                    "completed_effects": checkpoint.completed_effects,
                }),
            );
        }

        // A paused task must be resumed through the state machine; a queued or
        // retrying task can go straight to running.
        match task.state {
            TaskState::Paused => {
                self.store
                    .transition(task_id, TaskState::Running, Some("resumed"))?;
            }
            TaskState::Queued | TaskState::Retrying | TaskState::Planning => {
                self.store
                    .transition(task_id, TaskState::Running, Some("resumed"))?;
            }
            TaskState::Running | TaskState::AwaitingApproval | TaskState::Checkpointing => {}
            TaskState::Completed | TaskState::Failed | TaskState::Cancelled => {}
        }

        Ok(checkpoint)
    }

    /// Recover tasks after a restart.
    ///
    /// Tasks that were mid-flight when the process died are moved back to
    /// `queued` so the caller can re-drive them from their checkpoints. The
    /// returned list is what the caller should look at.
    ///
    /// Tasks the user parked on purpose (`paused`) or that are waiting for an
    /// approval are left alone: recovery must not silently resume work the
    /// user deliberately stopped.
    pub fn recover_after_restart(&self) -> Result<Vec<Task>> {
        let mut recovered = Vec::new();
        for task in self.store.list_tasks()? {
            if task.state.was_executing() {
                let restored = self.store.transition(
                    &task.id,
                    TaskState::Queued,
                    Some("recovered after restart"),
                )?;
                recovered.push(restored);
            }
        }
        Ok(recovered)
    }

    /// Fail every task whose deadline has passed.
    pub fn enforce_deadlines(&self) -> Result<Vec<String>> {
        let now = chrono::Utc::now().timestamp_millis();
        let mut expired = Vec::new();
        for task in self.store.list_tasks()? {
            if task.is_expired(now) && !task.state.is_terminal() {
                self.store
                    .transition(&task.id, TaskState::Failed, Some("deadline exceeded"))?;
                expired.push(task.id);
            }
        }
        Ok(expired)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::state::TaskState;
    use crate::store::TaskStore;
    use xeloxy_security::{AuditLog, Redactor};

    fn orchestrator() -> (tempfile::TempDir, Orchestrator) {
        let dir = tempfile::tempdir().unwrap();
        let store = TaskStore::open(dir.path().join("tasks.redb")).unwrap();
        let audit = AuditLog::new(dir.path().join("audit.jsonl"), Redactor::new());
        let orchestrator = Orchestrator::new(store, OrchestratorConfig::default(), audit);
        (dir, orchestrator)
    }

    #[test]
    fn retry_delay_is_exponential_and_capped() {
        let config = OrchestratorConfig::default();
        assert_eq!(retry_delay(&config, 1), Duration::from_millis(500));
        assert_eq!(retry_delay(&config, 2), Duration::from_millis(1000));
        assert_eq!(retry_delay(&config, 3), Duration::from_millis(2000));
        assert_eq!(retry_delay(&config, 20), Duration::from_secs(30));
    }

    #[test]
    fn submit_start_complete_lifecycle() {
        let (_dir, orchestrator) = orchestrator();
        let task = orchestrator.submit(Task::new("p1", "t", "p")).unwrap();

        assert_eq!(orchestrator.directive(&task).unwrap(), Directive::Run);

        orchestrator.start(&task.id).unwrap();
        orchestrator.complete(&task.id).unwrap();

        let finished = orchestrator.store().get_task(&task.id).unwrap().unwrap();
        assert_eq!(finished.state, TaskState::Completed);
        assert!(finished.finished_at.is_some());
        assert_eq!(
            orchestrator.directive(&finished).unwrap(),
            Directive::Finished
        );
    }

    #[test]
    fn approval_gate_parks_and_resumes() {
        let (_dir, orchestrator) = orchestrator();
        let task = orchestrator.submit(Task::new("p1", "t", "p")).unwrap();
        orchestrator.start(&task.id).unwrap();
        orchestrator
            .await_approval(&task.id, Some("delete files"))
            .unwrap();

        let parked = orchestrator.store().get_task(&task.id).unwrap().unwrap();
        assert_eq!(parked.state, TaskState::AwaitingApproval);
        assert_eq!(
            orchestrator.directive(&parked).unwrap(),
            Directive::RequestApproval
        );

        orchestrator.resolve_approval(&task.id, true).unwrap();
        let resumed = orchestrator.store().get_task(&task.id).unwrap().unwrap();
        assert_eq!(resumed.state, TaskState::Running);
    }

    #[test]
    fn rejected_approval_cancels_the_task() {
        let (_dir, orchestrator) = orchestrator();
        let task = orchestrator.submit(Task::new("p1", "t", "p")).unwrap();
        orchestrator.start(&task.id).unwrap();
        orchestrator.await_approval(&task.id, None).unwrap();
        orchestrator.resolve_approval(&task.id, false).unwrap();

        let cancelled = orchestrator.store().get_task(&task.id).unwrap().unwrap();
        assert_eq!(cancelled.state, TaskState::Cancelled);
    }

    #[test]
    fn failure_retries_then_fails() {
        let (_dir, orchestrator) = orchestrator();
        let task = orchestrator.submit(Task::new("p1", "t", "p")).unwrap();
        orchestrator.start(&task.id).unwrap();

        // max_attempts defaults to 3, so two retries then a final failure.
        assert!(orchestrator.fail(&task.id, "boom 1").unwrap().is_some());
        let retrying = orchestrator.store().get_task(&task.id).unwrap().unwrap();
        assert_eq!(retrying.state, TaskState::Retrying);
        assert_eq!(retrying.attempts, 1);

        // Retrying -> Running is legal, then fail again.
        orchestrator.start(&task.id).unwrap();
        assert!(orchestrator.fail(&task.id, "boom 2").unwrap().is_some());

        orchestrator.start(&task.id).unwrap();
        assert!(orchestrator.fail(&task.id, "boom 3").unwrap().is_none());
        let failed = orchestrator.store().get_task(&task.id).unwrap().unwrap();
        assert_eq!(failed.state, TaskState::Failed);
        assert_eq!(failed.error.as_deref(), Some("boom 3"));
    }

    #[test]
    fn checkpoint_resume_reports_completed_effects() {
        let (_dir, orchestrator) = orchestrator();
        let task = orchestrator.submit(Task::new("p1", "t", "p")).unwrap();
        orchestrator.start(&task.id).unwrap();

        orchestrator
            .checkpoint(
                &task.id,
                Some("step-1"),
                serde_json::json!({"progress": "half"}),
                vec!["wrote-file-a".to_string()],
            )
            .unwrap();

        orchestrator.pause(&task.id).unwrap();
        let checkpoint = orchestrator
            .resume_from_checkpoint(&task.id)
            .unwrap()
            .unwrap();
        assert_eq!(checkpoint.seq, 0);
        assert_eq!(
            checkpoint.completed_effects,
            vec!["wrote-file-a".to_string()]
        );

        let resumed = orchestrator.store().get_task(&task.id).unwrap().unwrap();
        assert_eq!(resumed.state, TaskState::Running);
    }

    #[test]
    fn idempotency_blocks_duplicate_submission() {
        let (_dir, orchestrator) = orchestrator();
        let mut task = Task::new("p1", "t", "p");
        task.idempotency_key = Some("unique-effect".to_string());
        orchestrator.submit(task.clone()).unwrap();

        let mut duplicate = Task::new("p1", "t2", "p2");
        duplicate.idempotency_key = Some("unique-effect".to_string());
        assert!(orchestrator.submit(duplicate).is_err());
    }

    #[test]
    fn deadlines_fail_expired_tasks() {
        let (_dir, orchestrator) = orchestrator();
        let mut task = Task::new("p1", "t", "p");
        task.deadline_ms = Some(chrono::Utc::now().timestamp_millis() - 1000);
        orchestrator.submit(task.clone()).unwrap();

        let expired = orchestrator.enforce_deadlines().unwrap();
        assert_eq!(expired, vec![task.id.clone()]);

        let failed = orchestrator.store().get_task(&task.id).unwrap().unwrap();
        assert_eq!(failed.state, TaskState::Failed);
    }

    #[test]
    fn recovery_requeues_active_tasks() {
        let (_dir, orchestrator) = orchestrator();
        let mut running = Task::new("p1", "running", "p");
        running.state = TaskState::Running;
        let mut paused = Task::new("p1", "paused", "p");
        paused.state = TaskState::Paused;
        let mut done = Task::new("p1", "done", "p");
        done.state = TaskState::Completed;
        orchestrator.store().put_task(&running).unwrap();
        orchestrator.store().put_task(&paused).unwrap();
        orchestrator.store().put_task(&done).unwrap();

        let recovered = orchestrator.recover_after_restart().unwrap();
        // Only the task that was executing when the process died is re-queued.
        assert_eq!(recovered.len(), 1);
        assert_eq!(recovered[0].id, running.id);
        assert_eq!(recovered[0].state, TaskState::Queued);

        // A task the user paused on purpose stays parked.
        let paused_after = orchestrator.store().get_task(&paused.id).unwrap().unwrap();
        assert_eq!(paused_after.state, TaskState::Paused);

        let done_after = orchestrator.store().get_task(&done.id).unwrap().unwrap();
        assert_eq!(done_after.state, TaskState::Completed);
    }
}
