//! Heuristic task classifier.
//!
//! The classifier is pure and allocation-light. Its real cost is measured
//! by [`benchmark_classifier`] rather than claimed in a comment, because a
//! number that was never measured is a number nobody can rely on.

use std::time::Instant;

use serde::{Deserialize, Serialize};
use xeloxy_core::TaskClass;

/// The measured cost of classifying prompts.
///
/// Every figure is in microseconds and comes from a run on this machine.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct ClassifierBenchmark {
    /// How many prompts were classified.
    pub iterations: u32,
    /// Size of the prompt that was classified, in bytes.
    pub prompt_bytes: usize,
    /// Mean time per classification, in microseconds.
    pub mean_us: f64,
    /// Median time per classification, in microseconds.
    pub p50_us: f64,
    /// The 95th percentile, in microseconds.
    pub p95_us: f64,
    /// The slowest classification, in microseconds.
    pub max_us: f64,
}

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

    // 8. A plain request that asks for nothing in particular.
    //
    // This is the default, and it is a conversation rather than a tool
    // call. A prompt that names no tool is not a tool call: sending it
    // to the engine that has the tools is sending it to the slower
    // engine for no reason.
    TaskClass::Conversation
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

/// Classify a prompt and report how long the classification took.
pub fn classify_timed(prompt: &str) -> (TaskClass, u64) {
    let started = Instant::now();
    let task = classify(prompt);
    let elapsed = started.elapsed().as_micros() as u64;
    (task, elapsed)
}

/// Measure the classifier over one prompt.
///
/// The prompt is classified `iterations` times and every run is timed, so
/// the result is a measurement of this machine rather than a claim about
/// some other one.
pub fn benchmark_classifier(prompt: &str, iterations: u32) -> ClassifierBenchmark {
    let iterations = iterations.max(1);
    let mut samples = Vec::with_capacity(iterations as usize);

    // One warm-up run, so the first measured run does not carry the cost of
    // the first allocation.
    let _ = classify(prompt);

    for _ in 0..iterations {
        let started = Instant::now();
        let _ = classify(prompt);
        samples.push(started.elapsed().as_nanos() as f64 / 1000.0);
    }

    samples.sort_by(|a, b| a.partial_cmp(b).unwrap_or(std::cmp::Ordering::Equal));
    let total: f64 = samples.iter().sum();
    let p95_index = (((samples.len() as f64) * 0.95).ceil() as usize)
        .saturating_sub(1)
        .min(samples.len() - 1);

    ClassifierBenchmark {
        iterations,
        prompt_bytes: prompt.len(),
        mean_us: total / samples.len() as f64,
        p50_us: samples[samples.len() / 2],
        p95_us: samples[p95_index],
        max_us: samples[samples.len() - 1],
    }
}

/// A prompt of the given size, used to benchmark the classifier.
pub fn benchmark_prompt(bytes: usize) -> String {
    let sentence =
        "the quick brown fox jumps over the lazy dog while the compiler waits for a type check ";
    let mut prompt = String::with_capacity(bytes + sentence.len());
    while prompt.len() < bytes {
        prompt.push_str(sentence);
    }
    prompt.truncate(bytes);
    prompt
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_code_prompt_is_a_coding_task() {
        assert_eq!(
            classify("fix this rust borrow checker error"),
            TaskClass::DeepCoding
        );
    }

    #[test]
    fn a_voice_prompt_is_a_voice_task() {
        assert_eq!(
            classify("say it out loud please"),
            TaskClass::VoiceConversation
        );
    }

    #[test]
    fn an_image_prompt_is_a_vision_task() {
        assert_eq!(
            classify("look at this screenshot"),
            TaskClass::VisionAnalysis
        );
    }

    #[test]
    fn a_plain_request_is_a_conversation_and_not_a_tool_call() {
        // A prompt that names no tool is not a tool call. The difference
        // matters: a tool call goes to the engine that has the tools, and
        // a plain question does not need them.
        assert_eq!(
            classify("Reply with exactly: SMOKE OK"),
            TaskClass::Conversation
        );
        assert_eq!(classify("hello there"), TaskClass::Conversation);
        assert_eq!(
            classify("What is the capital of France?"),
            TaskClass::Conversation
        );
        assert_eq!(classify("list the files"), TaskClass::FastToolCall);
    }

    #[test]
    fn the_classifier_reports_the_time_it_took() {
        let (task, elapsed_us) = classify_timed("hello there");
        assert_eq!(task, TaskClass::Conversation);
        // The measurement is a real one, so it is never negative and never
        // larger than the whole test run.
        assert!(elapsed_us < 1_000_000);
    }

    #[test]
    fn the_benchmark_measures_every_iteration() {
        let prompt = benchmark_prompt(10 * 1024);
        let result = benchmark_classifier(&prompt, 50);

        assert_eq!(result.iterations, 50);
        assert_eq!(result.prompt_bytes, 10 * 1024);
        assert!(result.mean_us >= 0.0);
        assert!(result.p50_us <= result.p95_us);
        assert!(result.p95_us <= result.max_us);
    }

    #[test]
    fn the_classifier_stays_inside_the_five_millisecond_budget() {
        // The bound is the one the directive names. The test runs in the
        // debug profile, which is slower than a release build, so a figure
        // under this bound here means the release figure is under it too.
        // The real number is reported by `xeloxy bench classify`.
        let prompt = benchmark_prompt(10 * 1024);
        let result = benchmark_classifier(&prompt, 20);

        assert!(
            result.p95_us < 5_000.0,
            "classifier p95 was {:.1} us on a 10 KB prompt",
            result.p95_us
        );
    }
}
