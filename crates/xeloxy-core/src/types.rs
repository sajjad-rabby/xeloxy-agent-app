//! Shared vocabulary for every XELOXY subsystem.
//!
//! Every crate in the workspace speaks in these types so the UI, the router,
//! the voice engine and the memory engine can be wired together without
//! adapters in between.

use serde::{Deserialize, Serialize};

/// How a submitted message should enter the active conversation.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Delivery {
    /// Run the message now.
    Send,
    /// Keep the message durably until the current run has finished.
    Queue,
    /// Add the message to an active OpenCode V2 session without waiting for
    /// the current turn to finish.
    Steer,
}

impl Default for Delivery {
    fn default() -> Self {
        Self::Send
    }
}

impl Delivery {
    /// Stable identifier used by the API and the durable queue.
    pub fn as_str(&self) -> &'static str {
        match self {
            Self::Send => "send",
            Self::Queue => "queue",
            Self::Steer => "steer",
        }
    }

    /// Parse a delivery name from the API.
    pub fn parse(value: &str) -> Option<Self> {
        match value.trim().to_ascii_lowercase().as_str() {
            "send" => Some(Self::Send),
            "queue" => Some(Self::Queue),
            "steer" => Some(Self::Steer),
            _ => None,
        }
    }
}

/// The work classification used by the router to pick a model.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum TaskClass {
    DeepCoding,
    FastToolCall,
    VoiceConversation,
    ArchitecturePlanning,
    VisionAnalysis,
    CreativeContent,
    BackgroundMemory,
    /// A plain request that needs nothing but an answer.
    ///
    /// This is what a prompt is when it asks for nothing in particular:
    /// a question, a greeting, an instruction with no tools in it. It is
    /// not a tool call, so it does not send the work to the engine that
    /// has the tools.
    Conversation,
}

impl TaskClass {
    pub const ALL: [TaskClass; 8] = [
        TaskClass::DeepCoding,
        TaskClass::FastToolCall,
        TaskClass::VoiceConversation,
        TaskClass::ArchitecturePlanning,
        TaskClass::VisionAnalysis,
        TaskClass::CreativeContent,
        TaskClass::BackgroundMemory,
        TaskClass::Conversation,
    ];

    pub fn as_str(&self) -> &'static str {
        match self {
            TaskClass::DeepCoding => "DeepCoding",
            TaskClass::FastToolCall => "FastToolCall",
            TaskClass::VoiceConversation => "VoiceConversation",
            TaskClass::ArchitecturePlanning => "ArchitecturePlanning",
            TaskClass::VisionAnalysis => "VisionAnalysis",
            TaskClass::CreativeContent => "CreativeContent",
            TaskClass::BackgroundMemory => "BackgroundMemory",
            TaskClass::Conversation => "Conversation",
        }
    }

    /// Human readable label used by the UI.
    pub fn label(&self) -> &'static str {
        match self {
            TaskClass::DeepCoding => "Deep Coding",
            TaskClass::FastToolCall => "Fast Tool Call",
            TaskClass::VoiceConversation => "Voice Conversation",
            TaskClass::ArchitecturePlanning => "Architecture Planning",
            TaskClass::VisionAnalysis => "Vision Analysis",
            TaskClass::CreativeContent => "Creative Content",
            TaskClass::BackgroundMemory => "Background Memory",
            TaskClass::Conversation => "Conversation",
        }
    }
}

/// Where a provider lives.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum ProviderKind {
    /// Hosted API operated by a vendor.
    Cloud,
    /// Runs on this machine (Ollama, LM Studio, Laya/LAI, local TTS).
    Local,
    /// Self hosted but reachable over the network.
    SelfHosted,
    /// Aggregator that fronts many vendors.
    Gateway,
}

/// Wire protocol used to talk to a provider.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum ApiStyle {
    OpenAiCompatible,
    Anthropic,
    Gemini,
    Ollama,
    NvidiaNim,
    MiniMax,
    Custom,
}

impl ApiStyle {
    /// Human readable name used in error messages.
    pub fn as_str(&self) -> &'static str {
        match self {
            ApiStyle::OpenAiCompatible => "openai-compatible",
            ApiStyle::Anthropic => "anthropic",
            ApiStyle::Gemini => "gemini",
            ApiStyle::Ollama => "ollama",
            ApiStyle::NvidiaNim => "nvidia-nim",
            ApiStyle::MiniMax => "minimax",
            ApiStyle::Custom => "custom",
        }
    }

    /// True when this API style can carry image input.
    ///
    /// The OpenAI-compatible family (including NVIDIA NIM, Ollama and
    /// MiniMax) uses `image_url` parts, Anthropic uses `image` blocks and
    /// Gemini uses `inline_data` parts.
    pub fn supports_image_parts(&self) -> bool {
        !matches!(self, ApiStyle::Custom)
    }
}

/// One image handed to a vision model.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ImagePart {
    /// MIME type, for example `image/png`.
    pub mime_type: String,
    /// Base64 encoded image bytes, without a data URI prefix.
    pub base64: String,
}

impl ImagePart {
    pub fn new(mime_type: impl Into<String>, base64: impl Into<String>) -> Self {
        Self {
            mime_type: mime_type.into(),
            base64: base64.into(),
        }
    }

    /// The image as a `data:` URI, the form OpenAI-compatible APIs expect.
    pub fn data_uri(&self) -> String {
        format!("data:{};base64,{}", self.mime_type, self.base64)
    }
}

/// Cost band of a model, used as a weight in the routing score.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum CostTier {
    Free,
    Low,
    Medium,
    High,
}

impl CostTier {
    /// Multiplier applied to the routing score. Free is cheapest.
    pub fn weight(&self) -> f64 {
        match self {
            CostTier::Free => 0.5,
            CostTier::Low => 1.0,
            CostTier::Medium => 2.0,
            CostTier::High => 4.0,
        }
    }

    pub fn as_str(&self) -> &'static str {
        match self {
            CostTier::Free => "free",
            CostTier::Low => "low",
            CostTier::Medium => "medium",
            CostTier::High => "high",
        }
    }
}

/// Live health of a provider endpoint.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum HealthState {
    Unknown,
    Healthy,
    Degraded,
    RateLimited,
    Unauthorized,
    Unhealthy,
}

impl HealthState {
    /// Reliability factor used by the routing score.
    pub fn reliability(&self) -> f64 {
        match self {
            HealthState::Healthy => 1.0,
            HealthState::Degraded => 0.6,
            HealthState::RateLimited => 0.25,
            HealthState::Unknown => 0.5,
            HealthState::Unauthorized => 0.05,
            HealthState::Unhealthy => 0.05,
        }
    }

    pub fn as_str(&self) -> &'static str {
        match self {
            HealthState::Unknown => "unknown",
            HealthState::Healthy => "healthy",
            HealthState::Degraded => "degraded",
            HealthState::RateLimited => "rate_limited",
            HealthState::Unauthorized => "unauthorized",
            HealthState::Unhealthy => "unhealthy",
        }
    }
}

/// GPU backend selected by the hardware abstraction layer.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum GpuBackend {
    Vulkan,
    DirectX12,
    Cuda,
    Cpu,
}

impl GpuBackend {
    pub fn as_str(&self) -> &'static str {
        match self {
            GpuBackend::Vulkan => "vulkan",
            GpuBackend::DirectX12 => "dx12",
            GpuBackend::Cuda => "cuda",
            GpuBackend::Cpu => "cpu",
        }
    }
}

/// A provider entry in the default catalog.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ProviderDefinition {
    /// Stable slug, e.g. `nvidia-nim`.
    pub id: String,
    /// Display name shown in the provider directory.
    pub name: String,
    pub kind: ProviderKind,
    /// Base URL for the OpenAI-compatible surface.
    pub base_url: String,
    /// Environment variable that holds the API key, when the provider uses one.
    pub env_key: Option<String>,
    pub api_style: ApiStyle,
    pub docs_url: Option<String>,
    /// Lower number = higher priority in the directory.
    pub priority: u8,
    pub tags: Vec<String>,
    pub supports_vision: bool,
    pub supports_tools: bool,
    pub supports_streaming: bool,
    /// True when the endpoint runs on this machine.
    pub local: bool,
    /// True when the provider can serve a conversational voice brain.
    pub voice_capable: bool,
}

impl ProviderDefinition {
    pub fn is_local(&self) -> bool {
        self.local || self.kind == ProviderKind::Local
    }
}

/// A model exposed by a provider.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ModelDefinition {
    /// Fully qualified id: `<provider_id>/<model>`.
    pub id: String,
    pub provider_id: String,
    /// Bare model name sent to the API.
    pub model: String,
    pub display_name: String,
    pub context_window: u32,
    pub cost_tier: CostTier,
    /// Expected time to first token in milliseconds.
    pub ttft_ms: u32,
    /// Task classes this model is a good fit for.
    pub capabilities: Vec<TaskClass>,
    /// The reasoning effort levels this model accepts, e.g.
    /// `["low", "medium", "high"]`.
    ///
    /// Empty when the model has no effort control. The levels come from the
    /// provider, so the vocabulary is the provider's own.
    #[serde(default)]
    pub effort_levels: Vec<String>,
    pub voice_capable: bool,
    pub tts_capable: bool,
    pub stt_capable: bool,
    pub local: bool,
}

impl ModelDefinition {
    pub fn supports(&self, task: TaskClass) -> bool {
        self.capabilities.contains(&task)
    }

    /// True when the model accepts a reasoning effort level.
    pub fn supports_effort(&self) -> bool {
        !self.effort_levels.is_empty()
    }

    /// True when the model accepts the given effort level.
    pub fn accepts_effort(&self, effort: &str) -> bool {
        self.effort_levels.iter().any(|level| level == effort)
    }

    /// The provider and model id the API serves this model under.
    ///
    /// XELOXY's own provider id is not always the id the API and the
    /// OpenCode sidecar know the provider by: NVIDIA NIM is `nvidia-nim`
    /// inside XELOXY and `nvidia` at the API. The registry keeps the
    /// provider-qualified string in `model`, so the prefix is read back
    /// from there.
    pub fn api_model(&self) -> (String, String) {
        let provider = api_provider_id(&self.provider_id);
        let model = match self.model.strip_prefix(&format!("{provider}/")) {
            Some(rest) => rest.to_string(),
            None => self.model.clone(),
        };
        (provider.to_string(), model)
    }
}

/// The provider id the API and the OpenCode sidecar know a provider by.
///
/// It is the same as XELOXY's own id for every provider except NVIDIA NIM,
/// which the API serves under `nvidia`.
pub fn api_provider_id(provider_id: &str) -> &str {
    match provider_id {
        "nvidia-nim" => "nvidia",
        other => other,
    }
}

/// Result of a provider health probe.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct HealthReport {
    pub provider_id: String,
    pub state: HealthState,
    pub latency_ms: Option<u32>,
    pub checked_at_ms: u64,
    pub detail: Option<String>,
}

/// A selectable voice (TTS or STT engine).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct VoiceProfile {
    pub id: String,
    pub provider_id: String,
    /// Engine family, e.g. `nvidia-magpie`, `minimax-t2a`, `kokoro`.
    pub engine: String,
    pub display_name: String,
    pub language: String,
    pub gender: Option<String>,
    /// 0..=100 quality estimate.
    pub quality: u8,
    /// Expected latency to first audio chunk in milliseconds.
    pub latency_ms: u32,
    pub local: bool,
    pub available: bool,
}

/// The auto-selected voice stack.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct VoiceSelection {
    pub brain: Option<ModelDefinition>,
    pub tts: Option<VoiceProfile>,
    pub stt: Option<VoiceProfile>,
    /// Why this combination was chosen.
    pub rationale: String,
}

/// The outcome of routing one prompt to one model.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct RouteDecision {
    pub task: TaskClass,
    pub model: ModelDefinition,
    pub score: f64,
    /// Ranked fallbacks as `(model_id, score)`.
    pub alternatives: Vec<(String, f64)>,
    pub rationale: String,
}

/// A connected provider: catalog definition plus runtime state.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ConnectedProvider {
    pub definition: ProviderDefinition,
    pub connected: bool,
    /// True when the key was found in the environment.
    pub key_from_env: bool,
    /// Masked key for display, e.g. `nvapi-…9f2a`.
    pub masked_key: Option<String>,
    pub health: HealthReport,
}

/// A single chat turn exchanged with a provider.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ChatMessage {
    pub role: String,
    pub content: String,
}

impl ChatMessage {
    pub fn system(content: impl Into<String>) -> Self {
        Self {
            role: "system".into(),
            content: content.into(),
        }
    }
    pub fn user(content: impl Into<String>) -> Self {
        Self {
            role: "user".into(),
            content: content.into(),
        }
    }
    pub fn assistant(content: impl Into<String>) -> Self {
        Self {
            role: "assistant".into(),
            content: content.into(),
        }
    }
}

/// A chunk of synthesised speech.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct AudioChunk {
    /// Base64 encoded PCM bytes.
    pub pcm_base64: String,
    pub sample_rate: u32,
    pub channels: u16,
    pub is_final: bool,
}

/// A viseme the avatar can render.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum Viseme {
    Rest,
    Open,
    Wide,
    Round,
    Narrow,
    Closed,
}

/// Frame of lip-sync data derived from the audio stream.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct VisemeFrame {
    pub viseme: Viseme,
    /// 0..=1 mouth openness.
    pub openness: f32,
    /// 0..=1 overall energy.
    pub energy: f32,
    /// Normalised spectrum, 0..=1 per bin.
    pub spectrum: Vec<f32>,
}

#[cfg(test)]
mod tests {
    use super::*;

    fn definition(provider_id: &str, model: &str) -> ModelDefinition {
        ModelDefinition {
            id: format!("{provider_id}/{model}"),
            provider_id: provider_id.to_string(),
            model: model.to_string(),
            display_name: model.to_string(),
            context_window: 1_000,
            cost_tier: CostTier::Low,
            ttft_ms: 100,
            capabilities: Vec::new(),
            effort_levels: Vec::new(),
            voice_capable: false,
            tts_capable: false,
            stt_capable: false,
            local: false,
        }
    }

    #[test]
    fn a_provider_qualified_model_keeps_its_own_provider() {
        let model = definition("nvidia-nim", "nvidia/nemotron-3.5-lightning-30b-a3b");
        assert_eq!(
            model.api_model(),
            (
                "nvidia".to_string(),
                "nemotron-3.5-lightning-30b-a3b".to_string()
            )
        );
    }

    #[test]
    fn a_bare_model_falls_back_to_the_xeloxy_provider() {
        let model = definition("minimax", "MiniMax-M2");
        assert_eq!(
            model.api_model(),
            ("minimax".to_string(), "MiniMax-M2".to_string())
        );
    }

    #[test]
    fn a_namespaced_model_id_is_left_alone() {
        let model = definition("together", "meta-llama/Llama-3.3-70B-Instruct-Turbo");
        assert_eq!(
            model.api_model(),
            (
                "together".to_string(),
                "meta-llama/Llama-3.3-70B-Instruct-Turbo".to_string()
            )
        );
    }

    #[test]
    fn a_provider_that_matches_its_own_prefix_is_stripped() {
        let model = definition("openrouter", "openrouter/auto");
        assert_eq!(
            model.api_model(),
            ("openrouter".to_string(), "auto".to_string())
        );
    }
}
