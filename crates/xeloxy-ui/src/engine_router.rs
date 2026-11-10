//! Which engine runs a task.
//!
//! The choice is made once, before the task starts, and it is recorded with
//! the run. A fallback is never silent: the reason is stored with the run
//! and shown in the task telemetry, so the user can always see which engine
//! answered.
//!
//! The rules come from the directive:
//!
//! * the OpenCode adapter is the primary engine;
//! * the Rig adapter is used where it genuinely adds value;
//! * the orchestrator selects by capability and policy;
//! * no silent fallbacks.

use serde::{Deserialize, Serialize};
use xeloxy_core::EngineChoice;
use xeloxy_engine::Readiness;

use crate::readiness::EnginePath;

/// The engine that will run a task, and why.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct EngineSelection {
    /// The engine that will run.
    pub engine: EnginePath,
    /// The engine that was preferred.
    pub preferred: EnginePath,
    /// Why this engine was chosen, in plain language.
    pub reason: String,
    /// Whether the choice moved away from the preferred engine.
    ///
    /// A fallback is always visible: it is stored with the run and shown in
    /// the telemetry.
    pub fallback: bool,
}

/// Choose the engine for a task.
///
/// * `choice` is what the user picked.
/// * `engine_state` is the OpenCode sidecar's readiness.
/// * `rig_ready` says whether the in-process engine can serve: a provider is
///   connected and a model is chosen.
pub fn select(choice: EngineChoice, engine_state: Readiness, rig_ready: bool) -> EngineSelection {
    match choice {
        EngineChoice::OpenCode => EngineSelection {
            engine: EnginePath::OpenCode,
            preferred: EnginePath::OpenCode,
            reason: "the OpenCode engine was chosen".to_string(),
            fallback: false,
        },
        EngineChoice::Rig => EngineSelection {
            engine: EnginePath::Rig,
            preferred: EnginePath::Rig,
            reason: "the in-process engine was chosen".to_string(),
            fallback: false,
        },
        EngineChoice::Auto => {
            if engine_state == Readiness::ModelReady {
                return EngineSelection {
                    engine: EnginePath::OpenCode,
                    preferred: EnginePath::OpenCode,
                    reason: "the OpenCode engine is ready".to_string(),
                    fallback: false,
                };
            }
            if rig_ready {
                return EngineSelection {
                    engine: EnginePath::Rig,
                    preferred: EnginePath::OpenCode,
                    reason: format!(
                        "the OpenCode engine is not serving ({}), so the in-process engine is used",
                        engine_state.as_str()
                    ),
                    fallback: true,
                };
            }
            // Neither path can serve. The primary engine is named, so the
            // error the user sees is about the engine they expect.
            EngineSelection {
                engine: EnginePath::OpenCode,
                preferred: EnginePath::OpenCode,
                reason: format!(
                    "the OpenCode engine is not serving ({}), and the in-process engine has no provider",
                    engine_state.as_str()
                ),
                fallback: false,
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_explicit_choice_is_never_moved() {
        let selection = select(EngineChoice::OpenCode, Readiness::Failed, true);
        assert_eq!(selection.engine, EnginePath::OpenCode);
        assert!(!selection.fallback);

        let selection = select(EngineChoice::Rig, Readiness::ModelReady, false);
        assert_eq!(selection.engine, EnginePath::Rig);
        assert!(!selection.fallback);
    }

    #[test]
    fn auto_uses_opencode_when_it_is_ready() {
        let selection = select(EngineChoice::Auto, Readiness::ModelReady, true);
        assert_eq!(selection.engine, EnginePath::OpenCode);
        assert_eq!(selection.preferred, EnginePath::OpenCode);
        assert!(!selection.fallback);
    }

    #[test]
    fn auto_falls_back_to_the_in_process_engine_and_records_it() {
        let selection = select(EngineChoice::Auto, Readiness::Failed, true);
        assert_eq!(selection.engine, EnginePath::Rig);
        assert_eq!(selection.preferred, EnginePath::OpenCode);
        assert!(selection.fallback);
        assert!(
            selection.reason.contains("not serving"),
            "got {:?}",
            selection.reason
        );
    }

    #[test]
    fn auto_names_the_primary_engine_when_neither_path_can_serve() {
        let selection = select(EngineChoice::Auto, Readiness::Failed, false);
        assert_eq!(selection.engine, EnginePath::OpenCode);
        assert!(!selection.fallback);
        assert!(
            selection.reason.contains("no provider"),
            "got {:?}",
            selection.reason
        );
    }
}
