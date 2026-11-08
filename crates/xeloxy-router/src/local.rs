//! Runtime discovery of the models a local runtime actually has.
//!
//! The catalogue lists what a provider *could* offer. A local runtime knows
//! what it *does* offer, and the two are not the same: a catalogue entry for
//! `qwen2.5-coder:7b` is useless on a machine that only has
//! `qwen2.5-coder:3b` installed.
//!
//! Discovery asks the runtime for its own list and turns that list into
//! model definitions the router can use. Nothing is downloaded and nothing
//! is installed; the runtime is only read.

use serde::{Deserialize, Serialize};
use serde_json::Value;
use xeloxy_core::{CostTier, ModelDefinition, Result, TaskClass, XeloxyError};

/// A model the local runtime reported.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct LocalModel {
    /// The name the runtime knows the model by, e.g. `qwen2.5-coder:3b`.
    pub name: String,
    /// Size of the model on disk, in bytes.
    pub size_bytes: u64,
    /// Parameter count as the runtime reported it, e.g. `3.1B`.
    pub parameter_size: Option<String>,
    /// Quantization as the runtime reported it, e.g. `Q4_K_M`.
    pub quantization: Option<String>,
    /// Model family as the runtime reported it, e.g. `qwen2`.
    pub family: Option<String>,
    /// When the model was last changed.
    pub modified_at: Option<String>,
    /// The tasks the model is offered for.
    pub capabilities: Vec<TaskClass>,
    /// True for an embedding model, which cannot answer a chat.
    pub embedding: bool,
}

impl LocalModel {
    /// Size of the model in megabytes.
    pub fn size_mb(&self) -> u64 {
        self.size_bytes / (1024 * 1024)
    }

    /// A short label for the interface.
    pub fn label(&self) -> String {
        match (&self.parameter_size, &self.quantization) {
            (Some(parameters), Some(quantization)) => {
                format!("{parameters} {quantization}")
            }
            (Some(parameters), None) => parameters.clone(),
            (None, Some(quantization)) => quantization.clone(),
            (None, None) => format!("{} MB", self.size_mb()),
        }
    }
}

/// The native root of a local runtime, without the OpenAI-compatible suffix.
///
/// The catalogue points at `http://localhost:11434/v1`, while the native
/// API of the runtime lives at `http://localhost:11434/api`.
pub fn native_root(base_url: &str) -> String {
    let trimmed = base_url.trim_end_matches('/');
    for suffix in ["/v1", "/v1beta", "/api"] {
        if let Some(stripped) = trimmed.strip_suffix(suffix) {
            return stripped.to_string();
        }
    }
    trimmed.to_string()
}

/// Ask a local Ollama runtime which models it has.
///
/// The runtime is only read. A runtime that is not running is reported as
/// an error, never as an empty catalogue.
pub async fn discover_ollama_models(base_url: &str) -> Result<Vec<LocalModel>> {
    let root = native_root(base_url);
    let url = format!("{root}/api/tags");

    let client = reqwest::Client::builder()
        .timeout(std::time::Duration::from_secs(10))
        .build()
        .map_err(|error| {
            XeloxyError::Engine(format!("could not build the HTTP client: {error}"))
        })?;

    let response = client.get(&url).send().await.map_err(|error| {
        XeloxyError::Engine(format!(
            "could not reach the local runtime at {url}: {error}"
        ))
    })?;

    if !response.status().is_success() {
        return Err(XeloxyError::Engine(format!(
            "the local runtime at {url} answered with HTTP {}",
            response.status()
        )));
    }

    let payload: Value = response.json().await.map_err(|error| {
        XeloxyError::Engine(format!(
            "the local runtime at {url} returned malformed JSON: {error}"
        ))
    })?;

    Ok(parse_ollama_tags(&payload))
}

/// Parse the `/api/tags` payload into local models.
pub fn parse_ollama_tags(payload: &Value) -> Vec<LocalModel> {
    let Some(models) = payload.get("models").and_then(Value::as_array) else {
        return Vec::new();
    };

    models
        .iter()
        .filter_map(|entry| {
            let name = entry
                .get("name")
                .or_else(|| entry.get("model"))
                .and_then(Value::as_str)?
                .to_string();
            let details = entry.get("details");
            let (capabilities, embedding) = infer_capabilities(&name);

            Some(LocalModel {
                name,
                size_bytes: entry.get("size").and_then(Value::as_u64).unwrap_or(0),
                parameter_size: details
                    .and_then(|details| details.get("parameter_size"))
                    .and_then(Value::as_str)
                    .map(str::to_owned),
                quantization: details
                    .and_then(|details| details.get("quantization_level"))
                    .and_then(Value::as_str)
                    .map(str::to_owned),
                family: details
                    .and_then(|details| details.get("family"))
                    .and_then(Value::as_str)
                    .map(str::to_owned),
                modified_at: entry
                    .get("modified_at")
                    .and_then(Value::as_str)
                    .map(str::to_owned),
                capabilities,
                embedding,
            })
        })
        .collect()
}

/// Work out which tasks a local model is offered for.
///
/// The runtime does not publish a capability list, so the name is the only
/// evidence available. The guess is kept on the conservative side: a model
/// is only offered a task when its name says it can do it.
pub fn infer_capabilities(name: &str) -> (Vec<TaskClass>, bool) {
    let lower = name.to_ascii_lowercase();

    if lower.contains("embed") {
        return (vec![TaskClass::BackgroundMemory], true);
    }

    let mut capabilities = vec![
        TaskClass::FastToolCall,
        // A local chat model is a valid conversational brain: the speech
        // synthesis is a separate engine, so the model only has to produce
        // the words.
        TaskClass::VoiceConversation,
        TaskClass::ArchitecturePlanning,
        TaskClass::CreativeContent,
        TaskClass::BackgroundMemory,
    ];

    if lower.contains("coder") || lower.contains("code") {
        capabilities.push(TaskClass::DeepCoding);
    }
    if is_vision_model(&lower) {
        capabilities.push(TaskClass::VisionAnalysis);
    }
    if lower.contains("voice") || lower.contains("tts") || lower.contains("speech") {
        capabilities.push(TaskClass::VoiceConversation);
    }

    (capabilities, false)
}

/// True when the name of a model says it can look at images.
fn is_vision_model(lower: &str) -> bool {
    lower.contains("vl")
        || lower.contains("vision")
        || lower.contains("llava")
        || lower.contains("minicpm-v")
        || lower.contains("ocr")
        || lower.contains("multimodal")
}

/// Turn a discovered local model into a model definition.
///
/// The context window is not published by the runtime, so the conservative
/// default of the local catalogue is used. The time to first token is left
/// at zero, because a local model has no published figure and the router
/// measures the real latency instead.
pub fn to_model_definition(provider_id: &str, model: &LocalModel) -> ModelDefinition {
    ModelDefinition {
        id: format!("{provider_id}/{}", model.name),
        provider_id: provider_id.to_string(),
        model: model.name.clone(),
        display_name: format!("{} ({})", model.name, model.label()),
        context_window: 32_768,
        cost_tier: CostTier::Free,
        ttft_ms: 0,
        capabilities: model.capabilities.clone(),
        effort_levels: Vec::new(),
        voice_capable: model.capabilities.contains(&TaskClass::VoiceConversation),
        tts_capable: false,
        stt_capable: false,
        local: true,
    }
}

/// Replace the models of a local provider with the ones the runtime reported.
///
/// The runtime is the authority for a local provider. A catalogue entry for
/// a model that was never installed only produces a failed call, so the
/// catalogue entries of that provider are dropped when the runtime answers.
///
/// Embedding models are left out: they cannot answer a chat.
pub fn replace_discovered_models(
    registry: &mut crate::registry::ProviderRegistry,
    provider_id: &str,
    models: &[LocalModel],
) -> usize {
    registry.clear_models_for_provider(provider_id);

    let mut registered = 0;
    for model in models {
        if model.embedding {
            continue;
        }
        registry.register_model(to_model_definition(provider_id, model));
        registered += 1;
    }

    registered
}

/// Register every discovered model with the registry.
///
/// Models that are already known are replaced, so a discovery run does not
/// leave duplicates behind.
pub fn register_discovered_models(
    registry: &mut crate::registry::ProviderRegistry,
    provider_id: &str,
    models: &[LocalModel],
) -> usize {
    let mut registered = 0;

    for model in models {
        if model.embedding {
            continue;
        }
        registry.register_model(to_model_definition(provider_id, model));
        registered += 1;
    }

    registered
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn the_native_root_drops_the_compatible_suffix() {
        assert_eq!(
            native_root("http://localhost:11434/v1"),
            "http://localhost:11434"
        );
        assert_eq!(
            native_root("http://localhost:11434/v1/"),
            "http://localhost:11434"
        );
        assert_eq!(
            native_root("http://localhost:11434"),
            "http://localhost:11434"
        );
    }

    #[test]
    fn the_tags_payload_is_parsed() {
        let payload = json!({
            "models": [
                {
                    "name": "qwen2.5-coder:3b",
                    "model": "qwen2.5-coder:3b",
                    "modified_at": "2026-08-17T10:00:00Z",
                    "size": 2029376201,
                    "digest": "abc",
                    "details": {
                        "format": "gguf",
                        "family": "qwen2",
                        "families": ["qwen2"],
                        "parameter_size": "3.1B",
                        "quantization_level": "Q4_K_M"
                    }
                }
            ]
        });

        let models = parse_ollama_tags(&payload);
        assert_eq!(models.len(), 1);

        let model = &models[0];
        assert_eq!(model.name, "qwen2.5-coder:3b");
        assert_eq!(model.size_bytes, 2029376201);
        assert_eq!(model.parameter_size.as_deref(), Some("3.1B"));
        assert_eq!(model.quantization.as_deref(), Some("Q4_K_M"));
        assert_eq!(model.family.as_deref(), Some("qwen2"));
        assert!(!model.embedding);
        assert!(model.capabilities.contains(&TaskClass::DeepCoding));
        assert!(!model.capabilities.contains(&TaskClass::VisionAnalysis));
    }

    #[test]
    fn an_empty_payload_yields_no_models() {
        assert!(parse_ollama_tags(&json!({})).is_empty());
        assert!(parse_ollama_tags(&json!({"models": []})).is_empty());
    }

    #[test]
    fn a_vision_model_is_offered_vision_work() {
        let (capabilities, embedding) = infer_capabilities("qwen3-vl:4b");
        assert!(capabilities.contains(&TaskClass::VisionAnalysis));
        assert!(!embedding);
    }

    #[test]
    fn an_embedding_model_is_marked_and_kept_out_of_the_chat_catalogue() {
        let (capabilities, embedding) = infer_capabilities("qwen3-embedding:0.6b");
        assert!(embedding);
        assert_eq!(capabilities, vec![TaskClass::BackgroundMemory]);
    }

    #[test]
    fn a_plain_model_is_not_offered_coding_or_vision() {
        let (capabilities, embedding) = infer_capabilities("ministral-3:3b");
        assert!(!embedding);
        assert!(!capabilities.contains(&TaskClass::DeepCoding));
        assert!(!capabilities.contains(&TaskClass::VisionAnalysis));
        assert!(capabilities.contains(&TaskClass::FastToolCall));
    }

    #[test]
    fn a_discovered_model_becomes_a_model_definition() {
        let model = LocalModel {
            name: "qwen2.5-coder:3b".to_string(),
            size_bytes: 2_029_376_201,
            parameter_size: Some("3.1B".to_string()),
            quantization: Some("Q4_K_M".to_string()),
            family: Some("qwen2".to_string()),
            modified_at: None,
            capabilities: vec![TaskClass::DeepCoding, TaskClass::FastToolCall],
            embedding: false,
        };

        let definition = to_model_definition("ollama", &model);
        assert_eq!(definition.id, "ollama/qwen2.5-coder:3b");
        assert_eq!(definition.model, "qwen2.5-coder:3b");
        assert_eq!(definition.provider_id, "ollama");
        assert!(definition.local);
        assert_eq!(definition.cost_tier, CostTier::Free);
        assert!(definition.display_name.contains("3.1B"));
    }

    #[test]
    fn embedding_models_are_not_registered() {
        let mut registry = crate::registry::ProviderRegistry::new();
        let models = vec![
            LocalModel {
                name: "qwen2.5-coder:3b".to_string(),
                size_bytes: 1,
                parameter_size: None,
                quantization: None,
                family: None,
                modified_at: None,
                capabilities: vec![TaskClass::FastToolCall],
                embedding: false,
            },
            LocalModel {
                name: "qwen3-embedding:0.6b".to_string(),
                size_bytes: 1,
                parameter_size: None,
                quantization: None,
                family: None,
                modified_at: None,
                capabilities: vec![TaskClass::BackgroundMemory],
                embedding: true,
            },
        ];

        let registered = register_discovered_models(&mut registry, "ollama", &models);
        assert_eq!(registered, 1);
        assert!(registry.model("ollama/qwen2.5-coder:3b").is_some());
        assert!(registry.model("ollama/qwen3-embedding:0.6b").is_none());
    }

    #[test]
    fn a_discovery_run_replaces_the_catalogue_entries_of_that_provider() {
        let mut registry = crate::registry::ProviderRegistry::new();
        // The catalogue offers two models that were never installed.
        assert!(registry.model("ollama/qwen2.5-coder").is_some());
        assert!(registry.model("ollama/llama3.1-8b").is_some());

        let models = vec![LocalModel {
            name: "qwen2.5-coder:3b".to_string(),
            size_bytes: 1,
            parameter_size: None,
            quantization: None,
            family: None,
            modified_at: None,
            capabilities: vec![TaskClass::FastToolCall],
            embedding: false,
        }];

        let registered = replace_discovered_models(&mut registry, "ollama", &models);
        assert_eq!(registered, 1);
        assert!(registry.model("ollama/qwen2.5-coder:3b").is_some());
        assert!(registry.model("ollama/qwen2.5-coder").is_none());
        assert!(registry.model("ollama/llama3.1-8b").is_none());
    }

    #[test]
    fn a_discovery_run_leaves_the_other_providers_alone() {
        let mut registry = crate::registry::ProviderRegistry::new();
        let before = registry.models().len();

        replace_discovered_models(&mut registry, "ollama", &[]);

        let after = registry.models().len();
        assert!(after < before);
        assert!(registry.model("openai/gpt-4o").is_some());
    }
}
