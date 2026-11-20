//! Supervisor and client for the headless OpenCode server engine.
//!
//! The supervisor owns the `opencode serve` child process, walks a four-rung
//! readiness ladder, restarts it with exponential backoff when it dies and
//! publishes every state change on the shared [`xeloxy_core::EventBus`].
//!
//! # API surface
//!
//! XELOXY runs the OpenCode **V2** engine, and V2 has one HTTP surface:
//! the contract under `/api/*` described by [`client`]. The V1 engine's
//! legacy root-level surface is gone, and with it the adapter that used to
//! reach it.
//!
//! The request and response shapes come from the server's own OpenAPI 3.1
//! document, not guessed.

pub mod client;
pub mod compat;
pub mod config;
pub mod events;
pub mod openapi;
pub mod readiness;
pub mod supervisor;

pub use client::{
    ContextItem, EngineClient, ModelRef, ReplyTiming, SavedPermission, ServerAuth, Session,
};
pub use compat::{PromptDispatcher, PromptOutcome, PromptTransport};
pub use config::EngineConfig;
pub use events::{parse_sse_block, parse_sse_line, EventCursor, ServerEvent, SseEvent};
pub use openapi::ApiCompat;
pub use readiness::{Readiness, ReadinessReport};
pub use supervisor::{
    backoff_delays, dispatcher_for, EngineSupervisor, DEFAULT_SERVER_USERNAME, MINIMAL_PROMPT,
    SERVER_PASSWORD_CREDENTIAL,
};

/// The agent XELOXY's sidecar runs as.
///
/// The name is written into the sidecar's configuration and the session is
/// switched to it, so both sides have to agree on it.
pub const AGENT_NAME: &str = "xeloxy";

#[cfg(test)]
mod tests;
