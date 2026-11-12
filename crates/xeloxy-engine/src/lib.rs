//! Supervisor and client for the headless OpenCode server engine.
//!
//! The supervisor owns the `opencode serve` child process, walks a four-rung
//! readiness ladder, restarts it with exponential backoff when it dies and
//! publishes every state change on the shared [`xeloxy_core::EventBus`].
//!
//! # API surface
//!
//! OpenCode 1.18.30 exposes two HTTP surfaces:
//!
//! * the **v2 contract** under `/api/*` — the target of [`client`];
//! * the **legacy surface** at the root — reachable only through the
//!   explicitly isolated adapter in [`compat`].
//!
//! The request and response shapes were generated from the server's own
//! OpenAPI 3.1 document, not guessed.

pub mod client;
pub mod compat;
pub mod config;
pub mod events;
pub mod openapi;
pub mod readiness;
pub mod supervisor;

pub use client::{EngineClient, ModelRef, SavedPermission, ServerAuth, Session};
pub use compat::{PromptDispatcher, PromptOutcome, PromptTransport};
pub use config::EngineConfig;
pub use events::{parse_sse_block, parse_sse_line, EventCursor, ServerEvent, SseEvent};
pub use openapi::ApiCompat;
pub use readiness::{Readiness, ReadinessReport};
pub use supervisor::{
    backoff_delays, dispatcher_for, EngineSupervisor, DEFAULT_SERVER_USERNAME, MINIMAL_PROMPT,
    SERVER_PASSWORD_CREDENTIAL, SERVER_USERNAME_CREDENTIAL,
};

#[cfg(test)]
mod tests;
