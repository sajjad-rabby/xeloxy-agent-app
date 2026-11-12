//! The reasoning-effort levels a provider documents.
//!
//! A model only gets an effort control when its provider names the levels.
//! The names come from the provider's own documentation, so the vocabulary
//! in the interface is the provider's vocabulary.
//!
//! These values are a catalogue: they say what the provider documents, not
//! what a live call proved. A level is marked verified only after a request
//! with it has been accepted. The sources are recorded with the date they
//! were read, so a stale entry can be found.

use serde::Serialize;

/// The date the sources below were read.
pub const SOURCE_DATE: &str = "2026-11-12";

/// The levels of one family, with the place they were read.
#[derive(Debug, Clone, Copy, Serialize)]
pub struct DocumentedEffort {
    /// The level names, from the lowest to the highest.
    pub levels: &'static [&'static str],
    /// Where the levels are documented.
    pub source: &'static str,
}

/// The documented levels of every family that has them.
///
/// A family that is not in this table documents no effort levels, and its
/// models get no effort control at all.
const FAMILIES: &[(&str, &[&str], &str)] = &[
    (
        "openai",
        &["none", "minimal", "low", "medium", "high", "xhigh", "max"],
        "https://developers.openai.com/api/docs/guides/reasoning",
    ),
    (
        "anthropic",
        &["low", "medium", "high", "xhigh", "max"],
        "https://platform.claude.com/docs/en/build-with-claude/effort",
    ),
    (
        "google",
        &["minimal", "low", "medium", "high"],
        "https://ai.google.dev/gemini-api/docs/thinking",
    ),
    (
        "deepseek",
        &["none", "low", "high", "max"],
        "https://api-docs.deepseek.com/api/create-chat-completion",
    ),
    (
        "groq",
        &["none", "default", "low", "medium", "high", "xhigh"],
        "https://console.groq.com/docs/reasoning",
    ),
    (
        "xai",
        &["none", "low", "medium", "high", "xhigh"],
        "https://docs.x.ai/developers/model-capabilities/text/reasoning",
    ),
    (
        "mistral",
        &["none", "minimal", "low", "medium", "high", "xhigh", "max"],
        "https://docs.mistral.ai/inference/conversations/reasoning",
    ),
    (
        "cohere",
        &["none", "high"],
        "https://docs.cohere.com/docs/compatibility-api",
    ),
    (
        "together",
        &["low", "medium", "high"],
        "https://docs.together.ai/docs/inference/chat/reasoning",
    ),
    (
        "fireworks",
        &["none", "low", "medium", "high", "xhigh", "max"],
        "https://docs.fireworks.ai/guides/reasoning",
    ),
    (
        "meta",
        &["minimal", "low", "medium", "high", "xhigh", "max"],
        "https://dev.meta.ai/docs/reasoning",
    ),
    (
        "nvidia",
        &["low", "medium", "high"],
        "https://docs.nvidia.com/nim/large-language-models/latest/reasoning-model.html",
    ),
];

/// The models that document no effort levels, by family.
///
/// The families that are missing from this table are the ones whose models
/// have no effort control.
const WITHOUT_LEVELS: &[(&str, &str)] = &[
    ("ai21", "the Jamba chat API has no effort parameter"),
    (
        "llama4",
        "the Llama 4 model cards document no thinking mode",
    ),
];

/// The levels a provider documents for a model.
///
/// The model name is matched by family prefix, because the provider decides
/// the ladder per model and the families share a shape.
pub fn documented_levels(provider_id: &str, model_name: &str) -> Option<DocumentedEffort> {
    let family = family_of(provider_id, model_name)?;

    if let Some((_, reason)) = WITHOUT_LEVELS.iter().find(|(name, _)| *name == family) {
        let _ = reason;
        return None;
    }

    let (_, levels, source) = FAMILIES.iter().find(|(name, _, _)| *name == family)?;
    Some(DocumentedEffort { levels, source })
}

/// The family a provider belongs to for the effort vocabulary.
fn family_of(provider_id: &str, model_name: &str) -> Option<&'static str> {
    let name = model_name.to_ascii_lowercase();

    /* A model that documents no effort levels wins over the provider it
    happens to be hosted on. */
    if name.starts_with("llama-4") || name.starts_with("llama4") {
        return Some("llama4");
    }

    let direct = match provider_id {
        "openai" | "openai-compatible" => "openai",
        "anthropic" => "anthropic",
        "google" | "gemini" => "google",
        "deepseek" => "deepseek",
        "groq" => "groq",
        "xai" | "grok" => "xai",
        "mistral" => "mistral",
        "cohere" => "cohere",
        "together" => "together",
        "fireworks" => "fireworks",
        "meta" => "meta",
        "nvidia-nim" | "nvidia" => "nvidia",
        "ai21" => "ai21",
        _ => "",
    };
    if !direct.is_empty() {
        return Some(direct);
    }

    /* A local runtime names its models after the family they come from. */
    if name.starts_with("gpt-oss") || name.starts_with("gpt-5") || name.starts_with("gpt-6") {
        return Some("openai");
    }
    if name.starts_with("claude")
        || name.starts_with("opus")
        || name.starts_with("sonnet")
        || name.starts_with("haiku")
    {
        return Some("anthropic");
    }
    if name.starts_with("gemini") {
        return Some("google");
    }
    if name.starts_with("deepseek") {
        return Some("deepseek");
    }
    if name.starts_with("qwen3") {
        return Some("openai");
    }
    if name.starts_with("kimi") || name.starts_with("glm") {
        return Some("mistral");
    }
    if name.starts_with("muse") {
        return Some("meta");
    }
    if name.starts_with("nemotron") {
        return Some("nvidia");
    }
    None
}

/// The date the sources were read, for the interface.
pub fn source_date() -> &'static str {
    SOURCE_DATE
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_documented_family_offers_its_levels() {
        let levels = documented_levels("anthropic", "claude-opus-4-6").expect("levels");
        assert_eq!(levels.levels, &["low", "medium", "high", "xhigh", "max"]);
        assert!(levels.source.starts_with("https://"));
    }

    #[test]
    fn a_family_without_levels_offers_none() {
        assert!(documented_levels("ai21", "jamba-large").is_none());
        assert!(documented_levels("nvidia-nim", "llama-4-scout").is_none());
    }

    #[test]
    fn a_local_model_is_matched_by_its_family() {
        let levels = documented_levels("ollama", "gpt-oss:120b").expect("levels");
        assert!(levels.levels.contains(&"medium"));
    }

    #[test]
    fn an_unknown_model_offers_nothing_rather_than_a_guess() {
        assert!(documented_levels("some-new-provider", "some-model").is_none());
    }

    #[test]
    fn the_source_date_is_recorded() {
        assert_eq!(source_date(), "2026-11-12");
    }
}
