//! Vision model routing.
//!
//! A model is only a candidate when the provider metadata says it accepts
//! image input and the provider is actually connected with a usable key.
//! Vision support is never inferred from a model name.

use serde::{Deserialize, Serialize};
use xeloxy_core::{CostTier, HealthState, ModelDefinition, TaskClass};
use xeloxy_router::ProviderRegistry;

/// Why a model was not usable for vision.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum VisionRejection {
    /// The model does not declare image input support.
    NotVisionCapable,
    /// The provider does not declare image input support.
    ProviderNotVisionCapable,
    /// The provider is not connected.
    ProviderNotConnected,
    /// The provider is connected but has no usable API key.
    NoApiKey,
    /// The provider is currently unhealthy.
    ProviderUnhealthy { detail: String },
    /// The provider's API style cannot carry image parts.
    ApiStyleCannotCarryImages,
    /// The person asked for the frames to stay on this machine, and this
    /// model runs somewhere else.
    NotLocal,
}

/// A model that can be used for image analysis, with the reason it was kept.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct VisionCandidate {
    pub model_id: String,
    pub provider_id: String,
    pub display_name: String,
    pub api_model: String,
    pub context_window: u32,
    pub cost_tier: CostTier,
    pub ttft_ms: u32,
    pub local: bool,
    pub score: f64,
    pub reasons: Vec<String>,
}

/// A model that was considered and rejected.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct RejectedCandidate {
    pub model_id: String,
    pub reason: VisionRejection,
}

/// The outcome of a routing decision.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct VisionRoute {
    /// The chosen model, when one was usable.
    pub selected: Option<VisionCandidate>,
    /// Every usable candidate, best first.
    pub candidates: Vec<VisionCandidate>,
    /// Every rejected candidate with the reason.
    pub rejected: Vec<RejectedCandidate>,
    /// True when the user pinned a specific model.
    pub user_override: bool,
}

/// Pick the best usable vision model.
///
/// `override_id` pins one model; when it is not usable the route explains
/// why instead of silently falling back to a different model.
///
/// `local_only` is the "keep the frames on this machine" setting. When it
/// is on, a model that runs elsewhere is not a candidate at all: the
/// frames would leave the machine, and the person said they should not.
pub fn route(registry: &ProviderRegistry, override_id: Option<&str>) -> VisionRoute {
    route_with(registry, override_id, false)
}

/// Pick the best usable vision model, with the local-only rule applied.
pub fn route_with(
    registry: &ProviderRegistry,
    override_id: Option<&str>,
    local_only: bool,
) -> VisionRoute {
    let mut candidates = Vec::new();
    let mut rejected = Vec::new();

    for model in registry.models() {
        if !model.supports(TaskClass::VisionAnalysis) {
            rejected.push(RejectedCandidate {
                model_id: model.id.clone(),
                reason: VisionRejection::NotVisionCapable,
            });
            continue;
        }
        if local_only && !model.local {
            rejected.push(RejectedCandidate {
                model_id: model.id.clone(),
                reason: VisionRejection::NotLocal,
            });
            continue;
        }
        let Some(provider) = registry.provider(&model.provider_id) else {
            rejected.push(RejectedCandidate {
                model_id: model.id.clone(),
                reason: VisionRejection::ProviderNotConnected,
            });
            continue;
        };
        if !provider.supports_vision {
            rejected.push(RejectedCandidate {
                model_id: model.id.clone(),
                reason: VisionRejection::ProviderNotVisionCapable,
            });
            continue;
        }
        if !registry.is_connected(&provider.id) {
            rejected.push(RejectedCandidate {
                model_id: model.id.clone(),
                reason: VisionRejection::ProviderNotConnected,
            });
            continue;
        }
        if registry.api_key(&provider.id).is_none() {
            rejected.push(RejectedCandidate {
                model_id: model.id.clone(),
                reason: VisionRejection::NoApiKey,
            });
            continue;
        }
        if !provider.api_style.supports_image_parts() {
            rejected.push(RejectedCandidate {
                model_id: model.id.clone(),
                reason: VisionRejection::ApiStyleCannotCarryImages,
            });
            continue;
        }
        let health = registry.health_or_unknown(&provider.id);
        if health.state == HealthState::Unhealthy {
            rejected.push(RejectedCandidate {
                model_id: model.id.clone(),
                reason: VisionRejection::ProviderUnhealthy {
                    detail: health.detail.clone().unwrap_or_default(),
                },
            });
            continue;
        }

        let mut reasons = Vec::new();
        let score = score_model(model, &health.latency_ms, &mut reasons);
        candidates.push(VisionCandidate {
            model_id: model.id.clone(),
            provider_id: model.provider_id.clone(),
            display_name: model.display_name.clone(),
            api_model: model.model.clone(),
            context_window: model.context_window,
            cost_tier: model.cost_tier,
            ttft_ms: model.ttft_ms,
            local: model.local,
            score,
            reasons,
        });
    }

    candidates.sort_by(|a, b| {
        b.score
            .partial_cmp(&a.score)
            .unwrap_or(std::cmp::Ordering::Equal)
            .then_with(|| a.model_id.cmp(&b.model_id))
    });

    let user_override = override_id.is_some();
    let selected = match override_id {
        Some(id) => candidates.iter().find(|c| c.model_id == id).cloned(),
        None => candidates.first().cloned(),
    };

    VisionRoute {
        selected,
        candidates,
        rejected,
        user_override,
    }
}

/// Score a usable vision model.
///
/// The score rewards a large context window, low latency and low cost, and
/// penalises a provider that is currently degraded.
fn score_model(
    model: &ModelDefinition,
    latency_ms: &Option<u32>,
    reasons: &mut Vec<String>,
) -> f64 {
    let mut score = 100.0;

    // A larger context window leaves room for several images plus a prompt.
    let context = model.context_window as f64;
    score += (context / 32_000.0).min(4.0);
    if context >= 128_000.0 {
        reasons.push("large context window".into());
    }

    // Latency: the catalogue value is the baseline, a live probe wins.
    let effective_latency = latency_ms.unwrap_or(model.ttft_ms) as f64;
    score -= (effective_latency / 100.0).min(3.0);
    if effective_latency <= 200.0 {
        reasons.push("fast first token".into());
    }

    // Cost.
    score -= model.cost_tier.weight() * 0.5;
    if model.cost_tier == CostTier::Free {
        reasons.push("no per-token cost".into());
    }

    // A local model keeps the frames on this machine.
    if model.local {
        score += 2.0;
        reasons.push("runs locally, frames stay on this machine".into());
    }

    score
}

/// Explain why a model cannot be used, in one sentence.
pub fn explain(rejection: &VisionRejection) -> String {
    match rejection {
        VisionRejection::NotVisionCapable => {
            "the model does not declare image input support".into()
        }
        VisionRejection::ProviderNotVisionCapable => {
            "the provider does not declare image input support".into()
        }
        VisionRejection::ProviderNotConnected => "the provider is not connected".into(),
        VisionRejection::NoApiKey => "the provider has no API key".into(),
        VisionRejection::ProviderUnhealthy { detail } => {
            if detail.is_empty() {
                "the provider is unhealthy".into()
            } else {
                format!("the provider is unhealthy: {detail}")
            }
        }
        VisionRejection::ApiStyleCannotCarryImages => {
            "the provider's API cannot carry image input".into()
        }
        VisionRejection::NotLocal => {
            "the frames would leave this machine, and you asked them to stay here".into()
        }
    }
}
