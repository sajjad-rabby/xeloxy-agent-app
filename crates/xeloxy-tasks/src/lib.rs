//! Durable task orchestration, checkpoints and the task centre.
//!
//! Tasks survive a restart: state, plan, checkpoints and the record of
//! completed side effects live in a transactional embedded store, so a task
//! resumes where it stopped instead of repeating work.

pub mod board;
pub mod orchestrator;
pub mod state;
pub mod store;

pub use board::{BoardCard, BoardColumn, BoardEvent, BoardStore, Priority};
pub use orchestrator::{retry_delay, Directive, Orchestrator, OrchestratorConfig};
pub use state::{ChangedFile, Checkpoint, PlanStep, StepStatus, Task, TaskEvent, TaskState};
pub use store::TaskStore;
