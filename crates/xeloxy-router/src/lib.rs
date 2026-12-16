//! XELOXY provider directory and autonomous model router.
//!
//! Ships a 75+ provider default catalog (synced with the OpenCode v2
//! `models.dev` style registry), a measured task classifier, the routing
//! score `Score = (TaskCapabilityFit * HealthReliability) / (TTFT_Latency * CostTierWeight)`,
//! key rotation / failover planning and live health probes.
//!
//! On top of that it keeps the books: every provider call is recorded with
//! its token counts, its measured latency and its estimated cost, budgets
//! turn those numbers into alerts, and a circuit breaker keeps a provider
//! that is genuinely down from being tried on every request.
//!
//! A local runtime is asked which models it really has, so the catalogue
//! stops offering a model that was never installed.

pub mod breaker;
pub mod catalog;
pub mod classify;
pub mod client;
pub mod effort;
pub mod execute;
pub mod failover;
pub mod gateway;
pub mod health;
pub mod local;
pub mod registry;
pub mod router;
pub mod score;
pub mod usage;

pub use breaker::{BreakerRegistry, CircuitBreaker, CircuitState, FailureClass};
pub use catalog::{catalog_summary, default_catalog, default_models, is_placeholder_base_url};
pub use classify::{
    benchmark_classifier, benchmark_prompt, classify, classify_timed, ClassifierBenchmark,
};
pub use client::{ProviderClient, ProviderError, ProviderObservation};
pub use execute::{execute, AttemptRecord, RoutedCall};
pub use failover::{allows_failover_status, build_failover_plan, is_retryable_status};
pub use gateway::register_gateway_models;
pub use health::HealthChecker;
pub use local::{
    discover_ollama_models, infer_capabilities, native_root, parse_ollama_tags,
    register_discovered_models, replace_discovered_models, to_model_definition, LocalModel,
};
pub use registry::ProviderRegistry;
pub use router::Router;
pub use score::score_model;
pub use usage::{
    builtin_price, AlertLevel, Budget, BudgetAlert, BudgetMetric, BudgetPeriod, CallOutcome,
    ModelPrice, UsageGroup, UsageLedger, UsageRecord, UsageSummary,
};

#[cfg(test)]
mod tests;
