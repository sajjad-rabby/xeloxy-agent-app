//! The autonomous task router.

use xeloxy_core::{Result, RouteDecision, TaskClass, XeloxyError};

use crate::classify::classify;
use crate::registry::ProviderRegistry;
use crate::score::score_model;

/// Picks the best connected model for a prompt or task class.
pub struct Router {
    registry: ProviderRegistry,
}

impl Router {
    pub fn new(registry: ProviderRegistry) -> Self {
        Self { registry }
    }

    pub fn registry(&self) -> &ProviderRegistry {
        &self.registry
    }

    pub fn registry_mut(&mut self) -> &mut ProviderRegistry {
        &mut self.registry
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
}
