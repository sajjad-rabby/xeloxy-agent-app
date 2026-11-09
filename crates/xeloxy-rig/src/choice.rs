//! Which engine runs a task.
//!
//! OpenCode is the primary engine and stays the default. A task may name
//! another engine outright, and the choice is recorded in the telemetry so a
//! run is never silently moved between engines.

use xeloxy_core::EngineChoice;

/// The engine that will actually run a task.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ResolvedEngine {
    /// The supervised OpenCode server.
    OpenCode,
    /// The in-process Rig agent.
    Rig,
}

impl ResolvedEngine {
    /// Stable identifier used in the telemetry and the audit log.
    pub fn as_str(&self) -> &'static str {
        match self {
            ResolvedEngine::OpenCode => "opencode",
            ResolvedEngine::Rig => "rig",
        }
    }
}

/// Resolve the configured choice and the task's own preference into the engine
/// that runs.
///
/// A task that names an engine wins over the configuration. Otherwise the
/// configuration decides, and `Auto` means OpenCode. The result is never
/// guessed from a failure: an engine that cannot start is reported, not
/// swapped for the other one.
pub fn resolve(configured: EngineChoice, task_preference: Option<EngineChoice>) -> ResolvedEngine {
    let choice = match task_preference {
        Some(preference) if preference.is_explicit() => preference,
        _ => configured,
    };
    match choice {
        EngineChoice::Rig => ResolvedEngine::Rig,
        EngineChoice::OpenCode | EngineChoice::Auto => ResolvedEngine::OpenCode,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn auto_keeps_opencode_primary() {
        assert_eq!(resolve(EngineChoice::Auto, None), ResolvedEngine::OpenCode);
    }

    #[test]
    fn an_explicit_task_preference_wins() {
        assert_eq!(
            resolve(EngineChoice::OpenCode, Some(EngineChoice::Rig)),
            ResolvedEngine::Rig
        );
        assert_eq!(
            resolve(EngineChoice::Rig, Some(EngineChoice::OpenCode)),
            ResolvedEngine::OpenCode
        );
    }

    #[test]
    fn an_auto_task_preference_does_not_override_the_configuration() {
        assert_eq!(
            resolve(EngineChoice::Rig, Some(EngineChoice::Auto)),
            ResolvedEngine::Rig
        );
    }
}
