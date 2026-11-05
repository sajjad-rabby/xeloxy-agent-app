//! Failure classification and circuit breaking.
//!
//! A provider can fail for very different reasons, and they need different
//! answers. A rejected credential is not a quota problem: retrying it wastes
//! time and failing over hides the fact that the key needs replacing. A
//! billing stop is account-scoped. A rate limit is transient and worth
//! waiting out. A server error or a timeout is worth one bounded retry and
//! then a failover. Each of those gets its own policy here, and a circuit
//! breaker keeps a provider that is genuinely down from being tried on every
//! single request.

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};

/// Why a provider call failed.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum FailureClass {
    /// The provider rejected the credentials (HTTP 401).
    Auth,
    /// The account is out of credit (HTTP 402).
    Billing,
    /// The provider asked us to slow down (HTTP 429).
    RateLimited,
    /// The provider failed on its side (HTTP 5xx).
    ServerError,
    /// The request timed out.
    Timeout,
    /// The request never reached the provider.
    Network,
    /// Anything else.
    Other,
}

impl FailureClass {
    /// Classify an HTTP status.
    pub fn from_status(status: u16) -> Option<Self> {
        match status {
            401 => Some(FailureClass::Auth),
            402 => Some(FailureClass::Billing),
            408 => Some(FailureClass::Timeout),
            425 | 429 => Some(FailureClass::RateLimited),
            500..=599 => Some(FailureClass::ServerError),
            _ => None,
        }
    }

    /// Classify a transport error message.
    ///
    /// `reqwest` reports a timeout as an error whose source is a timeout, but
    /// the message is the only thing available at this layer, so the common
    /// shapes are matched.
    pub fn from_transport_error(message: &str) -> Self {
        let lowered = message.to_ascii_lowercase();
        if lowered.contains("timed out") || lowered.contains("timeout") {
            FailureClass::Timeout
        } else if lowered.contains("connection") || lowered.contains("dns") {
            FailureClass::Network
        } else {
            FailureClass::Other
        }
    }

    /// Whether the same provider may be tried again.
    ///
    /// A rejected credential and an exhausted balance are not fixed by
    /// trying again, so they are never retried against the same provider.
    pub fn retry_same_provider(&self) -> bool {
        matches!(
            self,
            FailureClass::RateLimited
                | FailureClass::ServerError
                | FailureClass::Timeout
                | FailureClass::Network
        )
    }

    /// Whether another provider may take the call.
    ///
    /// Every failure class allows a failover: a different provider has its
    /// own credentials and its own balance. What differs is whether the
    /// failing provider is retried first.
    pub fn allow_failover(&self) -> bool {
        true
    }

    /// Whether the failure opens the provider's circuit straight away.
    ///
    /// A rejected credential or an exhausted balance will not fix itself, so
    /// the provider is taken out of rotation until the user changes
    /// something. The transient classes only open the circuit once the
    /// failure threshold is reached.
    pub fn opens_circuit_immediately(&self) -> bool {
        matches!(self, FailureClass::Auth | FailureClass::Billing)
    }

    pub fn as_str(&self) -> &'static str {
        match self {
            FailureClass::Auth => "auth",
            FailureClass::Billing => "billing",
            FailureClass::RateLimited => "rate-limited",
            FailureClass::ServerError => "server-error",
            FailureClass::Timeout => "timeout",
            FailureClass::Network => "network",
            FailureClass::Other => "other",
        }
    }

    /// A sentence explaining what the failure means.
    pub fn explain(&self) -> &'static str {
        match self {
            FailureClass::Auth => {
                "the provider rejected the credentials; the key needs to be replaced, so this \
                 provider was not tried again"
            }
            FailureClass::Billing => {
                "the account is out of credit; the provider was not tried again"
            }
            FailureClass::RateLimited => {
                "the provider asked us to slow down; the call was retried after a pause"
            }
            FailureClass::ServerError => {
                "the provider failed on its side; the call was retried once before failing over"
            }
            FailureClass::Timeout => {
                "the provider did not answer in time; the call was retried once before failing over"
            }
            FailureClass::Network => {
                "the provider could not be reached; the call was retried once before failing over"
            }
            FailureClass::Other => "the provider call failed",
        }
    }
}

/// The state of one provider's circuit.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum CircuitState {
    /// Calls flow normally.
    Closed,
    /// Calls are refused until the cooldown passes.
    Open,
    /// One probe call is allowed to test whether the provider recovered.
    HalfOpen,
}

impl CircuitState {
    pub fn as_str(&self) -> &'static str {
        match self {
            CircuitState::Closed => "closed",
            CircuitState::Open => "open",
            CircuitState::HalfOpen => "half-open",
        }
    }
}

/// One provider's circuit breaker.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct CircuitBreaker {
    pub provider_id: String,
    pub state: CircuitState,
    pub consecutive_failures: u32,
    pub consecutive_successes: u32,
    /// Unix milliseconds when the circuit opened.
    pub opened_at_ms: u64,
    /// How long the circuit stays open before a probe is allowed.
    pub cooldown_ms: u64,
    /// How many consecutive failures open the circuit.
    pub threshold: u32,
    /// The class of the last failure.
    pub last_failure: Option<FailureClass>,
    /// The message of the last failure.
    pub last_error: Option<String>,
    /// Whether a half-open probe is already in flight.
    pub probe_in_flight: bool,
}

impl CircuitBreaker {
    /// A closed breaker for one provider.
    pub fn new(provider_id: impl Into<String>) -> Self {
        Self {
            provider_id: provider_id.into(),
            state: CircuitState::Closed,
            consecutive_failures: 0,
            consecutive_successes: 0,
            opened_at_ms: 0,
            cooldown_ms: 30_000,
            threshold: 3,
            last_failure: None,
            last_error: None,
            probe_in_flight: false,
        }
    }

    /// Whether a call may be made to this provider now.
    ///
    /// This is a pure check: it does not reserve a probe slot. Use it when
    /// deciding where to route, and use [`CircuitBreaker::begin_request`]
    /// when the call is actually made.
    pub fn is_available(&self, now_ms: u64) -> bool {
        match self.state {
            CircuitState::Closed => true,
            CircuitState::Open => now_ms.saturating_sub(self.opened_at_ms) >= self.cooldown_ms,
            CircuitState::HalfOpen => !self.probe_in_flight,
        }
    }

    /// Reserve the right to make a call.
    ///
    /// An open circuit becomes half-open once the cooldown has passed, and
    /// then allows exactly one probe.
    pub fn begin_request(&mut self, now_ms: u64) -> bool {
        match self.state {
            CircuitState::Closed => true,
            CircuitState::Open => {
                if now_ms.saturating_sub(self.opened_at_ms) >= self.cooldown_ms {
                    self.state = CircuitState::HalfOpen;
                    self.probe_in_flight = false;
                } else {
                    return false;
                }
                if self.probe_in_flight {
                    return false;
                }
                self.probe_in_flight = true;
                true
            }
            CircuitState::HalfOpen => {
                if self.probe_in_flight {
                    return false;
                }
                self.probe_in_flight = true;
                true
            }
        }
    }

    /// Whether a call may be made to this provider now.
    ///
    /// An open circuit becomes half-open once the cooldown has passed, and
    /// then allows exactly one probe.
    pub fn allows_request(&mut self, now_ms: u64) -> bool {
        self.begin_request(now_ms)
    }

    /// Record a successful call.
    pub fn on_success(&mut self, now_ms: u64) {
        self.consecutive_failures = 0;
        self.consecutive_successes += 1;
        self.probe_in_flight = false;
        self.last_failure = None;
        self.last_error = None;
        if self.state != CircuitState::Closed {
            self.state = CircuitState::Closed;
            self.opened_at_ms = 0;
        }
        let _ = now_ms;
    }

    /// Record a failed call.
    pub fn on_failure(&mut self, class: FailureClass, now_ms: u64, message: impl Into<String>) {
        self.consecutive_failures += 1;
        self.consecutive_successes = 0;
        self.probe_in_flight = false;
        self.last_failure = Some(class);
        self.last_error = Some(message.into());

        let should_open = class.opens_circuit_immediately()
            || (self.consecutive_failures >= self.threshold
                && matches!(
                    class,
                    FailureClass::ServerError
                        | FailureClass::Timeout
                        | FailureClass::Network
                        | FailureClass::RateLimited
                ));
        if should_open {
            self.state = CircuitState::Open;
            self.opened_at_ms = now_ms;
        }
    }

    /// Close the circuit and clear the counters.
    ///
    /// Called when the user changes the provider's credentials, because the
    /// reason the circuit opened may no longer hold.
    pub fn reset(&mut self) {
        self.state = CircuitState::Closed;
        self.consecutive_failures = 0;
        self.consecutive_successes = 0;
        self.opened_at_ms = 0;
        self.probe_in_flight = false;
        self.last_failure = None;
        self.last_error = None;
    }

    /// Why the circuit is in its current state, in one sentence.
    pub fn reason(&self) -> Option<String> {
        match self.state {
            CircuitState::Closed => None,
            CircuitState::Open => Some(match self.last_failure {
                Some(class) => format!("{} — {}", class.as_str(), class.explain()),
                None => "the provider is not answering".to_string(),
            }),
            CircuitState::HalfOpen => Some("one probe call is allowed to test recovery".into()),
        }
    }
}

/// The breakers for every provider.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct BreakerRegistry {
    pub breakers: BTreeMap<String, CircuitBreaker>,
}

impl BreakerRegistry {
    pub fn new() -> Self {
        Self::default()
    }

    /// The breaker for one provider, created on first use.
    pub fn breaker_mut(&mut self, provider_id: &str) -> &mut CircuitBreaker {
        self.breakers
            .entry(provider_id.to_string())
            .or_insert_with(|| CircuitBreaker::new(provider_id))
    }

    /// The breaker for one provider, if it exists.
    pub fn breaker(&self, provider_id: &str) -> Option<&CircuitBreaker> {
        self.breakers.get(provider_id)
    }

    /// Whether a call may be made to this provider now.
    pub fn allows_request(&mut self, provider_id: &str, now_ms: u64) -> bool {
        self.breaker_mut(provider_id).begin_request(now_ms)
    }

    /// Whether a provider is available, without reserving a probe slot.
    pub fn is_available(&self, provider_id: &str, now_ms: u64) -> bool {
        match self.breaker(provider_id) {
            Some(breaker) => breaker.is_available(now_ms),
            None => true,
        }
    }

    /// Record a successful call.
    pub fn on_success(&mut self, provider_id: &str, now_ms: u64) {
        self.breaker_mut(provider_id).on_success(now_ms);
    }

    /// Record a failed call.
    pub fn on_failure(
        &mut self,
        provider_id: &str,
        class: FailureClass,
        now_ms: u64,
        message: impl Into<String>,
    ) {
        self.breaker_mut(provider_id)
            .on_failure(class, now_ms, message);
    }

    /// Close the circuit for one provider.
    pub fn reset(&mut self, provider_id: &str) {
        self.breaker_mut(provider_id).reset();
    }

    /// Close every circuit.
    pub fn reset_all(&mut self) {
        for breaker in self.breakers.values_mut() {
            breaker.reset();
        }
    }

    /// The providers whose circuits are open.
    pub fn open_providers(&self) -> Vec<String> {
        self.breakers
            .iter()
            .filter(|(_, breaker)| breaker.state != CircuitState::Closed)
            .map(|(id, _)| id.clone())
            .collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn statuses_are_classified() {
        assert_eq!(FailureClass::from_status(401), Some(FailureClass::Auth));
        assert_eq!(FailureClass::from_status(402), Some(FailureClass::Billing));
        assert_eq!(
            FailureClass::from_status(429),
            Some(FailureClass::RateLimited)
        );
        assert_eq!(
            FailureClass::from_status(503),
            Some(FailureClass::ServerError)
        );
        assert_eq!(FailureClass::from_status(200), None);
    }

    #[test]
    fn a_rejected_credential_is_not_retried() {
        assert!(!FailureClass::Auth.retry_same_provider());
        assert!(!FailureClass::Billing.retry_same_provider());
        assert!(FailureClass::RateLimited.retry_same_provider());
        assert!(FailureClass::ServerError.retry_same_provider());
        assert!(FailureClass::Timeout.retry_same_provider());
    }

    #[test]
    fn a_rejected_credential_opens_the_circuit_at_once() {
        let mut breaker = CircuitBreaker::new("openai");
        breaker.on_failure(FailureClass::Auth, 1_000, "401");
        assert_eq!(breaker.state, CircuitState::Open);
        assert!(!breaker.allows_request(1_100));
    }

    #[test]
    fn a_transient_failure_needs_the_threshold() {
        let mut breaker = CircuitBreaker::new("groq");
        breaker.on_failure(FailureClass::ServerError, 1_000, "500");
        assert_eq!(breaker.state, CircuitState::Closed);
        breaker.on_failure(FailureClass::ServerError, 1_100, "500");
        assert_eq!(breaker.state, CircuitState::Closed);
        breaker.on_failure(FailureClass::ServerError, 1_200, "500");
        assert_eq!(breaker.state, CircuitState::Open);
    }

    #[test]
    fn an_open_circuit_allows_one_probe_after_the_cooldown() {
        let mut breaker = CircuitBreaker::new("groq");
        breaker.cooldown_ms = 1_000;
        breaker.on_failure(FailureClass::ServerError, 0, "500");
        breaker.on_failure(FailureClass::ServerError, 1, "500");
        breaker.on_failure(FailureClass::ServerError, 2, "500");
        assert_eq!(breaker.state, CircuitState::Open);

        assert!(!breaker.allows_request(500));
        assert!(breaker.allows_request(1_500));
        assert_eq!(breaker.state, CircuitState::HalfOpen);
        assert!(
            !breaker.allows_request(1_500),
            "only one probe may be in flight"
        );
    }

    #[test]
    fn a_successful_probe_closes_the_circuit() {
        let mut breaker = CircuitBreaker::new("groq");
        breaker.cooldown_ms = 0;
        breaker.on_failure(FailureClass::ServerError, 0, "500");
        breaker.on_failure(FailureClass::ServerError, 1, "500");
        breaker.on_failure(FailureClass::ServerError, 2, "500");
        assert!(breaker.allows_request(10));
        breaker.on_success(11);
        assert_eq!(breaker.state, CircuitState::Closed);
        assert_eq!(breaker.consecutive_failures, 0);
    }

    #[test]
    fn a_reset_clears_an_auth_failure() {
        let mut registry = BreakerRegistry::new();
        registry.on_failure("openai", FailureClass::Auth, 1_000, "401");
        assert!(registry.open_providers().contains(&"openai".to_string()));
        registry.reset("openai");
        assert!(registry.open_providers().is_empty());
        assert!(registry.allows_request("openai", 1_001));
    }

    #[test]
    fn a_transport_timeout_is_recognised() {
        assert_eq!(
            FailureClass::from_transport_error("operation timed out"),
            FailureClass::Timeout
        );
        assert_eq!(
            FailureClass::from_transport_error("dns error"),
            FailureClass::Network
        );
    }
}
