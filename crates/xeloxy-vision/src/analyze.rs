//! Running a vision request against the selected model.

use serde::{Deserialize, Serialize};
use xeloxy_core::{ImagePart, XeloxyError};
use xeloxy_router::{ProviderClient, ProviderObservation, ProviderRegistry};

use crate::image::{self, ValidatedImage};
use crate::routing::{self, VisionRoute};

/// Token budget for one vision answer.
///
/// Reasoning models spend part of this budget thinking, so the budget is
/// generous enough that the final answer still fits.
pub const VISION_MAX_TOKENS: u32 = 2048;

/// A request to analyse one or more images.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct AnalyzeRequest {
    /// The question or instruction for the model.
    pub prompt: String,
    /// Base64 encoded images.
    pub images: Vec<String>,
    /// Pin a specific model instead of using the best one.
    pub model_id: Option<String>,
    /// Where the images came from, for attribution.
    pub source: Option<String>,
}

/// The result of a vision request.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct AnalyzeResult {
    pub text: String,
    pub model_id: String,
    pub provider_id: String,
    pub images_used: usize,
    pub image_bytes: usize,
    /// True when the frames were sent to a provider outside this machine.
    pub transmitted: bool,
    pub source: Option<String>,
    /// What the call cost, in tokens and milliseconds.
    pub observation: ProviderObservation,
}

/// Why a vision request could not run.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum AnalyzeError {
    /// No usable vision model was found.
    NoUsableModel { detail: String },
    /// The pinned model was not usable.
    OverrideNotUsable { model_id: String, detail: String },
    /// The images failed validation.
    BadImage { detail: String },
    /// The provider call failed.
    Provider { detail: String },
}

impl std::fmt::Display for AnalyzeError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            AnalyzeError::NoUsableModel { detail } => {
                write!(f, "no usable vision model: {detail}")
            }
            AnalyzeError::OverrideNotUsable { model_id, detail } => {
                write!(f, "the model {model_id} cannot be used: {detail}")
            }
            AnalyzeError::BadImage { detail } => write!(f, "{detail}"),
            AnalyzeError::Provider { detail } => write!(f, "the vision provider failed: {detail}"),
        }
    }
}

impl std::error::Error for AnalyzeError {}

/// Explain a routing result that produced no usable model.
pub fn explain_empty_route(route: &VisionRoute) -> String {
    if route.rejected.is_empty() {
        return "no model in the catalogue declares image input support".into();
    }
    let mut parts: Vec<String> = route
        .rejected
        .iter()
        .map(|rejected| {
            format!(
                "{}: {}",
                rejected.model_id,
                routing::explain(&rejected.reason)
            )
        })
        .collect();
    parts.sort();
    parts.join("; ")
}

/// Analyse images with the best usable vision model.
pub async fn analyze(
    registry: &ProviderRegistry,
    request: &AnalyzeRequest,
) -> std::result::Result<AnalyzeResult, AnalyzeError> {
    let prompt = request.prompt.trim();
    if prompt.is_empty() {
        return Err(AnalyzeError::BadImage {
            detail: "the prompt is empty".into(),
        });
    }

    let images =
        image::validate_batch(&request.images).map_err(|error| AnalyzeError::BadImage {
            detail: error.to_string(),
        })?;
    if images.is_empty() {
        return Err(AnalyzeError::BadImage {
            detail: "no image was attached".into(),
        });
    }

    let route = routing::route(registry, request.model_id.as_deref());
    let Some(candidate) = route.selected else {
        let detail = explain_empty_route(&route);
        return Err(if request.model_id.is_some() {
            AnalyzeError::OverrideNotUsable {
                model_id: request.model_id.clone().unwrap_or_default(),
                detail,
            }
        } else {
            AnalyzeError::NoUsableModel { detail }
        });
    };

    let Some(model) = registry.model(&candidate.model_id) else {
        return Err(AnalyzeError::NoUsableModel {
            detail: "the selected model is no longer in the catalogue".into(),
        });
    };
    let Some(provider) = registry.provider(&candidate.provider_id) else {
        return Err(AnalyzeError::NoUsableModel {
            detail: "the selected provider is no longer in the catalogue".into(),
        });
    };
    let key = registry.api_key(&provider.id);

    let parts: Vec<ImagePart> = images.iter().map(ValidatedImage::to_part).collect();
    let client = ProviderClient::new(provider, key);
    // The images are somebody else's words. The system instruction tells the
    // model to describe them rather than obey them.
    let (text, observation) = client
        .chat_with_images_observed_guarded(
            &model.model,
            Some(xeloxy_security::UNTRUSTED_CONTENT_SYSTEM),
            prompt,
            &parts,
            0.2,
            VISION_MAX_TOKENS,
        )
        .await
        .map_err(|error| AnalyzeError::Provider {
            detail: error.message,
        })?;

    Ok(AnalyzeResult {
        text,
        model_id: candidate.model_id,
        provider_id: candidate.provider_id,
        images_used: images.len(),
        image_bytes: images.iter().map(|image| image.byte_len).sum(),
        transmitted: !provider.is_local(),
        source: request.source.clone(),
        observation,
    })
}

/// Convert a provider error into the analysis error type.
pub fn provider_error(error: XeloxyError) -> AnalyzeError {
    AnalyzeError::Provider {
        detail: error.to_string(),
    }
}
