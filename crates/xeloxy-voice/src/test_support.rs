//! Test only helpers: a synthetic [`ProviderRegistry`] and voice fixtures.
//!
//! Kept in one place so the registry construction API is adapted in a single
//! spot if the router crate's surface differs.

#![cfg(test)]

use xeloxy_core::{
    ApiStyle, CostTier, ModelDefinition, ProviderDefinition, ProviderKind, TaskClass, VoiceProfile,
};
use xeloxy_router::ProviderRegistry;

/// A connected provider definition with the given id.
fn provider_def(id: &str) -> ProviderDefinition {
    ProviderDefinition {
        id: id.to_string(),
        name: id.to_string(),
        kind: ProviderKind::Cloud,
        base_url: format!("https://api.{id}.example.com"),
        env_key: None,
        api_style: ApiStyle::OpenAiCompatible,
        docs_url: None,
        priority: 10,
        tags: Vec::new(),
        supports_vision: false,
        supports_tools: true,
        supports_streaming: true,
        local: false,
        voice_capable: true,
    }
}

fn model(id: &str, provider_id: &str, ttft_ms: u32, cost: CostTier) -> ModelDefinition {
    ModelDefinition {
        id: id.to_string(),
        provider_id: provider_id.to_string(),
        model: id.split('/').next_back().unwrap_or(id).to_string(),
        display_name: format!("{} brain", id.split('/').next_back().unwrap_or(id)),
        context_window: 128_000,
        cost_tier: cost,
        ttft_ms,
        capabilities: vec![TaskClass::VoiceConversation, TaskClass::FastToolCall],
        effort_levels: Vec::new(),
        voice_capable: true,
        tts_capable: false,
        stt_capable: false,
        local: false,
    }
}

/// Build the synthetic registry used by the ranking and brain tests.
///
/// * `fastbrain` (connected) hosts a 120 ms voice capable model.
/// * `slowbrain` (connected) hosts a 500 ms voice capable model.
/// * `ghost` (disconnected) hosts a 10 ms voice capable model that must
///   never be selected.
pub(crate) fn synthetic_registry() -> ProviderRegistry {
    let mut registry = ProviderRegistry::new();
    registry.register_provider(provider_def("fastbrain"));
    registry.register_provider(provider_def("slowbrain"));
    registry.register_provider(provider_def("ghost"));
    registry.set_connected("fastbrain", true);
    registry.set_connected("slowbrain", true);
    registry.set_connected("ghost", false);
    registry.register_model(model(
        "fastbrain/flash-3.1",
        "fastbrain",
        120,
        CostTier::Low,
    ));
    registry.register_model(model("slowbrain/thinker", "slowbrain", 500, CostTier::Low));
    registry.register_model(model("ghost/ultra", "ghost", 10, CostTier::Free));
    registry
}

/// Build a synthetic [`VoiceProfile`] for ranking tests. The engine is
/// derived from the id so `whisper`/`stt` ids become STT voices.
pub(crate) fn test_voice(
    id: &str,
    available: bool,
    local: bool,
    latency_ms: u32,
    quality: u8,
) -> VoiceProfile {
    let engine = if id.contains("whisper") || id.contains("stt") {
        "whisper-large-v3-turbo"
    } else {
        "openai-tts"
    };
    VoiceProfile {
        id: id.to_string(),
        provider_id: if local { "local" } else { "cloud" }.to_string(),
        engine: engine.to_string(),
        display_name: id.to_string(),
        language: "en-US".to_string(),
        gender: None,
        quality,
        latency_ms,
        local,
        available,
    }
}
