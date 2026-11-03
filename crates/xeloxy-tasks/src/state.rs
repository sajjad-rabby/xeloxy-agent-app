//! The durable task state machine.
//!
//! A task moves through a fixed set of states. Every transition is recorded,
//! so a task can be resumed after a crash without repeating completed side
//! effects.

use serde::{Deserialize, Serialize};

/// The lifecycle state of a task.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum TaskState {
    /// Accepted, not started.
    Queued,
    /// Working out what to do.
    Planning,
    /// Waiting for the user to approve an action.
    AwaitingApproval,
    /// Doing the work.
    Running,
    /// Saving progress so the task can resume.
    Checkpointing,
    /// Paused by the user.
    Paused,
    /// A failed attempt is being retried.
    Retrying,
    /// Finished successfully.
    Completed,
    /// Finished unsuccessfully.
    Failed,
    /// Cancelled by the user.
    Cancelled,
}

impl TaskState {
    /// Stable identifier used in the API and the UI.
    pub fn as_str(&self) -> &'static str {
        match self {
            TaskState::Queued => "queued",
            TaskState::Planning => "planning",
            TaskState::AwaitingApproval => "awaiting_approval",
            TaskState::Running => "running",
            TaskState::Checkpointing => "checkpointing",
            TaskState::Paused => "paused",
            TaskState::Retrying => "retrying",
            TaskState::Completed => "completed",
            TaskState::Failed => "failed",
            TaskState::Cancelled => "cancelled",
        }
    }

    /// Parse a state identifier.
    pub fn parse(value: &str) -> Option<Self> {
        Some(match value {
            "queued" => TaskState::Queued,
            "planning" => TaskState::Planning,
            "awaiting_approval" => TaskState::AwaitingApproval,
            "running" => TaskState::Running,
            "checkpointing" => TaskState::Checkpointing,
            "paused" => TaskState::Paused,
            "retrying" => TaskState::Retrying,
            "completed" => TaskState::Completed,
            "failed" => TaskState::Failed,
            "cancelled" => TaskState::Cancelled,
            _ => return None,
        })
    }

    /// Whether the task is finished (successfully or not).
    pub fn is_terminal(&self) -> bool {
        matches!(
            self,
            TaskState::Completed | TaskState::Failed | TaskState::Cancelled
        )
    }

    /// Whether the task is still doing something.
    pub fn is_active(&self) -> bool {
        matches!(
            self,
            TaskState::Planning
                | TaskState::Running
                | TaskState::Checkpointing
                | TaskState::Retrying
                | TaskState::AwaitingApproval
        )
    }

    /// Whether the task was executing when the process died.
    ///
    /// Used by crash recovery: these states cannot survive a restart because
    /// nothing is driving them any more. Intentionally parked states
    /// (`Paused`, `AwaitingApproval`) are *not* included — the user asked for
    /// them to wait, so recovery must not silently resume them.
    pub fn was_executing(&self) -> bool {
        matches!(
            self,
            TaskState::Planning
                | TaskState::Running
                | TaskState::Checkpointing
                | TaskState::Retrying
        )
    }

    /// Whether a transition out of this state is legal.
    pub fn can_transition_to(&self, next: TaskState) -> bool {
        use TaskState::*;
        match (self, next) {
            // Terminal states are final.
            (Completed, _) | (Failed, _) | (Cancelled, _) => false,

            (Queued, Planning)
            | (Queued, Running)
            | (Queued, Cancelled)
            | (Queued, Failed) => true,

            (Planning, Running)
            | (Planning, AwaitingApproval)
            | (Planning, Paused)
            | (Planning, Cancelled)
            | (Planning, Failed)
            | (Planning, Checkpointing)
            // Crash recovery re-queues a task that was mid-flight when the
            // process died.
            | (Planning, Queued) => true,

            (Running, Checkpointing)
            | (Running, AwaitingApproval)
            | (Running, Paused)
            | (Running, Completed)
            | (Running, Failed)
            | (Running, Cancelled)
            | (Running, Retrying)
            // Crash recovery re-queues a task that was mid-flight when the
            // process died.
            | (Running, Queued) => true,

            (AwaitingApproval, Running)
            | (AwaitingApproval, Paused)
            | (AwaitingApproval, Cancelled)
            | (AwaitingApproval, Failed) => true,

            (Checkpointing, Running)
            | (Checkpointing, Completed)
            | (Checkpointing, Paused)
            | (Checkpointing, Failed)
            | (Checkpointing, Cancelled)
            | (Checkpointing, Queued) => true,

            (Paused, Running)
            | (Paused, Queued)
            | (Paused, Cancelled)
            | (Paused, Failed) => true,

            (Retrying, Running)
            | (Retrying, Queued)
            | (Retrying, Failed)
            | (Retrying, Cancelled) => true,

            _ => false,
        }
    }
}

/// A step recorded in a task's plan.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PlanStep {
    pub id: String,
    pub title: String,
    #[serde(default)]
    pub detail: Option<String>,
    #[serde(default)]
    pub status: StepStatus,
    #[serde(default)]
    pub started_at: Option<i64>,
    #[serde(default)]
    pub finished_at: Option<i64>,
}

/// The status of one plan step.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum StepStatus {
    #[default]
    Pending,
    Running,
    Done,
    Failed,
    Skipped,
}

impl StepStatus {
    pub fn as_str(&self) -> &'static str {
        match self {
            StepStatus::Pending => "pending",
            StepStatus::Running => "running",
            StepStatus::Done => "done",
            StepStatus::Failed => "failed",
            StepStatus::Skipped => "skipped",
        }
    }
}

/// A durable task.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Task {
    /// Stable task id, e.g. `tsk_...`.
    pub id: String,
    /// The project/workspace the task belongs to.
    pub project_id: String,
    /// What the user asked for.
    pub title: String,
    #[serde(default)]
    pub prompt: String,
    pub state: TaskState,
    /// The provider/model serving the task.
    #[serde(default)]
    pub model: Option<String>,
    /// The agent handling the task.
    #[serde(default)]
    pub agent: Option<String>,
    /// The current plan.
    #[serde(default)]
    pub plan: Vec<PlanStep>,
    /// Files the task changed, with the task that changed them.
    #[serde(default)]
    pub changed_files: Vec<ChangedFile>,
    /// How many attempts have been made.
    #[serde(default)]
    pub attempts: u32,
    /// Maximum attempts before the task fails.
    #[serde(default)]
    pub max_attempts: u32,
    /// The idempotency key, when the task has one.
    #[serde(default)]
    pub idempotency_key: Option<String>,
    /// Wall-clock deadline in epoch milliseconds.
    #[serde(default)]
    pub deadline_ms: Option<i64>,
    #[serde(default)]
    pub created_at: i64,
    #[serde(default)]
    pub updated_at: i64,
    #[serde(default)]
    pub started_at: Option<i64>,
    #[serde(default)]
    pub finished_at: Option<i64>,
    #[serde(default)]
    pub error: Option<String>,
    /// The parent task, for delegated subtasks.
    #[serde(default)]
    pub parent_id: Option<String>,
    /// The OpenCode session backing this task.
    #[serde(default)]
    pub session_id: Option<String>,
}

/// A file a task changed.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ChangedFile {
    pub path: String,
    /// `added`, `modified` or `deleted`.
    pub status: String,
    #[serde(default)]
    pub additions: u32,
    #[serde(default)]
    pub deletions: u32,
    /// The task that made the change.
    #[serde(default)]
    pub task_id: Option<String>,
}

/// A saved checkpoint.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Checkpoint {
    pub task_id: String,
    /// Monotonic sequence number within the task.
    pub seq: u64,
    /// The plan step the checkpoint was taken at.
    #[serde(default)]
    pub step_id: Option<String>,
    /// Arbitrary state the task wants to resume from.
    #[serde(default)]
    pub payload: serde_json::Value,
    /// Side effects already completed, so they are not repeated.
    #[serde(default)]
    pub completed_effects: Vec<String>,
    pub created_at: i64,
}

/// A recorded state transition.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TaskEvent {
    pub task_id: String,
    pub from: TaskState,
    pub to: TaskState,
    pub at: i64,
    #[serde(default)]
    pub detail: Option<String>,
}

impl Task {
    /// Create a new queued task.
    pub fn new(
        project_id: impl Into<String>,
        title: impl Into<String>,
        prompt: impl Into<String>,
    ) -> Self {
        let now = chrono::Utc::now().timestamp_millis();
        Self {
            id: format!("tsk_{}", uuid::Uuid::new_v4().simple()),
            project_id: project_id.into(),
            title: title.into(),
            prompt: prompt.into(),
            state: TaskState::Queued,
            model: None,
            agent: None,
            plan: Vec::new(),
            changed_files: Vec::new(),
            attempts: 0,
            max_attempts: 3,
            idempotency_key: None,
            deadline_ms: None,
            created_at: now,
            updated_at: now,
            started_at: None,
            finished_at: None,
            error: None,
            parent_id: None,
            session_id: None,
        }
    }

    /// Whether the task has passed its deadline.
    pub fn is_expired(&self, now_ms: i64) -> bool {
        self.deadline_ms
            .map(|deadline| now_ms > deadline)
            .unwrap_or(false)
    }

    /// Whether another attempt is allowed.
    pub fn can_retry(&self) -> bool {
        self.attempts < self.max_attempts
    }

    /// The elapsed time in milliseconds, when the task has started.
    pub fn elapsed_ms(&self, now_ms: i64) -> Option<i64> {
        self.started_at.map(|start| now_ms - start)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn terminal_states_are_final() {
        assert!(!TaskState::Completed.can_transition_to(TaskState::Running));
        assert!(!TaskState::Failed.can_transition_to(TaskState::Running));
        assert!(!TaskState::Cancelled.can_transition_to(TaskState::Running));
    }

    #[test]
    fn running_can_checkpoint_and_complete() {
        assert!(TaskState::Running.can_transition_to(TaskState::Checkpointing));
        assert!(TaskState::Running.can_transition_to(TaskState::Completed));
        assert!(TaskState::Running.can_transition_to(TaskState::AwaitingApproval));
    }

    #[test]
    fn queued_cannot_jump_to_completed() {
        assert!(!TaskState::Queued.can_transition_to(TaskState::Completed));
        assert!(TaskState::Queued.can_transition_to(TaskState::Running));
    }

    #[test]
    fn states_round_trip_through_strings() {
        for state in [
            TaskState::Queued,
            TaskState::AwaitingApproval,
            TaskState::Checkpointing,
            TaskState::Cancelled,
        ] {
            assert_eq!(TaskState::parse(state.as_str()), Some(state));
        }
        assert_eq!(TaskState::parse("nope"), None);
    }

    #[test]
    fn task_expiry_and_retry_budget() {
        let mut task = Task::new("p1", "title", "prompt");
        assert!(!task.is_expired(1000));
        task.deadline_ms = Some(500);
        assert!(task.is_expired(1000));
        assert!(task.can_retry());
        task.attempts = 3;
        assert!(!task.can_retry());
    }
}
