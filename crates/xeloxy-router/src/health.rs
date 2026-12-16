//! Live provider health probes.

use std::time::Instant;

use xeloxy_core::{now_ms, ApiStyle, HealthReport, HealthState, ProviderDefinition, ProviderKind};

use crate::catalog::{is_placeholder_base_url, placeholder_base_url_error};

/// Cheap availability probes for provider endpoints.
#[derive(Debug, Default, Clone)]
pub struct HealthChecker {
    http: reqwest::Client,
}

impl HealthChecker {
    pub fn new() -> Self {
        let http = reqwest::Client::builder()
            .timeout(std::time::Duration::from_secs(5))
            .build()
            .unwrap_or_default();
        Self { http }
    }

    /// Probe one provider. Never panics; always returns a report.
    pub async fn probe(&self, def: &ProviderDefinition, api_key: Option<&str>) -> HealthReport {
        if def.is_local() && def.kind == ProviderKind::Local && def.base_url.starts_with("local://")
        {
            // Pure local engines (Kokoro, Piper, ...) have no HTTP endpoint.
            return HealthReport {
                provider_id: def.id.clone(),
                state: HealthState::Unknown,
                latency_ms: None,
                checked_at_ms: now_ms(),
                detail: Some("local engine without HTTP endpoint".into()),
            };
        }

        if is_placeholder_base_url(&def.base_url) {
            // Never probe a template host with a real credential.
            return HealthReport {
                provider_id: def.id.clone(),
                state: HealthState::Unknown,
                latency_ms: None,
                checked_at_ms: now_ms(),
                detail: Some(placeholder_base_url_error(&def.id, &def.base_url)),
            };
        }

        let url = probe_url(def);
        let mut request = self.http.get(&url);
        if let Some(key) = api_key {
            // Header only, in the shape the provider expects; a key in a
            // URL would leak through error messages and logs.
            request = match def.api_style {
                ApiStyle::Anthropic => request
                    .header("x-api-key", key)
                    .header("anthropic-version", "2023-06-01"),
                ApiStyle::Gemini => request.header("x-goog-api-key", key),
                _ => request.header("Authorization", format!("Bearer {key}")),
            };
        }

        let started = Instant::now();
        let outcome = request.send().await;
        let latency_ms = started.elapsed().as_millis() as u32;

        match outcome {
            Ok(response) => {
                let status = response.status().as_u16();
                let state = match status {
                    200..=299 => HealthState::Healthy,
                    401 | 403 => HealthState::Unauthorized,
                    429 => HealthState::RateLimited,
                    500..=599 => HealthState::Unhealthy,
                    _ => HealthState::Degraded,
                };
                HealthReport {
                    provider_id: def.id.clone(),
                    state,
                    latency_ms: Some(latency_ms),
                    checked_at_ms: now_ms(),
                    detail: Some(format!("HTTP {status}")),
                }
            }
            Err(err) => HealthReport {
                provider_id: def.id.clone(),
                state: HealthState::Degraded,
                latency_ms: Some(latency_ms),
                checked_at_ms: now_ms(),
                detail: Some(truncate_error(&err.without_url().to_string())),
            },
        }
    }
}

fn probe_url(def: &ProviderDefinition) -> String {
    let base = def.base_url.trim_end_matches('/');
    match def.api_style {
        xeloxy_core::ApiStyle::Ollama => base.trim_end_matches("/v1").to_string(),
        _ => format!("{base}/models"),
    }
}

fn truncate_error(message: &str) -> String {
    message.chars().take(160).collect()
}
