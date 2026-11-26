//! Durable task orchestration, checkpoints and the task centre.
//!
//! Tasks survive a restart: state, plan, checkpoints and the record of
//! completed side effects live in a transactional embedded store, so a task
//! resumes where it stopped instead of repeating work.
//!
//! The same store is the canonical conversation record. Both engines write
//! their transcript, their task and their run binding here, so a
//! conversation is never split across two histories.

pub mod automation;
pub mod board;
pub mod conversation;
pub mod orchestrator;
pub mod state;
pub mod store;

pub use automation::{
    Automation, AutomationRun, AutomationStore, RunStatus, Schedule, DEFAULT_MAX_ATTEMPTS,
    RETRY_DELAY_MS,
};
pub use board::{BoardCard, BoardColumn, BoardEvent, BoardStore, Priority};
pub use conversation::{
    Conversation, ConversationMessage, EngineSession, MessagePart, QueuedMessage, RunBinding,
};
pub use orchestrator::{retry_delay, Directive, Orchestrator, OrchestratorConfig};
pub use state::{ChangedFile, Checkpoint, PlanStep, StepStatus, Task, TaskEvent, TaskState};
pub use store::TaskStore;
