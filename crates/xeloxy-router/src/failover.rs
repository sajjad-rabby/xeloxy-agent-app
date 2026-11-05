//! Failover planning: ordered retry attempts across providers and models.

use xeloxy_core::TaskClass;

use crate::breaker::FailureClass;
use crate::registry::ProviderRegistry;
use crate::score::score_model;

/// Whether a status justifies trying the same provider again.
///
/// A rejected credential (401) and an exhausted balance (402) are not
/// transient failures. Retrying them wastes time and hides the fact that
/// the key or the balance needs attention, so they are never retried
/// against the same provider. A rate limit, a server error and a timeout
/// are.
pub fn is_retryable_status(status: u16) -> bool {
    FailureClass::from_status(status)
        .map(|class| class.retry_same_provider())
        .unwrap_or(false)
}

/// Whether another provider may take the call after this status.
///
/// Every failure class allows a failover: a different provider has its own
/// credentials and its own balance. What differs is whether the failing
/// provider is retried first.
pub fn allows_failover_status(status: u16) -> bool {
    FailureClass::from_status(status)
        .map(|class| class.allow_failover())
        .unwrap_or(true)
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_rejected_credential_is_not_retried() {
        assert!(!is_retryable_status(401));
        assert!(!is_retryable_status(402));
    }

    #[test]
    fn a_transient_status_is_retried() {
        assert!(is_retryable_status(429));
        assert!(is_retryable_status(408));
        assert!(is_retryable_status(500));
        assert!(is_retryable_status(503));
    }

    #[test]
    fn an_unknown_status_is_not_retried() {
        assert!(!is_retryable_status(200));
        assert!(!is_retryable_status(404));
    }

    #[test]
    fn every_failure_may_fail_over() {
        assert!(allows_failover_status(401));
        assert!(allows_failover_status(402));
        assert!(allows_failover_status(429));
        assert!(allows_failover_status(500));
    }
}
