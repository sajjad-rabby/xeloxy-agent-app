//! XELOXY provider directory and autonomous model router.
//!
//! Ships a 75+ provider default catalog (synced with the OpenCode v2
//! `models.dev` style registry), a <5 ms task classifier, the routing score
//! `Score = (TaskCapabilityFit * HealthReliability) / (TTFT_Latency * CostTierWeight)`,
//! key rotation / failover planning and live health probes.

pub mod catalog;
pub mod classify;
pub mod client;
pub mod failover;
pub mod health;
pub mod registry;
pub mod router;
pub mod score;

pub use catalog::{catalog_summary, default_catalog, default_models};
pub use classify::classify;
pub use client::ProviderClient;
pub use failover::{build_failover_plan, is_retryable_status};
pub use health::HealthChecker;
pub use registry::ProviderRegistry;
pub use router::Router;
pub use score::score_model;

#[cfg(test)]
mod tests;
