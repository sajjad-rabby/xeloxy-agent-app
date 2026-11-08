//! The autonomous task router.

use xeloxy_core::{Result, RouteDecision, TaskClass, XeloxyError};

use crate::breaker::BreakerRegistry;
use crate::classify::classify;
use crate::registry::ProviderRegistry;
use crate::score::score_model;
use crate::usage::{UsageLedger, UsageRecord};

/// Picks the best connected model for a prompt or task class.
pub struct Router {
    registry: ProviderRegistry,
    usage: UsageLedger,
    breakers: BreakerRegistry,
}

impl Router {
    pub fn new(registry: ProviderRegistry) -> Self {
        Self {
            registry,
            usage: UsageLedger::new(),
            breakers: BreakerRegistry::new(),
        }
    }

    pub fn registry(&self) -> &ProviderRegistry {
        &self.registry
    }

    pub fn registry_mut(&mut self) -> &mut ProviderRegistry {
        &mut self.registry
    }

    /// The usage ledger.
    pub fn usage(&self) -> &UsageLedger {
        &self.usage
    }

    /// The usage ledger, mutably.
    pub fn usage_mut(&mut self) -> &mut UsageLedger {
        &mut self.usage
    }

    /// The circuit breakers.
    pub fn breakers(&self) -> &BreakerRegistry {
        &self.breakers
    }

    /// The circuit breakers, mutably.
    pub fn breakers_mut(&mut self) -> &mut BreakerRegistry {
        &mut self.breakers
    }

    /// Classify the prompt, then route to the best connected model.
    pub fn route(&self, prompt: &str) -> Result<RouteDecision> {
        let task = classify(prompt);
        self.route_task(task)
    }

    /// Route an explicit task class to the best connected model.
    pub fn route_task(&self, task: TaskClass) -> Result<RouteDecision> {
        let candidates = self.candidates(task);
        let (best, score) = candidates
            .first()
            .cloned()
            .ok_or(XeloxyError::NoModelForTask(task))?;

        let alternatives = candidates
            .iter()
            .skip(1)
            .take(4)
            .map(|(model, score)| (model.id.clone(), *score))
            .collect();

        let rationale = format!(
            "Task {} routed to {} (score {:.2})",
            task.as_str(),
            best.display_name,
            score
        );

        Ok(RouteDecision {
            task,
            model: best,
            score,
            alternatives,
            rationale,
        })
    }

    /// Route to one specific connected model, for a manual selection.
    ///
    /// A saved choice can go stale when its provider is disconnected or the
    /// model disappears, so the model is checked against the connected
    /// catalogue instead of being trusted blindly.
    pub fn route_to(&self, prompt: &str, model_id: &str) -> Result<RouteDecision> {
        let model = self
            .registry
            .connected_models()
            .into_iter()
            .find(|model| model.id == model_id)
            .ok_or_else(|| {
                XeloxyError::Engine(format!(
                    "the selected model `{model_id}` is not available. Connect its provider or choose another model."
                ))
            })?;

        let task = classify(prompt);
        let rationale = format!("Manual selection: {}", model.display_name);

        Ok(RouteDecision {
            task,
            model,
            score: 1.0,
            alternatives: Vec::new(),
            rationale,
        })
    }

    /// All connected models for a task, ranked by descending score.
    pub fn candidates(&self, task: TaskClass) -> Vec<(xeloxy_core::ModelDefinition, f64)> {
        let mut scored: Vec<(xeloxy_core::ModelDefinition, f64)> = self
            .registry
            .connected_models()
            .into_iter()
            .map(|model| {
                let health = self.registry.health_or_unknown(&model.provider_id);
                let score = score_model(&model, task, &health);
                (model, score)
            })
            .collect();

        scored.sort_by(|a, b| b.1.partial_cmp(&a.1).unwrap_or(std::cmp::Ordering::Equal));
        scored
    }

    /// The candidates for a task, skipping providers whose circuit is open.
    ///
    /// A provider that is genuinely down is not offered to the caller, so
    /// the first attempt goes somewhere that can answer.
    pub fn available_candidates(
        &self,
        task: TaskClass,
        now_ms: u64,
    ) -> Vec<(xeloxy_core::ModelDefinition, f64)> {
        self.candidates(task)
            .into_iter()
            .filter(|(model, _)| self.breakers.is_available(&model.provider_id, now_ms))
            .collect()
    }

    /// Record a provider call in the usage ledger.
    pub fn record_usage(&mut self, record: UsageRecord) {
        self.usage.record(record);
    }
}
