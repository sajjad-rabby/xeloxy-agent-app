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
use xeloxy_core::{EngineChoice, TaskClass};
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
    select_for_task(
        choice,
        engine_state,
        rig_ready,
        TaskClass::BackgroundMemory,
        false,
    )
}

/// Choose the engine for a task, by what the task needs.
///
/// Auto is not a coin toss and it is not "OpenCode unless it is broken". It
/// asks what the task needs and picks the engine that can serve it:
///
/// * a task that needs the agent's tools (files, the shell, MCP servers)
///   needs an engine that has them. Both do now, so the OpenCode engine is
///   preferred and the in-process engine serves the task when the sidecar
///   is not serving;
/// * a task with an effort level needs the in-process engine, because that
///   is the engine that applies the effort level;
/// * anything else goes to the OpenCode engine when it is ready.
///
/// The task class comes from the router's classifier, which is the decision
/// the app already makes about the task. The wider decision engine that
/// scores engines against a task is not built yet; this is the part of it
/// that is real.
pub fn select_for_task(
    choice: EngineChoice,
    engine_state: Readiness,
    rig_ready: bool,
    task: TaskClass,
    effort_requested: bool,
) -> EngineSelection {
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
            // A task that needs tools cannot be served by an engine that has
            // none. Both engines have them, so the primary one is preferred
            // and the other one serves the task when the primary is down.
            if task_needs_tools(task) {
                if engine_state == Readiness::ModelReady {
                    return EngineSelection {
                        engine: EnginePath::OpenCode,
                        preferred: EnginePath::OpenCode,
                        reason:
                            "the task needs the agent's tools, and the OpenCode engine is ready"
                                .to_string(),
                        fallback: false,
                    };
                }
                if rig_ready {
                    return EngineSelection {
                        engine: EnginePath::Rig,
                        preferred: EnginePath::OpenCode,
                        reason: format!(
                            "the task needs the agent's tools; the OpenCode engine is not serving ({}), so the in-process engine is used",
                            engine_state.as_str()
                        ),
                        fallback: true,
                    };
                }
                return EngineSelection {
                    engine: EnginePath::OpenCode,
                    preferred: EnginePath::OpenCode,
                    reason: format!(
                        "the task needs the agent's tools; the OpenCode engine is not serving ({}), and the in-process engine has no provider",
                        engine_state.as_str()
                    ),
                    fallback: false,
                };
            }

            // The effort level is applied by the in-process engine only.
            if effort_requested && rig_ready {
                return EngineSelection {
                    engine: EnginePath::Rig,
                    preferred: EnginePath::Rig,
                    reason: "the effort level is applied by the in-process engine".to_string(),
                    fallback: false,
                };
            }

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

/// Whether the task needs the agent's tools.
///
/// Both engines carry tools now, so this does not decide the engine on its
/// own. It says the task is one the person expects the app to carry out on
/// this machine, which is why the OpenCode engine is preferred for it and
/// why the in-process engine is allowed to serve it when the sidecar is
/// down.
pub fn task_needs_tools(task: TaskClass) -> bool {
    matches!(
        task,
        TaskClass::DeepCoding
            | TaskClass::FastToolCall
            | TaskClass::ArchitecturePlanning
            | TaskClass::VisionAnalysis
    )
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

    #[test]
    fn a_task_that_needs_tools_goes_to_the_opencode_engine() {
        let selection = select_for_task(
            EngineChoice::Auto,
            Readiness::ModelReady,
            true,
            TaskClass::DeepCoding,
            false,
        );
        assert_eq!(selection.engine, EnginePath::OpenCode);
        assert!(!selection.fallback);
        assert!(
            selection.reason.contains("tools"),
            "got {:?}",
            selection.reason
        );
    }

    #[test]
    fn a_task_that_needs_tools_falls_back_to_the_in_process_engine() {
        let selection = select_for_task(
            EngineChoice::Auto,
            Readiness::Failed,
            true,
            TaskClass::FastToolCall,
            false,
        );
        assert_eq!(selection.engine, EnginePath::Rig);
        assert_eq!(selection.preferred, EnginePath::OpenCode);
        assert!(selection.fallback);
        assert!(
            selection.reason.contains("tools"),
            "got {:?}",
            selection.reason
        );
        assert!(
            selection.reason.contains("not serving"),
            "got {:?}",
            selection.reason
        );
    }

    #[test]
    fn a_task_that_needs_tools_names_the_primary_engine_when_nothing_can_serve_it() {
        let selection = select_for_task(
            EngineChoice::Auto,
            Readiness::Failed,
            false,
            TaskClass::FastToolCall,
            false,
        );
        assert_eq!(selection.engine, EnginePath::OpenCode);
        assert!(!selection.fallback);
        assert!(
            selection.reason.contains("no provider"),
            "got {:?}",
            selection.reason
        );
    }

    #[test]
    fn an_effort_level_goes_to_the_engine_that_applies_it() {
        let selection = select_for_task(
            EngineChoice::Auto,
            Readiness::ModelReady,
            true,
            TaskClass::BackgroundMemory,
            true,
        );
        assert_eq!(selection.engine, EnginePath::Rig);
        assert!(!selection.fallback);
        assert!(
            selection.reason.contains("effort"),
            "got {:?}",
            selection.reason
        );
    }

    #[test]
    fn an_effort_level_without_a_ready_in_process_engine_goes_to_opencode() {
        let selection = select_for_task(
            EngineChoice::Auto,
            Readiness::ModelReady,
            false,
            TaskClass::BackgroundMemory,
            true,
        );
        assert_eq!(selection.engine, EnginePath::OpenCode);
    }

    #[test]
    fn a_plain_task_still_prefers_the_opencode_engine() {
        let selection = select_for_task(
            EngineChoice::Auto,
            Readiness::ModelReady,
            true,
            TaskClass::CreativeContent,
            false,
        );
        assert_eq!(selection.engine, EnginePath::OpenCode);
        assert!(!selection.fallback);
    }

    #[test]
    fn the_task_classes_that_need_tools_are_the_ones_that_use_them() {
        assert!(task_needs_tools(TaskClass::DeepCoding));
        assert!(task_needs_tools(TaskClass::FastToolCall));
        assert!(task_needs_tools(TaskClass::ArchitecturePlanning));
        assert!(task_needs_tools(TaskClass::VisionAnalysis));
        assert!(!task_needs_tools(TaskClass::VoiceConversation));
        assert!(!task_needs_tools(TaskClass::CreativeContent));
        assert!(!task_needs_tools(TaskClass::BackgroundMemory));
    }
}
