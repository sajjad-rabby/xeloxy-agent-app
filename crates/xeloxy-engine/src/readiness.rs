//! Engine readiness states.
//!
//! The directive is explicit that these are four different facts and must not
//! be collapsed into one "ready" flag:
//!
//! 1. **process started** — the child process exists.
//! 2. **HTTP server reachable** — something answers on the port.
//! 3. **authenticated API healthy** — the API answers *with valid
//!    credentials* and reports healthy.
//! 4. **ready for a real session/model request** — a session can be created
//!    and a model request can be issued.
//!
//! A `401` proves only (2). It never proves (3) or (4).

use serde::{Deserialize, Serialize};

use crate::openapi::ApiCompat;

/// The readiness of the supervised OpenCode engine.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Readiness {
    /// No child process.
    Stopped,
    /// The child process was spawned but has not answered yet.
    ProcessStarted,
    /// Something answers HTTP on the port (this may be an auth challenge).
    HttpReachable,
    /// The API answered an authenticated health request successfully.
    ApiAuthenticated,
    /// A session could be created and a model request issued.
    ModelReady,
    /// The engine is running but something is wrong.
    Degraded,
    /// The engine failed to start or died.
    Failed,
}

impl Readiness {
    /// Stable identifier used in the API and the UI.
    pub fn as_str(&self) -> &'static str {
        match self {
            Readiness::Stopped => "stopped",
            Readiness::ProcessStarted => "process_started",
            Readiness::HttpReachable => "http_reachable",
            Readiness::ApiAuthenticated => "api_authenticated",
            Readiness::ModelReady => "model_ready",
            Readiness::Degraded => "degraded",
            Readiness::Failed => "failed",
        }
    }

    /// Human readable label shown in the UI.
    pub fn label(&self) -> &'static str {
        match self {
            Readiness::Stopped => "Engine stopped",
            Readiness::ProcessStarted => "Daemon starting",
            Readiness::HttpReachable => "Daemon online",
            Readiness::ApiAuthenticated => "API authenticated",
            Readiness::ModelReady => "Model ready",
            Readiness::Degraded => "Engine degraded",
            Readiness::Failed => "Engine failed",
        }
    }

    /// How far along the readiness ladder this state is.
    ///
    /// Used to decide whether a state change is an improvement.
    pub fn rank(&self) -> u8 {
        match self {
            Readiness::Stopped => 0,
            Readiness::Failed => 1,
            Readiness::ProcessStarted => 2,
            Readiness::HttpReachable => 3,
            Readiness::ApiAuthenticated => 4,
            Readiness::ModelReady => 5,
            Readiness::Degraded => 2,
        }
    }

    /// Whether the engine can accept a real request.
    pub fn is_usable(&self) -> bool {
        matches!(self, Readiness::ModelReady)
    }
}

/// A full readiness report, including the evidence behind each claim.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ReadinessReport {
    pub state: Readiness,
    pub label: String,
    /// The OpenCode version reported by the server, when authenticated.
    pub server_version: Option<String>,
    /// The OpenCode binary path XELOXY launched.
    pub binary: Option<String>,
    /// The process id of the supervised child.
    pub pid: Option<u32>,
    /// Which API surface the prompt transport uses.
    pub prompt_transport: String,
    /// Why the prompt transport is what it is.
    pub prompt_transport_reason: String,
    /// What the server's own OpenAPI document says about the surface the
    /// client calls, when the document could be retrieved and validated.
    pub api_compat: Option<ApiCompat>,
    /// Whether a provider is connected and usable.
    pub provider_connected: bool,
    /// The provider/model that would serve a request.
    pub active_model: Option<String>,
    /// Free-form detail for the UI.
    pub detail: Option<String>,
}

impl ReadinessReport {
    /// Build a report for a given state.
    pub fn new(state: Readiness) -> Self {
        Self {
            state,
            label: state.label().to_string(),
            server_version: None,
            binary: None,
            pid: None,
            prompt_transport: "unknown".to_string(),
            prompt_transport_reason: String::new(),
            api_compat: None,
            provider_connected: false,
            active_model: None,
            detail: None,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ranks_increase_along_the_ladder() {
        assert!(Readiness::ProcessStarted.rank() < Readiness::HttpReachable.rank());
        assert!(Readiness::HttpReachable.rank() < Readiness::ApiAuthenticated.rank());
        assert!(Readiness::ApiAuthenticated.rank() < Readiness::ModelReady.rank());
    }

    #[test]
    fn only_model_ready_is_usable() {
        assert!(!Readiness::HttpReachable.is_usable());
        assert!(!Readiness::ApiAuthenticated.is_usable());
        assert!(Readiness::ModelReady.is_usable());
    }

    #[test]
    fn labels_are_distinct() {
        let labels = [
            Readiness::ProcessStarted.label(),
            Readiness::HttpReachable.label(),
            Readiness::ApiAuthenticated.label(),
            Readiness::ModelReady.label(),
        ];
        let unique: std::collections::HashSet<_> = labels.iter().collect();
        assert_eq!(unique.len(), labels.len());
    }
}
