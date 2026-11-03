//! Supervisor and client for the headless OpenCode server engine.
//!
//! The supervisor owns the `opencode serve` child process, waits for it to
//! become healthy, restarts it with exponential backoff when it dies and
//! publishes every state change on the shared [`xeloxy_core::EventBus`].

pub mod client;
pub mod config;
pub mod events;
pub mod supervisor;

pub use client::EngineClient;
pub use config::EngineConfig;
pub use events::{parse_sse_block, parse_sse_line, SseEvent};
pub use supervisor::{backoff_delays, EngineState, EngineSupervisor};

#[cfg(test)]
mod tests;
