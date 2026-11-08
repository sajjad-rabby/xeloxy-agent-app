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
    /// Maximum VRAM the local model runtime may use, in megabytes.
    pub local_vram_budget_mb: u32,
    /// Maximum VRAM the avatar and HUD may use, in megabytes.
    pub avatar_vram_budget_mb: u32,
    /// Worker threads for CPU bound work.
    pub worker_threads: usize,
    /// Enable the OpenCode engine supervisor.
    pub engine_enabled: bool,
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
            local_vram_budget_mb: 4400,
            avatar_vram_budget_mb: 950,
            worker_threads: 4,
            engine_enabled: true,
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
