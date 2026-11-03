//! Heuristic task classifier. Pure, allocation-light, <5 ms on 10 KB prompts.

use xeloxy_core::TaskClass;

/// Classify a prompt into a [`TaskClass`] using keyword heuristics.
///
/// The checks run in specificity order; the first strong match wins.
pub fn classify(prompt: &str) -> TaskClass {
    let lower = prompt.to_ascii_lowercase();
    let words = word_set(&lower);

    // 1. Deep coding: code fences, code keywords, debugging vocabulary.
    if lower.contains("```")
        || lower.contains("fn ")
        || lower.contains("impl ")
        || lower.contains("cargo ")
        || lower.contains("panic!")
        || contains_any(
            &lower,
            &[
                "bug",
                "refactor",
                "compile",
                "stack trace",
                "unit test",
                "type error",
                "borrow checker",
                "segfault",
                "stacktrace",
            ],
        )
        || words.contains("debug")
    {
        return TaskClass::DeepCoding;
    }

    // 2. Voice conversation: the user wants spoken output.
    if contains_any(
        &lower,
        &[
            "voice",
            "speak",
            "talk",
            "say it",
            "out loud",
            "read aloud",
            "tell me verbally",
        ],
    ) {
        return TaskClass::VoiceConversation;
    }

    // 3. Architecture planning.
    if contains_any(
        &lower,
        &[
            "architecture",
            "system design",
            "roadmap",
            "design doc",
            "tech stack",
            "blueprint",
            "milestones",
        ],
    ) || words.contains("architect")
    {
        return TaskClass::ArchitecturePlanning;
    }

    // 4. Vision analysis.
    if contains_any(
        &lower,
        &[
            "image",
            "screenshot",
            "diagram",
            "look at",
            "photo",
            "picture",
            "mockup",
            "wireframe",
        ],
    ) {
        return TaskClass::VisionAnalysis;
    }

    // 5. Creative content.
    if contains_any(
        &lower,
        &[
            "write a",
            "story",
            "blog",
            "caption",
            "copy for",
            "slogan",
            "tagline",
            "newsletter",
            "poem",
            "script for",
        ],
    ) || words.contains("draft")
    {
        return TaskClass::CreativeContent;
    }

    // 6. Background memory.
    if contains_any(
        &lower,
        &[
            "remember",
            "memory",
            "recall",
            "note that",
            "keep in mind",
            "store this",
        ],
    ) {
        return TaskClass::BackgroundMemory;
    }

    // 7. Fast tool calls: short imperative prompts.
    if prompt.len() < 240
        && contains_any(
            &lower,
            &[
                "search", "open ", "run ", "click", "fetch", "list ", "find ", "show me", "get me",
                "check ",
            ],
        )
    {
        return TaskClass::FastToolCall;
    }

    TaskClass::FastToolCall
}

fn word_set(lower: &str) -> std::collections::HashSet<&str> {
    lower
        .split(|c: char| !c.is_ascii_alphanumeric())
        .filter(|w| !w.is_empty())
        .collect()
}

fn contains_any(haystack: &str, needles: &[&str]) -> bool {
    needles.iter().any(|n| haystack.contains(n))
}
