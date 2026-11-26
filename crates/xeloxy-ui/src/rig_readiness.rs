//! Request-backed readiness for the in-process Rig engine.
//!
//! OpenCode proves readiness through the sidecar's own readiness ladder. Rig
//! has no daemon to inspect, so configuration alone is not enough: the only
//! proof that it can serve is a real provider request through the same Rig
//! model path a chat run uses.
//!
//! The result is cached for a short window and invalidated whenever the
//! provider state changes. A status refresh therefore cannot turn into a
//! stream of provider requests, while a newly connected provider is checked
//! again before it is used.

use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{Duration, Instant};

use serde::{Deserialize, Serialize};
use tokio::sync::{Mutex, RwLock};
use xeloxy_core::{ModelDefinition, ProviderDefinition, TaskClass};
use xeloxy_rig::provider::{build_model, probe_model};
use xeloxy_rig::RigError;

use crate::state::SharedState;

/// How long a completed Rig readiness check stays valid.
const READINESS_TTL: Duration = Duration::from_secs(30);

/// The state of the in-process engine's provider path.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum RigReadinessState {
    /// No request-backed check has been made yet.
    Unknown,
    /// No provider is connected.
    NeedsProvider,
    /// A provider is connected, but no model can serve the request.
    NeedsModel,
    /// A real provider request succeeded.
    Ready,
    /// The provider request failed.
    Failed,
}

impl RigReadinessState {
    /// Stable identifier used in the API and the UI.
    pub fn as_str(&self) -> &'static str {
        match self {
            RigReadinessState::Unknown => "unknown",
            RigReadinessState::NeedsProvider => "needs_provider",
            RigReadinessState::NeedsModel => "needs_model",
            RigReadinessState::Ready => "ready",
            RigReadinessState::Failed => "failed",
        }
    }
}

/// The request-backed readiness report for Rig.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct RigReadinessReport {
    /// The state itself.
    pub state: RigReadinessState,
    /// Whether Rig can serve a request right now.
    pub ready: bool,
    /// A short label for the engine card.
    pub label: String,
    /// Why the engine is in this state.
    pub reason: Option<String>,
    /// The one action that can move the state forward.
    pub action: Option<String>,
    /// The provider that was checked.
    pub provider_id: Option<String>,
    /// The model that was checked.
    pub model_id: Option<String>,
    /// When the provider request was checked.
    pub checked_at_ms: Option<u64>,
}

impl RigReadinessReport {
    pub(crate) fn unknown() -> Self {
        Self {
            state: RigReadinessState::Unknown,
            ready: false,
            label: "Not checked".to_string(),
            reason: Some("Rig has not made a provider request yet".to_string()),
            action: None,
            provider_id: None,
            model_id: None,
            checked_at_ms: None,
        }
    }

    pub(crate) fn needs_provider() -> Self {
        Self {
            state: RigReadinessState::NeedsProvider,
            ready: false,
            label: "No provider connected".to_string(),
            reason: Some("no provider has a credential yet".to_string()),
            action: Some("Connect a provider".to_string()),
            provider_id: None,
            model_id: None,
            checked_at_ms: None,
        }
    }

    pub(crate) fn needs_model() -> Self {
        Self {
            state: RigReadinessState::NeedsModel,
            ready: false,
            label: "No model available".to_string(),
            reason: Some("a provider is connected but no model can serve the request".to_string()),
            action: Some("Choose a model".to_string()),
            provider_id: None,
            model_id: None,
            checked_at_ms: None,
        }
    }

    pub(crate) fn failed(reason: String, action: String) -> Self {
        Self {
            state: RigReadinessState::Failed,
            ready: false,
            label: "Not ready".to_string(),
            reason: Some(reason),
            action: Some(action),
            provider_id: None,
            model_id: None,
            checked_at_ms: Some(xeloxy_core::now_ms()),
        }
    }

    pub(crate) fn ready(provider_id: String, model_id: String) -> Self {
        Self {
            state: RigReadinessState::Ready,
            ready: true,
            label: "Ready".to_string(),
            reason: None,
            action: None,
            provider_id: Some(provider_id),
            model_id: Some(model_id),
            checked_at_ms: Some(xeloxy_core::now_ms()),
        }
    }
}

/// The cached readiness result and the target it belongs to.
#[derive(Debug)]
struct CachedReadiness {
    report: RigReadinessReport,
    requested_model: Option<String>,
    target: Option<(String, String)>,
    checked_at: Option<Instant>,
}

impl Default for CachedReadiness {
    fn default() -> Self {
        Self {
            report: RigReadinessReport::unknown(),
            requested_model: None,
            target: None,
            checked_at: None,
        }
    }
}

/// A cache that keeps one request-backed Rig readiness result.
///
/// The mutex makes a check single-flight: the status route and the engines
/// route can ask at the same time, but only one provider request is made.
#[derive(Debug, Default)]
pub struct RigReadinessCache {
    cached: RwLock<CachedReadiness>,
    probe: Mutex<()>,
    generation: AtomicU64,
}

impl RigReadinessCache {
    /// Forget the current result after a provider or model change.
    pub async fn invalidate(&self) {
        self.generation.fetch_add(1, Ordering::SeqCst);
        *self.cached.write().await = CachedReadiness {
            report: RigReadinessReport::unknown(),
            requested_model: None,
            target: None,
            checked_at: None,
        };
    }

    /// Return a fresh readiness report, making a provider request when needed.
    pub async fn ensure(
        &self,
        state: &SharedState,
        requested_model: Option<&str>,
    ) -> RigReadinessReport {
        let requested_model = requested_model.map(str::to_string);
        let target = resolve_target(state, requested_model.as_deref()).await;
        let key = match &target {
            ResolvedTarget::Probe(target) => {
                Some((target.provider.id.clone(), target.model.id.clone()))
            }
            ResolvedTarget::Known(_) => None,
        };
        let generation = self.generation.load(Ordering::SeqCst);

        self.ensure_with(requested_model, key, generation, || async {
            match target {
                ResolvedTarget::Probe(target) => probe_target(target).await,
                ResolvedTarget::Known(report) => report,
            }
        })
        .await
    }

    /// Run one readiness check unless the same target already has a fresh one.
    async fn ensure_with<F, Fut>(
        &self,
        requested_model: Option<String>,
        target: Option<(String, String)>,
        generation: u64,
        check: F,
    ) -> RigReadinessReport
    where
        F: FnOnce() -> Fut,
        Fut: std::future::Future<Output = RigReadinessReport>,
    {
        let _probe = self.probe.lock().await;

        {
            let cached = self.cached.read().await;
            if cached.requested_model == requested_model
                && cached.target == target
                && cache_is_fresh(&cached)
            {
                return cached.report.clone();
            }
        }

        let report = check().await;
        if self.generation.load(Ordering::SeqCst) != generation {
            // The provider changed while the request was in flight. The old
            // answer is not stored, because it describes a state that no
            // longer exists.
            return RigReadinessReport::unknown();
        }

        *self.cached.write().await = CachedReadiness {
            report: report.clone(),
            requested_model,
            target,
            checked_at: Some(Instant::now()),
        };
        report
    }
}

/// Whether a cached answer may still be used.
fn cache_is_fresh(cached: &CachedReadiness) -> bool {
    match cached.report.state {
        RigReadinessState::Unknown => false,
        RigReadinessState::NeedsProvider | RigReadinessState::NeedsModel => true,
        RigReadinessState::Ready | RigReadinessState::Failed => cached
            .checked_at
            .is_some_and(|checked_at| checked_at.elapsed() < READINESS_TTL),
    }
}

/// The provider and model a Rig request would use.
struct ProbeTarget {
    provider: ProviderDefinition,
    model: ModelDefinition,
    api_key: Option<String>,
}

/// What a readiness request should do.
enum ResolvedTarget {
    /// Send a provider request to this target.
    Probe(ProbeTarget),
    /// The target cannot be built, so the reason is already known.
    Known(RigReadinessReport),
}

/// Resolve the model a readiness request should use.
async fn resolve_target(state: &SharedState, requested_model: Option<&str>) -> ResolvedTarget {
    let router = state.router.read().await;
    let registry = router.registry();

    if registry.connected().is_empty() {
        return ResolvedTarget::Known(RigReadinessReport::needs_provider());
    }

    let model = match requested_model {
        Some(model_id) => registry
            .model(model_id)
            .or_else(|| {
                registry
                    .models()
                    .iter()
                    .find(|model| model.model == model_id)
            })
            .cloned(),
        None => router
            .route_task(TaskClass::Conversation)
            .ok()
            .map(|decision| decision.model),
    };

    let Some(model) = model else {
        return match requested_model {
            Some(model_id) => ResolvedTarget::Known(RigReadinessReport::failed(
                format!("the selected model `{model_id}` is not available"),
                "Choose another model or connect its provider".to_string(),
            )),
            None => ResolvedTarget::Known(RigReadinessReport::needs_model()),
        };
    };
    if !registry.is_connected(&model.provider_id) {
        return ResolvedTarget::Known(RigReadinessReport::failed(
            format!("the provider for `{}` is not connected", model.id),
            "Connect the provider or choose another model".to_string(),
        ));
    }
    let Some(provider) = registry.provider(&model.provider_id).cloned() else {
        return ResolvedTarget::Known(RigReadinessReport::failed(
            format!(
                "the provider `{}` is not in the registry",
                model.provider_id
            ),
            "Choose another model".to_string(),
        ));
    };
    let api_key = registry.api_key(&provider.id);

    ResolvedTarget::Probe(ProbeTarget {
        provider,
        model,
        api_key,
    })
}

/// Make the real provider request and turn it into a readiness report.
async fn probe_target(target: ProbeTarget) -> RigReadinessReport {
    let provider_id = target.provider.id.clone();
    let model_id = target.model.id.clone();
    let model = match build_model(&target.provider, &target.model, target.api_key.as_deref()) {
        Ok(model) => model,
        Err(error) => return failed_report(provider_id, model_id, error),
    };

    match probe_model(&model).await {
        Ok(()) => RigReadinessReport::ready(provider_id, model_id),
        Err(error) => failed_report(provider_id, model_id, error),
    }
}

/// A failed provider request, with the provider and model that were checked.
fn failed_report(provider_id: String, model_id: String, error: RigError) -> RigReadinessReport {
    let mut report = RigReadinessReport::failed(
        error.to_string(),
        "Check the provider connection and try again".to_string(),
    );
    report.provider_id = Some(provider_id);
    report.model_id = Some(model_id);
    report
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::AtomicUsize;

    fn ready_report() -> RigReadinessReport {
        RigReadinessReport::ready("provider".to_string(), "provider/model".to_string())
    }

    #[tokio::test]
    async fn one_fresh_result_is_reused_without_another_request() {
        let cache = RigReadinessCache::default();
        let calls = AtomicUsize::new(0);

        for _ in 0..2 {
            let report = cache
                .ensure_with(
                    None,
                    Some(("provider".to_string(), "provider/model".to_string())),
                    0,
                    || async {
                        calls.fetch_add(1, Ordering::SeqCst);
                        ready_report()
                    },
                )
                .await;
            assert!(report.ready);
        }

        assert_eq!(calls.load(Ordering::SeqCst), 1);
    }

    #[tokio::test]
    async fn invalidation_forces_the_next_request_to_be_made_again() {
        let cache = RigReadinessCache::default();
        let calls = AtomicUsize::new(0);
        let target = Some(("provider".to_string(), "provider/model".to_string()));

        let first = cache
            .ensure_with(None, target.clone(), 0, || async {
                calls.fetch_add(1, Ordering::SeqCst);
                ready_report()
            })
            .await;
        assert!(first.ready);

        cache.invalidate().await;
        let second = cache
            .ensure_with(
                None,
                target,
                cache.generation.load(Ordering::SeqCst),
                || async {
                    calls.fetch_add(1, Ordering::SeqCst);
                    ready_report()
                },
            )
            .await;

        assert!(second.ready);
        assert_eq!(calls.load(Ordering::SeqCst), 2);
    }
}
