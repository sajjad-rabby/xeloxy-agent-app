//! Failover planning: ordered retry attempts across providers and models.

use xeloxy_core::TaskClass;

use crate::registry::ProviderRegistry;
use crate::score::score_model;

/// HTTP statuses that justify failing over to the next provider.
pub fn is_retryable_status(status: u16) -> bool {
    matches!(status, 401 | 402 | 408 | 425 | 429) || (500..=599).contains(&status)
}

/// Ordered `(provider_id, model_id)` attempts for a task: best candidate
/// first, then the remaining candidates by descending score. Providers that
/// are not connected are skipped.
pub fn build_failover_plan(registry: &ProviderRegistry, task: TaskClass) -> Vec<(String, String)> {
    let mut scored: Vec<(f64, String, String)> = registry
        .connected_models()
        .into_iter()
        .map(|model| {
            let health = registry.health_or_unknown(&model.provider_id);
            let score = score_model(&model, task, &health);
            (score, model.provider_id.clone(), model.id.clone())
        })
        .collect();

    scored.sort_by(|a, b| b.0.partial_cmp(&a.0).unwrap_or(std::cmp::Ordering::Equal));

    scored
        .into_iter()
        .map(|(_, provider_id, model_id)| (provider_id, model_id))
        .collect()
}
