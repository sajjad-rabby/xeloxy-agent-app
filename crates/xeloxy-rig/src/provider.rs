//! Building a Rig model from a XELOXY provider definition.
//!
//! XELOXY keeps its own provider directory, its own key vault and its own
//! routing. The Rig adapter does not introduce a second directory: it reads
//! the provider and model the router already selected, takes the key from the
//! vault, and hands Rig a model that speaks the provider's own wire protocol.

use std::time::Duration;

use rig::completion::CompletionRequest;
use rig::driver::DynModel;
use rig::error::ProviderError;
use rig::operation::Completion;
use rig::providers::ollama::OllamaConfig;
use rig::providers::openai::OpenAIConfig;

use xeloxy_core::{ApiStyle, ModelDefinition, ProviderDefinition};

use crate::error::RigError;

/// How long a provider readiness request may take before it is failed.
pub const PROBE_TIMEOUT: Duration = Duration::from_secs(15);

/// Build the Rig model for a provider and model XELOXY already knows about.
///
/// The key is the one the vault holds for the provider. It is handed to Rig
/// as a redacted secret and is never written to a log or a telemetry record.
pub fn build_model(
    provider: &ProviderDefinition,
    model: &ModelDefinition,
    api_key: Option<&str>,
) -> Result<DynModel<Completion>, RigError> {
    match provider.api_style {
        ApiStyle::OpenAiCompatible | ApiStyle::NvidiaNim => {
            let key = api_key.ok_or_else(|| RigError::MissingApiKey {
                provider: provider.id.clone(),
            })?;
            let client = OpenAIConfig::new(key)
                .with_base_url(provider.base_url.clone())
                .client();
            Ok(client.chat(model.model.clone()).erase())
        }
        ApiStyle::Ollama => {
            let mut config = OllamaConfig::new().with_base_url(provider.base_url.clone());
            if let Some(key) = api_key {
                config = config.with_api_key(key);
            }
            Ok(config.client().completion(model.model.clone()).erase())
        }
        other => Err(RigError::UnsupportedApiStyle {
            provider: provider.id.clone(),
            style: format!("{other:?}"),
        }),
    }
}

/// Prove that a Rig model can reach its provider with a real request.
///
/// Configuration alone only says which provider Rig would use. This sends
/// one tiny completion through the same model path a chat run uses, so a
/// successful result is evidence that the provider can serve the request.
pub async fn probe_model(model: &DynModel<Completion>) -> Result<(), RigError> {
    let request = CompletionRequest::new("Reply with the single word OK.");
    match tokio::time::timeout(PROBE_TIMEOUT, model.call(request)).await {
        Ok(Ok(_response)) => Ok(()),
        Ok(Err(error)) => Err(RigError::ProbeFailed {
            reason: provider_failure_reason(&error),
        }),
        Err(_elapsed) => Err(RigError::ProbeTimedOut {
            seconds: PROBE_TIMEOUT.as_secs(),
        }),
    }
}

/// A short, non-secret reason for a failed provider request.
///
/// Provider response bodies are deliberately not copied into the readiness
/// report. The status code and the normalized error kind are enough to tell
/// the person whether to check the key, the endpoint, or the provider.
fn provider_failure_reason(error: &ProviderError) -> String {
    if matches!(error, ProviderError::InvalidAuthentication(_)) {
        return "the provider rejected the API key".to_string();
    }
    if let Some(status) = error.provider_response_status() {
        return format!("the provider returned HTTP {status}");
    }
    format!("the provider request failed ({})", error.kind().code())
}

/// Whether the adapter can speak a provider's wire protocol at all.
pub fn supports(provider: &ProviderDefinition) -> bool {
    matches!(
        provider.api_style,
        ApiStyle::OpenAiCompatible | ApiStyle::NvidiaNim | ApiStyle::Ollama
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use rig::test_utils::{MockCompletionModel, MockTurn};
    use xeloxy_core::ProviderKind;

    fn provider(style: ApiStyle) -> ProviderDefinition {
        ProviderDefinition {
            id: "test-provider".to_string(),
            name: "Test Provider".to_string(),
            kind: ProviderKind::Cloud,
            base_url: "https://example.invalid/v1".to_string(),
            env_key: Some("TEST_API_KEY".to_string()),
            api_style: style,
            docs_url: None,
            priority: 1,
            tags: Vec::new(),
            supports_vision: false,
            supports_tools: true,
            supports_streaming: true,
            local: false,
            voice_capable: false,
        }
    }

    fn model() -> ModelDefinition {
        ModelDefinition {
            id: "test-provider/test-model".to_string(),
            provider_id: "test-provider".to_string(),
            model: "test-model".to_string(),
            display_name: "Test Model".to_string(),
            context_window: 8192,
            cost_tier: xeloxy_core::CostTier::Free,
            ttft_ms: 100,
            capabilities: Vec::new(),
            effort_levels: Vec::new(),
            voice_capable: false,
            tts_capable: false,
            stt_capable: false,
            local: false,
        }
    }

    #[test]
    fn an_openai_compatible_provider_builds_a_model() {
        let built = build_model(
            &provider(ApiStyle::OpenAiCompatible),
            &model(),
            Some("secret-key"),
        );
        assert!(built.is_ok());
    }

    #[test]
    fn a_provider_without_a_key_is_refused() {
        let err = build_model(&provider(ApiStyle::OpenAiCompatible), &model(), None).unwrap_err();
        assert!(matches!(err, RigError::MissingApiKey { .. }));
    }

    #[test]
    fn an_unsupported_wire_protocol_is_reported() {
        let err = build_model(&provider(ApiStyle::Anthropic), &model(), Some("key")).unwrap_err();
        assert!(matches!(err, RigError::UnsupportedApiStyle { .. }));
        assert!(!supports(&provider(ApiStyle::Anthropic)));
    }

    #[tokio::test]
    async fn a_successful_completion_proves_that_the_provider_can_serve() {
        let model = MockCompletionModel::from_turns([MockTurn::text("OK")]).erase();

        let result = probe_model(&model).await;

        assert!(result.is_ok(), "the provider request succeeds: {result:?}");
    }

    #[tokio::test]
    async fn a_failed_provider_completion_is_reported_as_not_ready() {
        let model = MockCompletionModel::from_turns([MockTurn::error("boom")]).erase();

        let result = probe_model(&model).await;

        assert!(
            matches!(result, Err(RigError::ProbeFailed { .. })),
            "the provider failure is explicit: {result:?}"
        );
    }
}
