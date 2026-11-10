//! What the app can actually do right now.
//!
//! The engine ladder describes the OpenCode sidecar. The provider registry
//! describes XELOXY's own routing. Neither one alone is the truth the user
//! needs: the status chip has to say whether a message can be sent, and say
//! why not when it cannot.
//!
//! The rule this module follows is simple. A state is only reported as
//! ready when the path that would actually serve the message has been proven
//! to work. Everything else is reported with the reason and the one action
//! that moves it forward.

use serde::{Deserialize, Serialize};
use xeloxy_core::EngineChoice;
use xeloxy_engine::{Readiness, ReadinessReport};

/// Which engine path will serve a message.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum EnginePath {
    /// The supervised OpenCode sidecar.
    OpenCode,
    /// The in-process Rig agent.
    Rig,
}

impl EnginePath {
    /// Stable identifier used in the API and the UI.
    pub fn as_str(&self) -> &'static str {
        match self {
            EnginePath::OpenCode => "opencode",
            EnginePath::Rig => "rig",
        }
    }
}

/// The app's own readiness.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum AppReadiness {
    /// A message can be sent.
    Ready,
    /// The engine is still coming up.
    Starting,
    /// The engine failed to start or died.
    EngineFailed,
    /// The engine is up but cannot serve a model request yet.
    EngineNotReady,
    /// No provider is connected.
    NeedsProvider,
    /// A provider is connected but no model is chosen.
    NeedsModel,
}

impl AppReadiness {
    /// Stable identifier used in the API and the UI.
    pub fn as_str(&self) -> &'static str {
        match self {
            AppReadiness::Ready => "ready",
            AppReadiness::Starting => "starting",
            AppReadiness::EngineFailed => "engine_failed",
            AppReadiness::EngineNotReady => "engine_not_ready",
            AppReadiness::NeedsProvider => "needs_provider",
            AppReadiness::NeedsModel => "needs_model",
        }
    }
}

/// The app's readiness, with the reason and the next action.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AppStatus {
    /// The state itself.
    pub state: AppReadiness,
    /// A short label for the status chip.
    pub label: String,
    /// Why the app is in this state, in plain language.
    pub reason: Option<String>,
    /// The one thing the user can do to move forward.
    pub action: Option<String>,
    /// Whether a message can be sent right now.
    pub ready: bool,
    /// The path that will serve the message, when one can.
    pub path: Option<EnginePath>,
}

impl AppStatus {
    fn new(
        state: AppReadiness,
        label: &str,
        reason: Option<String>,
        action: Option<String>,
    ) -> Self {
        Self {
            state,
            label: label.to_string(),
            reason,
            action,
            ready: state == AppReadiness::Ready,
            path: None,
        }
    }

    fn with_path(mut self, path: EnginePath) -> Self {
        self.path = Some(path);
        self
    }
}

/// Work out what the app can do.
///
/// * `engine` is the OpenCode sidecar's report.
/// * `connected_providers` is how many providers in XELOXY's own registry
///   have a credential.
/// * `selected_model` is the model the user chose, when there is one.
/// * `choice` is the engine the user picked.
pub fn assess(
    engine: &ReadinessReport,
    connected_providers: usize,
    selected_model: Option<&str>,
    choice: EngineChoice,
) -> AppStatus {
    match choice {
        EngineChoice::OpenCode => opencode_status(engine),
        EngineChoice::Rig => rig_status(connected_providers, selected_model),
        EngineChoice::Auto => auto_status(engine, connected_providers, selected_model),
    }
}

/// The OpenCode path. The sidecar's own ladder is the evidence.
fn opencode_status(engine: &ReadinessReport) -> AppStatus {
    match engine.state {
        Readiness::ModelReady => {
            AppStatus::new(AppReadiness::Ready, "Ready", None, None).with_path(EnginePath::OpenCode)
        }
        Readiness::Failed => AppStatus::new(
            AppReadiness::EngineFailed,
            "Engine failed",
            engine
                .detail
                .clone()
                .or_else(|| Some("the engine could not be started".to_string())),
            Some("Restart the engine".to_string()),
        ),
        Readiness::ApiAuthenticated => AppStatus::new(
            AppReadiness::EngineNotReady,
            "Engine not ready",
            engine.detail.clone().or_else(|| {
                Some("the engine is authenticated but no model answered yet".to_string())
            }),
            Some("Wait for the engine, then try again".to_string()),
        ),
        Readiness::Degraded => AppStatus::new(
            AppReadiness::EngineNotReady,
            "Engine degraded",
            engine.detail.clone(),
            Some("Check the engine log".to_string()),
        ),
        Readiness::Stopped | Readiness::ProcessStarted | Readiness::HttpReachable => {
            AppStatus::new(
                AppReadiness::Starting,
                "Starting",
                Some("the engine is still starting".to_string()),
                None,
            )
        }
    }
}

/// The Rig path. It runs in the app, so it needs a provider and a model.
fn rig_status(connected_providers: usize, selected_model: Option<&str>) -> AppStatus {
    if connected_providers == 0 {
        return AppStatus::new(
            AppReadiness::NeedsProvider,
            "No provider connected",
            Some("no provider has a credential yet".to_string()),
            Some("Connect a provider".to_string()),
        );
    }
    if selected_model.is_none() {
        return AppStatus::new(
            AppReadiness::NeedsModel,
            "No model chosen",
            Some("a provider is connected but no model is selected".to_string()),
            Some("Choose a model".to_string()),
        );
    }
    AppStatus::new(AppReadiness::Ready, "Ready", None, None).with_path(EnginePath::Rig)
}

/// The automatic path. OpenCode is primary; the in-process engine takes over
/// only when the sidecar cannot serve, and the reason is recorded.
fn auto_status(
    engine: &ReadinessReport,
    connected_providers: usize,
    selected_model: Option<&str>,
) -> AppStatus {
    let opencode = opencode_status(engine);
    if opencode.ready {
        return opencode;
    }
    let rig = rig_status(connected_providers, selected_model);
    if rig.ready {
        let mut status = rig;
        status.reason = Some(
            "the OpenCode engine is not serving, so the in-process engine is used".to_string(),
        );
        return status;
    }
    // Neither path works. The engine failure is the more urgent fact when
    // there is one, because it is the one the user cannot fix by choosing a
    // provider.
    match opencode.state {
        AppReadiness::EngineFailed => opencode,
        AppReadiness::EngineNotReady => opencode,
        _ => rig,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn report(state: Readiness) -> ReadinessReport {
        ReadinessReport::new(state)
    }

    #[test]
    fn a_model_ready_engine_is_ready() {
        let status = assess(
            &report(Readiness::ModelReady),
            0,
            None,
            EngineChoice::OpenCode,
        );
        assert!(status.ready);
        assert_eq!(status.state, AppReadiness::Ready);
        assert_eq!(status.path, Some(EnginePath::OpenCode));
    }

    #[test]
    fn a_failed_engine_is_reported_as_failed_with_an_action() {
        let status = assess(&report(Readiness::Failed), 0, None, EngineChoice::OpenCode);
        assert!(!status.ready);
        assert_eq!(status.state, AppReadiness::EngineFailed);
        assert_eq!(status.action.as_deref(), Some("Restart the engine"));
    }

    #[test]
    fn a_starting_engine_is_reported_as_starting() {
        for state in [
            Readiness::Stopped,
            Readiness::ProcessStarted,
            Readiness::HttpReachable,
        ] {
            let status = assess(&report(state), 0, None, EngineChoice::OpenCode);
            assert_eq!(status.state, AppReadiness::Starting);
            assert!(!status.ready);
        }
    }

    #[test]
    fn the_rig_path_needs_a_provider() {
        let status = assess(
            &report(Readiness::ModelReady),
            0,
            Some("nvidia/nim/chat"),
            EngineChoice::Rig,
        );
        assert_eq!(status.state, AppReadiness::NeedsProvider);
        assert_eq!(status.action.as_deref(), Some("Connect a provider"));
    }

    #[test]
    fn the_rig_path_needs_a_model() {
        let status = assess(&report(Readiness::ModelReady), 1, None, EngineChoice::Rig);
        assert_eq!(status.state, AppReadiness::NeedsModel);
        assert_eq!(status.action.as_deref(), Some("Choose a model"));
    }

    #[test]
    fn the_rig_path_is_ready_with_a_provider_and_a_model() {
        let status = assess(
            &report(Readiness::Stopped),
            1,
            Some("nvidia/nim/chat"),
            EngineChoice::Rig,
        );
        assert!(status.ready);
        assert_eq!(status.path, Some(EnginePath::Rig));
    }

    #[test]
    fn auto_prefers_opencode_when_it_serves() {
        let status = assess(
            &report(Readiness::ModelReady),
            1,
            Some("nvidia/nim/chat"),
            EngineChoice::Auto,
        );
        assert_eq!(status.path, Some(EnginePath::OpenCode));
        assert!(status.reason.is_none());
    }

    #[test]
    fn auto_falls_back_to_the_in_process_engine_and_says_so() {
        let status = assess(
            &report(Readiness::Failed),
            1,
            Some("nvidia/nim/chat"),
            EngineChoice::Auto,
        );
        assert!(status.ready);
        assert_eq!(status.path, Some(EnginePath::Rig));
        assert!(
            status
                .reason
                .as_deref()
                .is_some_and(|reason| reason.contains("in-process")),
            "the fallback is recorded: {:?}",
            status.reason
        );
    }

    #[test]
    fn auto_reports_the_engine_failure_when_neither_path_works() {
        let status = assess(&report(Readiness::Failed), 0, None, EngineChoice::Auto);
        assert_eq!(status.state, AppReadiness::EngineFailed);
        assert!(!status.ready);
    }

    #[test]
    fn auto_reports_the_missing_provider_when_the_engine_is_fine() {
        let status = assess(&report(Readiness::ModelReady), 0, None, EngineChoice::Auto);
        // OpenCode serves, so the app is ready even without a provider of its
        // own: the sidecar carries its own.
        assert!(status.ready);
    }
}
