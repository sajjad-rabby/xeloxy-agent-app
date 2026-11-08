//! Running a prompt against a provider, with budgets, retries and failover.
//!
//! The order of decisions matters and is deliberate:
//!
//! 1. A budget that has been exceeded stops the call before it is made.
//! 2. A provider whose circuit is open is skipped.
//! 3. A transient failure is retried once against the same provider.
//! 4. A rejected credential or an exhausted balance is never retried
//!    against the same provider, because trying again cannot help.
//! 5. When a provider cannot serve the call, the next candidate takes it.
//!
//! Every attempt is recorded in the usage ledger, whether it succeeded or
//! not, so the numbers describe what actually happened.

use std::future::Future;

use serde::{Deserialize, Serialize};
use xeloxy_core::{ChatMessage, Result, XeloxyError};

use crate::breaker::FailureClass;
use crate::client::{ProviderError, ProviderObservation};
use crate::router::Router;
use crate::usage::{CallOutcome, UsageRecord};

/// How many times a transient failure is retried against the same provider.
pub const MAX_SAME_PROVIDER_RETRIES: u32 = 1;

/// How long to wait before a retry, in milliseconds.
pub const RETRY_BACKOFF_MS: u64 = 500;

/// One attempt at a provider call.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct AttemptRecord {
    pub provider_id: String,
    pub model_id: String,
    pub outcome: CallOutcome,
    pub latency_ms: u64,
    pub failure: Option<String>,
    pub message: Option<String>,
}

/// The result of a routed call.
#[derive(Debug, Clone, PartialEq)]
pub struct RoutedCall {
    pub text: String,
    pub provider_id: String,
    pub model_id: String,
    pub observation: ProviderObservation,
    /// Every attempt that was made, in order.
    pub attempts: Vec<AttemptRecord>,
}

/// What a routed call asks the provider to do.
///
/// The request owns its data so the operation the caller supplies does not
/// have to borrow from it.
#[derive(Debug, Clone)]
pub struct CallRequest {
    pub provider_id: String,
    pub model_id: String,
    pub messages: Vec<ChatMessage>,
    pub temperature: f32,
    pub max_tokens: u32,
    /// The reasoning effort level, when the caller chose one.
    pub effort: Option<String>,
}

/// Run a prompt against the best available provider.
///
/// The caller supplies the operation that actually talks to the provider, so
/// the routing, retry and accounting can be tested without a network.
pub async fn execute<F, Fut>(
    router: &mut Router,
    prompt: &str,
    temperature: f32,
    max_tokens: u32,
    call: F,
) -> Result<RoutedCall>
where
    F: FnMut(CallRequest) -> Fut,
    Fut: Future<Output = std::result::Result<(String, ProviderObservation), ProviderError>>,
{
    execute_preferred(router, prompt, None, None, temperature, max_tokens, call).await
}

/// Run a prompt, trying one chosen model first.
///
/// A manual selection is a preference, not a promise: when the chosen model
/// cannot answer, the remaining candidates still take the call so the user
/// is not left with a dead composer. The attempts list records what happened.
///
/// `effort` is the reasoning effort level. It is only used for the chosen
/// model, because the levels belong to that model.
pub async fn execute_preferred<F, Fut>(
    router: &mut Router,
    prompt: &str,
    preferred: Option<&xeloxy_core::ModelDefinition>,
    effort: Option<&str>,
    temperature: f32,
    max_tokens: u32,
    mut call: F,
) -> Result<RoutedCall>
where
    F: FnMut(CallRequest) -> Fut,
    Fut: Future<Output = std::result::Result<(String, ProviderObservation), ProviderError>>,
{
    let task = crate::classify::classify(prompt);
    let now = xeloxy_core::now_ms();

    let mut candidates = router.available_candidates(task, now);
    if let Some(model) = preferred {
        // Put the chosen model first and keep the automatic order behind it
        // as failover. It is attempted even when its circuit is open, so the
        // user's explicit choice is what the attempts list starts with.
        candidates.retain(|(candidate, _)| candidate.id != model.id);
        candidates.insert(0, (model.clone(), 1.0));
    }
    if candidates.is_empty() {
        return Err(XeloxyError::NoModelForTask(task));
    }

    let messages = vec![ChatMessage::user(prompt.to_string())];
    let mut attempts: Vec<AttemptRecord> = Vec::new();
    let mut last_error: Option<ProviderError> = None;

    for (model, _score) in candidates {
        let provider_id = model.provider_id.clone();
        let model_id = model.model.clone();

        // A budget that has been exceeded stops the call before it is made.
        if let Some(alert) = router.usage().blocking_budget(&provider_id, now) {
            return Err(XeloxyError::Engine(format!(
                "the {} budget for {} has been reached: {}",
                alert.metric.as_str(),
                alert.scope,
                alert.message
            )));
        }

        let mut retry = 0u32;
        loop {
            if !router.breakers_mut().allows_request(&provider_id, now) {
                // The circuit opened between the routing decision and the
                // call. Move on to the next candidate.
                break;
            }

            let request = CallRequest {
                provider_id: provider_id.clone(),
                model_id: model_id.clone(),
                messages: messages.clone(),
                temperature,
                max_tokens,
                effort: effort.map(str::to_string),
            };
            let outcome = call(request).await;
            match outcome {
                Ok((text, observation)) => {
                    router.breakers_mut().on_success(&provider_id, now);
                    router.record_usage(UsageRecord {
                        provider_id: provider_id.clone(),
                        model_id: model_id.clone(),
                        task: task.as_str().to_string(),
                        outcome: CallOutcome::Success,
                        prompt_tokens: observation.prompt_tokens,
                        completion_tokens: observation.completion_tokens,
                        total_tokens: observation.total_tokens,
                        latency_ms: observation.latency_ms,
                        ttft_ms: observation.ttft_ms,
                        cost_usd: None,
                        at_ms: now,
                        failure: None,
                    });
                    attempts.push(AttemptRecord {
                        provider_id: provider_id.clone(),
                        model_id: model_id.clone(),
                        outcome: CallOutcome::Success,
                        latency_ms: observation.latency_ms,
                        failure: None,
                        message: None,
                    });
                    return Ok(RoutedCall {
                        text,
                        provider_id,
                        model_id,
                        observation,
                        attempts,
                    });
                }
                Err(error) => {
                    let class = error.class;
                    router.breakers_mut().on_failure(
                        &provider_id,
                        class,
                        now,
                        error.message.clone(),
                    );
                    router.record_usage(UsageRecord {
                        provider_id: provider_id.clone(),
                        model_id: model_id.clone(),
                        task: task.as_str().to_string(),
                        outcome: CallOutcome::Failed,
                        prompt_tokens: 0,
                        completion_tokens: 0,
                        total_tokens: 0,
                        latency_ms: 0,
                        ttft_ms: None,
                        cost_usd: None,
                        at_ms: now,
                        failure: Some(class.as_str().to_string()),
                    });
                    attempts.push(AttemptRecord {
                        provider_id: provider_id.clone(),
                        model_id: model_id.clone(),
                        outcome: CallOutcome::Failed,
                        latency_ms: 0,
                        failure: Some(class.as_str().to_string()),
                        message: Some(error.message.clone()),
                    });
                    last_error = Some(error);

                    // A rejected credential or an exhausted balance cannot be
                    // fixed by trying the same provider again.
                    if !class.retry_same_provider() || retry >= MAX_SAME_PROVIDER_RETRIES {
                        break;
                    }
                    retry += 1;
                    tokio::time::sleep(std::time::Duration::from_millis(RETRY_BACKOFF_MS)).await;
                }
            }
        }
    }

    let error = last_error.unwrap_or_else(|| {
        ProviderError::transport("no provider was available for this call".to_string())
    });
    Err(XeloxyError::Engine(format!(
        "{} ({})",
        error.message,
        error.class.explain()
    )))
}

/// The failure classes that are worth retrying against the same provider.
pub fn is_transient(class: FailureClass) -> bool {
    class.retry_same_provider()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::registry::ProviderRegistry;
    use crate::usage::{Budget, BudgetMetric};

    fn router_with(providers: &[&str]) -> Router {
        let mut registry = ProviderRegistry::new();
        for id in providers {
            registry
                .connect(id, Some("key".to_string()))
                .expect("connect");
        }
        Router::new(registry)
    }

    #[tokio::test]
    async fn a_successful_call_is_recorded() {
        let mut router = router_with(&["groq"]);
        let call = |_request: CallRequest| async {
            Ok((
                "hello".to_string(),
                ProviderObservation {
                    prompt_tokens: 10,
                    completion_tokens: 20,
                    total_tokens: 30,
                    latency_ms: 120,
                    ttft_ms: Some(40),
                },
            ))
        };
        let result = execute(&mut router, "hi", 0.4, 512, call).await;
        assert!(result.is_ok(), "{:?}", result.err());
        let summary = router.usage().summary();
        assert_eq!(summary.calls, 1);
        assert_eq!(summary.successes, 1);
        assert_eq!(summary.total_tokens, 30);
    }

    #[tokio::test]
    async fn a_rejected_credential_is_not_retried_against_the_same_provider() {
        let mut router = router_with(&["groq"]);
        let mut calls = 0u32;
        let call = |_request: CallRequest| {
            calls += 1;
            async move {
                Err(ProviderError::from_status(
                    401,
                    "provider returned HTTP 401",
                ))
            }
        };
        let result = execute(&mut router, "hi", 0.4, 512, call).await;
        assert!(result.is_err());
        assert_eq!(calls, 1, "a 401 must not be retried");
        let summary = router.usage().summary();
        assert_eq!(summary.failures, 1);
        assert_eq!(summary.failures_by_class.get("auth"), Some(&1));
    }

    #[tokio::test]
    async fn a_server_error_is_retried_once() {
        let mut router = router_with(&["groq"]);
        let mut calls = 0u32;
        let call = |_request: CallRequest| {
            calls += 1;
            async move {
                Err(ProviderError::from_status(
                    503,
                    "provider returned HTTP 503",
                ))
            }
        };
        let result = execute(&mut router, "hi", 0.4, 512, call).await;
        assert!(result.is_err());
        assert_eq!(calls, 2, "a 503 is retried once");
    }

    #[tokio::test]
    async fn a_rate_limit_is_retried_once() {
        let mut router = router_with(&["groq"]);
        let mut calls = 0u32;
        let call = |_request: CallRequest| {
            calls += 1;
            async move {
                Err(ProviderError::from_status(
                    429,
                    "provider returned HTTP 429",
                ))
            }
        };
        let result = execute(&mut router, "hi", 0.4, 512, call).await;
        assert!(result.is_err());
        assert_eq!(calls, 2, "a 429 is retried once");
    }

    #[tokio::test]
    async fn an_exhausted_budget_stops_the_call() {
        let mut router = router_with(&["groq"]);
        let mut budget = Budget::global("hard", BudgetMetric::Spend, 0.0);
        budget.enforce = true;
        router.usage_mut().set_budget(budget);

        let mut calls = 0u32;
        let call = |_request: CallRequest| {
            calls += 1;
            async { Ok(("hello".to_string(), ProviderObservation::default())) }
        };
        let result = execute(&mut router, "hi", 0.4, 512, call).await;
        assert!(result.is_err());
        assert_eq!(calls, 0, "the call must not be made");
        assert!(result.unwrap_err().to_string().contains("budget"));
    }

    #[tokio::test]
    async fn an_open_circuit_is_skipped() {
        let mut router = router_with(&["groq"]);
        router
            .breakers_mut()
            .on_failure("groq", FailureClass::Auth, xeloxy_core::now_ms(), "401");
        let mut calls = 0u32;
        let call = |_request: CallRequest| {
            calls += 1;
            async { Ok(("hello".to_string(), ProviderObservation::default())) }
        };
        let result = execute(&mut router, "hi", 0.4, 512, call).await;
        assert!(result.is_err());
        assert_eq!(calls, 0, "an open circuit must not be called");
    }

    #[tokio::test]
    async fn a_rejected_credential_moves_on_to_the_next_provider() {
        let mut router = router_with(&["groq", "cerebras"]);
        // The order the router picks is not fixed, so the first candidate is
        // the one that fails and the second one answers.
        let candidates =
            router.available_candidates(crate::classify::classify("hi"), xeloxy_core::now_ms());
        assert!(candidates.len() >= 2, "two providers are needed");
        let first = candidates[0].0.provider_id.clone();
        let second = candidates[1].0.provider_id.clone();

        let call = |request: CallRequest| {
            let first = first.clone();
            async move {
                if request.provider_id == first {
                    Err(ProviderError::from_status(
                        401,
                        "provider returned HTTP 401",
                    ))
                } else {
                    Ok((
                        "hello".to_string(),
                        ProviderObservation {
                            prompt_tokens: 10,
                            completion_tokens: 20,
                            total_tokens: 30,
                            latency_ms: 90,
                            ttft_ms: None,
                        },
                    ))
                }
            }
        };
        let result = execute(&mut router, "hi", 0.4, 512, call).await;
        assert!(result.is_ok(), "{:?}", result.err());
        let call = result.expect("the second provider answered");
        assert_eq!(call.provider_id, second);
        assert_eq!(call.attempts.len(), 2, "both attempts are recorded");

        // The failed provider is now open, so it is not offered again.
        assert!(router.breakers().open_providers().contains(&first));
        let summary = router.usage().summary();
        assert_eq!(summary.calls, 2);
        assert_eq!(summary.successes, 1);
        assert_eq!(summary.failures, 1);
    }

    #[tokio::test]
    async fn the_cost_is_taken_from_the_price_table() {
        let mut router = router_with(&["groq"]);
        let call = |_request: CallRequest| async {
            Ok((
                "hello".to_string(),
                ProviderObservation {
                    prompt_tokens: 1_000_000,
                    completion_tokens: 1_000_000,
                    total_tokens: 2_000_000,
                    latency_ms: 10,
                    ttft_ms: None,
                },
            ))
        };
        execute(&mut router, "hi", 0.4, 512, call)
            .await
            .expect("the call succeeds");
        let summary = router.usage().summary();
        // groq/llama-3.3-70b costs 0.59 in and 0.79 out per million tokens.
        let spend = summary.estimated_spend_usd.expect("the price is known");
        assert!((spend - 1.38).abs() < 0.0001, "the spend reads {spend}");
        assert_eq!(summary.priced_calls, 1);
        assert_eq!(summary.unpriced_calls, 0);
    }
}
