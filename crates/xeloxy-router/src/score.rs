//! Routing score.
//!
//! `Score = (TaskCapabilityFit * HealthReliability) / (TTFT_Latency * CostTierWeight)`
//! with bonuses for local execution and voice-capable providers.

use xeloxy_core::{CostTier, HealthReport, ModelDefinition, TaskClass};

/// Score one model for one task against the provider's latest health report.
pub fn score_model(model: &ModelDefinition, task: TaskClass, health: &HealthReport) -> f64 {
    let capability_fit = if model.supports(task) { 1.0 } else { 0.15 };
    let reliability = health.state.reliability();
    let ttft_latency = (model.ttft_ms as f64 / 1000.0).max(0.05);
    let cost_weight = model.cost_tier.weight();

    let mut score = (capability_fit * reliability) / (ttft_latency * cost_weight);

    if model.local {
        score *= 1.25;
    }
    if task == TaskClass::VoiceConversation && model.voice_capable {
        score *= 1.1;
    }

    score
}

/// Cost tier weight helper exposed for tests and the UI.
pub fn cost_weight(tier: CostTier) -> f64 {
    tier.weight()
}
