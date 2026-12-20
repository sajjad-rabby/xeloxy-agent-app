//! Spoken cadence shaping and voice brain selection.
//!
//! The voice brain is the conversational LLM that answers out loud. It is
//! picked from the connected, voice capable models in the provider registry,
//! preferring the lowest time to first token so the avatar feels responsive.

use xeloxy_core::{CostTier, ModelDefinition};
use xeloxy_router::ProviderRegistry;

/// Extend a base system prompt with the spoken cadence rules.
///
/// The result instructs the model to answer in one to three spoken sentences,
/// to avoid markdown, code fences, bullet lists and emoji spam, and to keep
/// any code in a separate silent channel instead of speaking it.
pub fn spoken_cadence_prompt(base_prompt: &str) -> String {
    let mut out = String::with_capacity(base_prompt.len() + 640);
    out.push_str(base_prompt.trim_end());
    out.push_str("\n\n");
    out.push_str(
        "SPOKEN CADENCE RULES (this answer will be read aloud by a speech engine):\n\
         - Answer in one to three spoken sentences. Never more.\n\
         - No markdown at all: no headings, no bullet lists, no tables, no bold or italic markers.\n\
         - No code fences and no inline code: keep any code in a separate silent channel and never speak it aloud.\n\
         - No emoji spam: at most one emoji, and only when it genuinely helps.\n\
         - Spell out numbers, units and symbols the way a person would say them.\n\
         - Prefer short, complete sentences that sound natural when spoken.",
    );
    out
}

/// Strip markdown so text is safe to feed to a speech engine.
///
/// Removes fenced code blocks (replaced with a spoken "code omitted"
/// placeholder), inline backticks, heading markers, bullet and numbered list
/// markers, bold and italic markers, and markdown links, then collapses all
/// whitespace.
pub fn strip_markdown_for_speech(text: &str) -> String {
    let unfenced = strip_code_fences(text);
    let mut lines: Vec<&str> = Vec::with_capacity(unfenced.lines().count());
    for line in unfenced.lines() {
        lines.push(strip_list_marker(strip_heading(line)));
    }
    let joined = lines.join(" ");
    let without_links = strip_links(&joined);
    let inline = strip_inline_markers(&without_links);
    inline.split_whitespace().collect::<Vec<_>>().join(" ")
}

/// Replace fenced code blocks with a spoken placeholder.
fn strip_code_fences(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut in_fence = false;
    for line in text.lines() {
        if line.trim_start().starts_with("```") {
            if in_fence {
                in_fence = false;
                out.push_str(" code omitted. ");
            } else {
                in_fence = true;
            }
            continue;
        }
        if in_fence {
            continue;
        }
        out.push_str(line);
        out.push('\n');
    }
    if in_fence {
        // Unterminated fence: the whole tail was code.
        out.push_str(" code omitted. ");
    }
    out
}

/// Remove leading heading markers (`#`, `##`, ...).
fn strip_heading(line: &str) -> &str {
    let trimmed = line.trim_start();
    if trimmed.starts_with('#') {
        trimmed.trim_start_matches('#').trim_start()
    } else {
        trimmed
    }
}

/// Remove leading bullet (`-`, `*`, `+`, `•`) and numbered list markers.
fn strip_list_marker(line: &str) -> &str {
    for marker in ["- ", "* ", "+ ", "• ", "> "] {
        if let Some(rest) = line.strip_prefix(marker) {
            return rest;
        }
    }
    // Numbered lists such as `12. ` or `3) `.
    if let Some(space) = line.find(' ') {
        let head = &line[..space];
        let digits = head.trim_end_matches(['.', ')']);
        if !head.is_empty() && !digits.is_empty() && digits.bytes().all(|b| b.is_ascii_digit()) {
            return line[space + 1..].trim_start();
        }
    }
    line
}

/// Replace `[label](url)` markdown links with just the label.
fn strip_links(input: &str) -> String {
    let mut out = String::with_capacity(input.len());
    let mut rest = input;
    while let Some(open) = rest.find('[') {
        out.push_str(&rest[..open]);
        let after_open = &rest[open + 1..];
        match after_open.find(']') {
            Some(close) => {
                let label = &after_open[..close];
                let after_close = &after_open[close + 1..];
                if after_close.starts_with('(') {
                    if let Some(end) = after_close.find(')') {
                        out.push_str(label);
                        rest = &after_close[end + 1..];
                        continue;
                    }
                }
                out.push('[');
                rest = after_open;
            }
            None => {
                out.push('[');
                rest = after_open;
            }
        }
    }
    out.push_str(rest);
    out
}

/// Remove bold, italic and inline code markers.
fn strip_inline_markers(input: &str) -> String {
    input
        .replace("**", "")
        .replace("__", "")
        .replace(['`', '*', '_'], "")
}

/// Rank a cost tier so it can be used inside an ordered tuple.
fn cost_rank(tier: CostTier) -> u8 {
    match tier {
        CostTier::Free => 0,
        CostTier::Low => 1,
        CostTier::Medium => 2,
        CostTier::High => 3,
    }
}

/// Pick the voice brain: the connected, voice capable model with the lowest
/// `ttft_ms`, tie broken by cost tier (cheapest first) then by model id.
pub fn select_voice_brain(registry: &ProviderRegistry) -> Option<ModelDefinition> {
    // Nemotron 3.5 Super VL answers conversation requests on the connected
    // NVIDIA account. Nemotron 3.5 Bolt is marked as the fastest voice
    // model, but its readiness request times out, so a call that used it
    // received no answer.
    if let Some(model) = registry.model("nvidia-nim/nemotron-3.5-super-vl") {
        if registry.is_connected(&model.provider_id) {
            return Some(model.clone());
        }
    }
    let mut best: Option<ModelDefinition> = None;
    for model in registry.models() {
        if !model.voice_capable || !registry.is_connected(&model.provider_id) {
            continue;
        }
        let candidate_key = (model.ttft_ms, cost_rank(model.cost_tier), model.id.as_str());
        let better = match &best {
            None => true,
            Some(current) => {
                candidate_key
                    < (
                        current.ttft_ms,
                        cost_rank(current.cost_tier),
                        current.id.as_str(),
                    )
            }
        };
        if better {
            best = Some(model.clone());
        }
    }
    best
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::test_support::synthetic_registry;
    use xeloxy_core::TaskClass;

    #[test]
    fn cadence_prompt_contains_key_constraints() {
        let prompt = spoken_cadence_prompt("You are XELOXY.");
        assert!(prompt.starts_with("You are XELOXY."));
        assert!(prompt.contains("one to three spoken sentences"));
        assert!(prompt.contains("No markdown"));
        assert!(prompt.contains("no bullet lists"));
        assert!(prompt.contains("No code fences"));
        assert!(prompt.contains("separate silent channel"));
        assert!(prompt.contains("No emoji spam"));
    }

    #[test]
    fn strip_markdown_removes_fences_bullets_bold_and_backticks() {
        let input = "# Plan\n\n- **first** item with `x` inline code\n\n```rust\nlet a = 1;\n```\n\nSee [docs](https://example.com) and Done.";
        let out = strip_markdown_for_speech(input);
        assert!(!out.contains('#'), "heading marker survived: {out}");
        assert!(!out.contains("**"), "bold marker survived: {out}");
        assert!(!out.contains('`'), "backtick survived: {out}");
        assert!(!out.contains("```"), "fence survived: {out}");
        assert!(!out.contains("- "), "bullet survived: {out}");
        assert!(!out.contains("https://"), "url survived: {out}");
        assert!(out.contains("code omitted"), "placeholder missing: {out}");
        assert!(out.contains("first item with x inline code"));
        assert!(out.contains("See docs"));
        assert!(out.ends_with("Done."));
    }

    #[test]
    fn strip_markdown_handles_unterminated_fence_and_plain_text() {
        let out = strip_markdown_for_speech("```python\nprint(1)");
        assert!(out.contains("code omitted"));
        assert_eq!(
            strip_markdown_for_speech("plain spoken text"),
            "plain spoken text"
        );
        assert_eq!(strip_markdown_for_speech(""), "");
        assert_eq!(
            strip_markdown_for_speech("1. numbered point"),
            "numbered point"
        );
    }

    #[test]
    fn select_voice_brain_prefers_lowest_ttft_connected_model() {
        let registry = synthetic_registry();
        let brain = select_voice_brain(&registry).expect("a brain should be selected");
        assert_eq!(brain.id, "fastbrain/flash-3.1");
        assert_eq!(brain.ttft_ms, 120);
        assert!(brain.voice_capable);
        assert!(brain.supports(TaskClass::VoiceConversation));
    }

    #[test]
    fn select_voice_brain_ignores_disconnected_providers() {
        let registry = synthetic_registry();
        // The disconnected provider hosts a 10 ms model that must never win.
        let brain = select_voice_brain(&registry).expect("a brain should be selected");
        assert_ne!(brain.provider_id, "ghost");
    }
}
