//! XELOXY provider directory and autonomous model router.
//!
//! Ships a 75+ provider default catalog (synced with the OpenCode v2
//! `models.dev` style registry), a <5 ms task classifier, the routing score
//! `Score = (TaskCapabilityFit * HealthReliability) / (TTFT_Latency * CostTierWeight)`,
//! key rotation / failover planning and live health probes.
//!
//! On top of that it keeps the books: every provider call is recorded with
//! its token counts, its measured latency and its estimated cost, budgets
//! turn those numbers into alerts, and a circuit breaker keeps a provider
//! that is genuinely down from being tried on every request.

pub mod breaker;
pub mod catalog;
pub mod classify;
pub mod client;
pub mod execute;
pub mod failover;
pub mod health;
pub mod registry;
pub mod router;
pub mod score;
pub mod usage;

pub use breaker::{BreakerRegistry, CircuitBreaker, CircuitState, FailureClass};
pub use catalog::{catalog_summary, default_catalog, default_models};
pub use classify::classify;
pub use client::{ProviderClient, ProviderError, ProviderObservation};
pub use execute::{execute, AttemptRecord, RoutedCall};
pub use failover::{allows_failover_status, build_failover_plan, is_retryable_status};
pub use health::HealthChecker;
pub use registry::ProviderRegistry;
pub use router::Router;
pub use score::score_model;
pub use usage::{
    builtin_price, AlertLevel, Budget, BudgetAlert, BudgetMetric, BudgetPeriod, CallOutcome,
    ModelPrice, UsageGroup, UsageLedger, UsageRecord, UsageSummary,
};

#[cfg(test)]
mod tests;
