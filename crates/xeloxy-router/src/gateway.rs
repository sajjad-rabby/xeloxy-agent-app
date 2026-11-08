//! Model discovery for providers that are not in the curated catalogue.
//!
//! A gateway such as OpenCode Zen fronts models that XELOXY has never heard
//! of. The provider itself is the authority for what it serves, so its
//! `/models` list is what the manual picker offers.
//!
//! The catalogue stays the authority for the providers it does know: those
//! keep their curated entries, with their measured context windows and
//! capabilities.

use xeloxy_core::{CostTier, ModelDefinition, TaskClass};

use crate::client::DiscoveredModel;
use crate::registry::ProviderRegistry;

/// The task classes a discovered model is offered for.
///
/// A provider does not say what a model is good at, so nothing is claimed
/// beyond "it can answer a chat". Vision is added only when the provider
/// says the model accepts images.
const CHAT_CLASSES: &[TaskClass] = &[
    TaskClass::DeepCoding,
    TaskClass::FastToolCall,
    TaskClass::VoiceConversation,
    TaskClass::ArchitecturePlanning,
    TaskClass::CreativeContent,
    TaskClass::BackgroundMemory,
];

/// Register the models a provider reported.
///
/// Models that are already known are left alone, so a discovery run never
/// overwrites a curated entry with a bare name.
pub fn register_gateway_models(
    registry: &mut ProviderRegistry,
    provider_id: &str,
    models: &[DiscoveredModel],
) -> usize {
    let mut registered = 0;

    for model in models {
        let name = model.id.trim();
        if name.is_empty() {
            continue;
        }

        let model_id = format!("{provider_id}/{name}");
        if registry.model(&model_id).is_some() {
            continue;
        }

        let mut capabilities = CHAT_CLASSES.to_vec();
        if model.vision {
            capabilities.push(TaskClass::VisionAnalysis);
        }

        registry.register_model(ModelDefinition {
            id: model_id,
            provider_id: provider_id.to_string(),
            model: name.to_string(),
            display_name: model
                .display_name
                .clone()
                .filter(|label| !label.is_empty())
                .unwrap_or_else(|| name.to_string()),
            // The provider's own number, when it gave one. A provider that
            // did not say gets a conservative window rather than a guess
            // that would look authoritative.
            context_window: model.context_window.unwrap_or(32_000),
            cost_tier: CostTier::Medium,
            ttft_ms: 500,
            capabilities,
            effort_levels: model.effort_levels.clone(),
            voice_capable: false,
            tts_capable: false,
            stt_capable: false,
            local: false,
        });
        registered += 1;
    }

    registered
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::registry::ProviderRegistry;

    fn registry() -> ProviderRegistry {
        ProviderRegistry::new()
    }

    fn model(id: &str) -> DiscoveredModel {
        DiscoveredModel {
            id: id.to_string(),
            ..Default::default()
        }
    }

    #[test]
    fn discovered_models_are_registered_under_the_provider() {
        let mut registry = registry();
        let models = vec![model("zen-large"), model("zen-small")];

        let registered = register_gateway_models(&mut registry, "opencode-zen", &models);

        assert_eq!(registered, 2);
        let model = registry.model("opencode-zen/zen-large").expect("model");
        assert_eq!(model.provider_id, "opencode-zen");
        assert_eq!(model.model, "zen-large");
        assert_eq!(model.display_name, "zen-large");
    }

    #[test]
    fn a_known_model_is_not_registered_twice() {
        let mut registry = registry();
        let models = vec![model("zen-large")];

        register_gateway_models(&mut registry, "opencode-zen", &models);
        let registered = register_gateway_models(&mut registry, "opencode-zen", &models);

        assert_eq!(registered, 0);
    }

    #[test]
    fn blank_names_are_ignored() {
        let mut registry = registry();
        let models = vec![model("  "), model("")];

        let registered = register_gateway_models(&mut registry, "opencode-zen", &models);

        assert_eq!(registered, 0);
    }

    #[test]
    fn a_discovered_model_is_not_offered_for_vision() {
        let mut registry = registry();
        let models = vec![model("zen-large")];

        register_gateway_models(&mut registry, "opencode-zen", &models);

        let model = registry.model("opencode-zen/zen-large").expect("model");
        assert!(!model.supports(TaskClass::VisionAnalysis));
        assert!(model.supports(TaskClass::DeepCoding));
    }

    #[test]
    fn the_provider_details_are_kept() {
        let mut registry = registry();
        let models = vec![DiscoveredModel {
            id: "gpt-5.4".to_string(),
            display_name: Some("GPT-5.4".to_string()),
            context_window: Some(1_050_000),
            effort_levels: vec!["low".to_string(), "high".to_string()],
            vision: true,
        }];

        register_gateway_models(&mut registry, "opencode-zen", &models);

        let model = registry.model("opencode-zen/gpt-5.4").expect("model");
        assert_eq!(model.display_name, "GPT-5.4");
        assert_eq!(model.context_window, 1_050_000);
        assert!(model.supports_effort());
        assert!(model.accepts_effort("high"));
        assert!(!model.accepts_effort("xhigh"));
        assert!(model.supports(TaskClass::VisionAnalysis));
    }
}
