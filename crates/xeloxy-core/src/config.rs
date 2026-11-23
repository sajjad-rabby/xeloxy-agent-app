//! Runtime configuration for the whole platform.

use serde::{Deserialize, Serialize};

use crate::error::{Result, XeloxyError};
use crate::paths::XeloxyPaths;

/// How the router picks a model for a prompt.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum RoutingMode {
    /// Always use the model the user selected.
    Manual,
    /// Score every connected model and pick the best one.
    #[default]
    AutoRoute,
}

/// How the voice subsystem picks its brain and speech engines.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum VoiceMode {
    /// Pick the best connected voice stack automatically.
    #[default]
    AutoBest,
    /// Use the explicitly configured voice stack.
    Manual,
    /// Never touch the network for voice.
    OfflineOnly,
}

/// Which engine runs a task.
///
/// OpenCode stays the primary engine. `Rig` is an explicit, opt-in second
/// path, and `Auto` never switches a running task away from the engine that
/// started it.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum EngineChoice {
    /// Use the engine the task asks for, and OpenCode when the task is silent.
    #[default]
    Auto,
    /// Always use the supervised OpenCode server.
    /// The name is spelled the same way in the API, in the config file and in
    /// the telemetry. `open_code` is still read, so profiles written by an
    /// earlier build keep loading.
    #[serde(rename = "opencode", alias = "open_code")]
    OpenCode,
    /// Always use the in-process Rig agent.
    Rig,
}

impl EngineChoice {
    /// Stable identifier used in the API and the telemetry.
    pub fn as_str(&self) -> &'static str {
        match self {
            EngineChoice::Auto => "auto",
            EngineChoice::OpenCode => "opencode",
            EngineChoice::Rig => "rig",
        }
    }

    /// Parse an engine identifier.
    pub fn parse(value: &str) -> Option<Self> {
        Some(match value {
            "auto" => EngineChoice::Auto,
            "opencode" => EngineChoice::OpenCode,
            "rig" => EngineChoice::Rig,
            _ => return None,
        })
    }

    /// Whether the choice names one engine outright.
    pub fn is_explicit(&self) -> bool {
        !matches!(self, EngineChoice::Auto)
    }
}

/// How the app looks for a new engine version.
///
/// The default is `off`: the app never reaches out for an update unless the
/// person asks for it.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum EngineUpdateMode {
    /// Never look for an update.
    #[default]
    Off,
    /// Look for an update and say so, but never install one.
    Notify,
    /// Look for an update and install it when nothing is running.
    InstallWhenIdle,
}

impl EngineUpdateMode {
    /// Stable identifier used in the API and in the config file.
    pub fn as_str(&self) -> &'static str {
        match self {
            EngineUpdateMode::Off => "off",
            EngineUpdateMode::Notify => "notify",
            EngineUpdateMode::InstallWhenIdle => "install_when_idle",
        }
    }

    /// Parse an identifier.
    pub fn parse(value: &str) -> Option<Self> {
        Some(match value {
            "off" => EngineUpdateMode::Off,
            "notify" => EngineUpdateMode::Notify,
            "install_when_idle" => EngineUpdateMode::InstallWhenIdle,
            _ => return None,
        })
    }

    /// The label the interface reads.
    pub fn label(&self) -> &'static str {
        match self {
            EngineUpdateMode::Off => "Off",
            EngineUpdateMode::Notify => "Notify me",
            EngineUpdateMode::InstallWhenIdle => "Install when idle",
        }
    }

    /// Whether looking for an update may make a network request at all.
    pub fn may_check(&self) -> bool {
        !matches!(self, EngineUpdateMode::Off)
    }
}

/// Top level configuration file (`config/xeloxy.json`).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct AppConfig {
    /// Port the local UI/API server listens on.
    pub ui_port: u16,
    /// Port the supervised OpenCode server listens on.
    pub engine_port: u16,
    pub routing_mode: RoutingMode,
    pub voice_mode: VoiceMode,
    /// Preferred provider id for manual routing.
    pub preferred_provider: Option<String>,
    /// Preferred model id for manual routing.
    pub preferred_model: Option<String>,
    /// Preferred reasoning effort level, e.g. `high`.
    ///
    /// The levels belong to the model, so this is only used when the
    /// selected model accepts it.
    #[serde(default)]
    pub preferred_effort: Option<String>,
    /// Preferred TTS voice id for manual voice mode.
    pub preferred_voice: Option<String>,
    /// Preferred model id for the voice brain, in manual voice mode.
    ///
    /// The voice brain is the model that answers out loud. It is picked
    /// automatically when this is empty.
    #[serde(default)]
    pub preferred_voice_brain: Option<String>,
    /// Maximum VRAM the local model runtime may use, in megabytes.
    pub local_vram_budget_mb: u32,
    /// Maximum VRAM the avatar and HUD may use, in megabytes.
    pub avatar_vram_budget_mb: u32,
    /// Worker threads for CPU bound work.
    pub worker_threads: usize,
    /// Enable the OpenCode engine supervisor.
    pub engine_enabled: bool,
    /// Which engine runs a task.
    #[serde(default)]
    pub engine_choice: EngineChoice,
    /// How the app looks for a new engine version.
    ///
    /// `off` is the default and means the app never reaches for an update.
    #[serde(default)]
    pub engine_update_mode: EngineUpdateMode,
    /// The OpenCode V2 binary the program runs.
    ///
    /// An installed copy names the engine the installer shipped, so the
    /// program never picks up a different build from the machine's
    /// `PATH`. It is empty when the program should look for one itself.
    #[serde(default)]
    pub engine_binary: Option<String>,
    /// Enable the MCP hub.
    pub mcp_enabled: bool,
    /// Enable the memory engine.
    pub memory_enabled: bool,
    /// Enable the python runtime.
    pub python_enabled: bool,
}

impl Default for AppConfig {
    fn default() -> Self {
        Self {
            ui_port: 4173,
            engine_port: 4096,
            routing_mode: RoutingMode::default(),
            voice_mode: VoiceMode::default(),
            preferred_provider: None,
            preferred_model: None,
            preferred_effort: None,
            preferred_voice: None,
            preferred_voice_brain: None,
            local_vram_budget_mb: 4400,
            avatar_vram_budget_mb: 950,
            worker_threads: 4,
            engine_enabled: true,
            engine_choice: EngineChoice::default(),
            engine_update_mode: EngineUpdateMode::default(),
            engine_binary: None,
            mcp_enabled: true,
            memory_enabled: true,
            python_enabled: true,
        }
    }
}

impl AppConfig {
    pub fn load(paths: &XeloxyPaths) -> Result<Self> {
        let file = paths.config_file();
        if !file.exists() {
            let cfg = Self::default();
            cfg.save(paths)?;
            return Ok(cfg);
        }
        let raw = std::fs::read_to_string(&file).map_err(|e| XeloxyError::io(&file, e))?;
        let cfg: AppConfig = serde_json::from_str(&raw)?;
        Ok(cfg)
    }

    pub fn save(&self, paths: &XeloxyPaths) -> Result<()> {
        paths.ensure()?;
        let file = paths.config_file();
        let raw = serde_json::to_string_pretty(self)?;
        std::fs::write(&file, raw).map_err(|e| XeloxyError::io(&file, e))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_engine_choice_round_trips_through_strings() {
        for choice in [
            EngineChoice::Auto,
            EngineChoice::OpenCode,
            EngineChoice::Rig,
        ] {
            assert_eq!(EngineChoice::parse(choice.as_str()), Some(choice));
        }
        assert_eq!(EngineChoice::parse("nope"), None);
    }

    #[test]
    fn only_auto_is_implicit() {
        assert!(!EngineChoice::Auto.is_explicit());
        assert!(EngineChoice::OpenCode.is_explicit());
        assert!(EngineChoice::Rig.is_explicit());
    }

    #[test]
    fn a_config_without_an_engine_choice_still_loads() {
        let raw = r#"{
            "ui_port": 4173,
            "engine_port": 4096,
            "routing_mode": "auto_route",
            "voice_mode": "auto_best",
            "preferred_provider": null,
            "preferred_model": null,
            "preferred_voice": null,
            "local_vram_budget_mb": 4400,
            "avatar_vram_budget_mb": 950,
            "worker_threads": 4,
            "engine_enabled": true,
            "mcp_enabled": true,
            "memory_enabled": true,
            "python_enabled": true
        }"#;
        let config: AppConfig = serde_json::from_str(raw).expect("the config loads");
        assert_eq!(config.engine_choice, EngineChoice::Auto);
    }

    #[test]
    fn a_config_without_a_voice_brain_still_loads() {
        let raw = r#"{
            "ui_port": 4173,
            "engine_port": 4096,
            "routing_mode": "auto_route",
            "voice_mode": "auto_best",
            "preferred_provider": null,
            "preferred_model": null,
            "preferred_voice": null,
            "local_vram_budget_mb": 4400,
            "avatar_vram_budget_mb": 950,
            "worker_threads": 4,
            "engine_enabled": true,
            "mcp_enabled": true,
            "memory_enabled": true,
            "python_enabled": true
        }"#;
        let config: AppConfig = serde_json::from_str(raw).expect("the config loads");
        assert_eq!(config.preferred_voice_brain, None);
    }
}
