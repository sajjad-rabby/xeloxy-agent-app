//! The Rig adapter for XELOXY.
//!
//! Rig is a second agent engine, written in Rust, that XELOXY can run
//! alongside the supervised OpenCode server. The adapter keeps Rig inside
//! XELOXY's own boundaries:
//!
//! - the model comes from XELOXY's provider directory and the key comes from
//!   XELOXY's vault;
//! - every tool call is checked by XELOXY's permission model and written to
//!   XELOXY's audit log before the tool runs;
//! - the tools themselves are XELOXY's own MCP capabilities;
//! - Rig keeps no store. XELOXY's task store and conversation store own the
//!   persistence, and the Rig run id is bound to the XELOXY task and
//!   conversation ids;
//! - the engine that ran is recorded in the telemetry, so a task is never
//!   silently moved between engines.
//!
//! OpenCode stays the primary engine. Rig is opt-in.

pub mod choice;
pub mod engine;
pub mod error;
pub mod permission;
pub mod provider;
pub mod tools;

pub use choice::{resolve, ResolvedEngine};
pub use engine::{
    effort_params, RigEngine, RigEngineConfig, RigOutcome, RigTelemetry, Turn, TurnRole,
    DEFAULT_MAX_TURNS,
};
pub use error::RigError;
pub use permission::{RigPermissionHook, ToolCapabilities};
pub use provider::{build_model, supports};
pub use tools::{build_tools, capabilities_for_server, capability_for_permissions};

#[cfg(test)]
mod tests;
