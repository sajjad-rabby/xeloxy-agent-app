//! Voice ranking and automatic voice stack selection.

use xeloxy_core::{VoiceProfile, VoiceSelection};
use xeloxy_router::ProviderRegistry;

use crate::brain::select_voice_brain;

/// True when the engine family transcribes audio instead of synthesising it.
pub fn is_stt_engine(engine: &str) -> bool {
    let engine = engine.to_ascii_lowercase();
    engine.contains("stt")
        || engine.contains("whisper")
        || engine.contains("parakeet")
        || engine.contains("transcri")
}

/// Rank voices by (available desc, local desc, latency asc, quality desc).
///
/// The id is used as a final tie break so the ordering is deterministic.
pub fn rank_voices(voices: &[VoiceProfile]) -> Vec<VoiceProfile> {
    let mut ranked: Vec<VoiceProfile> = voices.to_vec();
    ranked.sort_by(|a, b| {
        b.available
            .cmp(&a.available)
            .then_with(|| b.local.cmp(&a.local))
            .then_with(|| a.latency_ms.cmp(&b.latency_ms))
            .then_with(|| b.quality.cmp(&a.quality))
            .then_with(|| a.id.cmp(&b.id))
    });
    ranked
}

/// Select the automatic voice stack: brain, TTS voice and STT voice.
///
/// * brain: the connected voice capable model with the lowest `ttft_ms`.
/// * tts: the best ranked available TTS voice. A cloud voice is preferred;
///   a local engine is used only when no cloud voice is available.
/// * stt: the best ranked available STT voice.
pub fn select_voice_stack(registry: &ProviderRegistry, voices: &[VoiceProfile]) -> VoiceSelection {
    select_voice_stack_with_brain(registry, voices, None)
}

/// Select the voice stack, with the brain the person chose.
///
/// The chosen brain is used when it is a connected, voice capable model.
/// When it is not, the automatic choice is used instead and the reason says
/// so, so the interface never names a model that cannot answer.
pub fn select_voice_stack_with_brain(
    registry: &ProviderRegistry,
    voices: &[VoiceProfile],
    preferred_brain: Option<&str>,
) -> VoiceSelection {
    let chosen = preferred_brain.and_then(|id| {
        registry
            .models()
            .iter()
            .find(|model| {
                model.id == id && model.voice_capable && registry.is_connected(&model.provider_id)
            })
            .cloned()
    });
    let brain = chosen.clone().or_else(|| select_voice_brain(registry));
    let ranked = rank_voices(voices);

    let tts_candidates: Vec<&VoiceProfile> = ranked
        .iter()
        .filter(|voice| voice.available && !is_stt_engine(&voice.engine))
        .collect();
    let stt_candidates: Vec<&VoiceProfile> = ranked
        .iter()
        .filter(|voice| voice.available && is_stt_engine(&voice.engine))
        .collect();

    // Prefer a cloud TTS voice; fall back to local only when no cloud voice exists.
    let tts = tts_candidates
        .iter()
        .find(|voice| voice.engine.contains("magpie-tts-multilingual"))
        .or_else(|| tts_candidates.iter().find(|voice| !voice.local))
        .or_else(|| tts_candidates.first())
        .map(|voice| (*voice).clone());
    // Whisper Large v3 on NVIDIA detects the spoken language, including
    // Bengali. Prefer it for call transcription when it is available.
    let stt = stt_candidates
        .iter()
        .find(|voice| voice.engine.contains("nvidia-whisper"))
        .or_else(|| stt_candidates.first())
        .map(|voice| (*voice).clone());

    let mut rationale = String::new();
    if let Some(id) = preferred_brain {
        if chosen.is_none() {
            rationale.push_str(&format!(
                "the chosen brain `{id}` is not connected, so the automatic one is used"
            ));
            rationale.push_str(" + ");
        }
    }
    match (&brain, &tts) {
        (Some(brain), Some(tts)) => {
            rationale.push_str(&format!(
                "{} ({}ms TTFT) + {}",
                brain.display_name, brain.ttft_ms, tts.display_name
            ));
        }
        (Some(brain), None) => {
            rationale.push_str(&format!(
                "{} ({}ms TTFT) + no TTS voice available",
                brain.display_name, brain.ttft_ms
            ));
        }
        (None, Some(tts)) => {
            rationale.push_str(&format!("no voice brain connected + {}", tts.display_name));
        }
        (None, None) => rationale.push_str("no voice stack available"),
    }
    if let Some(stt) = &stt {
        rationale.push_str(&format!(" + {} for speech input", stt.display_name));
    }

    VoiceSelection {
        brain,
        tts,
        stt,
        rationale,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::test_support::{synthetic_registry, test_voice};

    #[test]
    fn rank_voices_orders_by_availability_locality_latency_quality() {
        let voices = vec![
            test_voice("offline", false, false, 100, 99),
            test_voice("cloud-slow", true, false, 300, 90),
            test_voice("local-fast", true, true, 50, 60),
            test_voice("cloud-fast", true, false, 200, 95),
        ];
        let ranked = rank_voices(&voices);
        let ids: Vec<&str> = ranked.iter().map(|v| v.id.as_str()).collect();
        // Available first, then local, then lower latency, then higher quality.
        assert_eq!(
            ids,
            vec!["local-fast", "cloud-fast", "cloud-slow", "offline"]
        );
    }

    #[test]
    fn rank_voices_is_stable_and_handles_empty_input() {
        assert!(rank_voices(&[]).is_empty());
        let single = vec![test_voice("only", true, false, 10, 50)];
        let ranked = rank_voices(&single);
        assert_eq!(ranked.len(), 1);
        assert_eq!(ranked[0].id, "only");
    }

    #[test]
    fn select_voice_stack_picks_lowest_ttft_brain_and_best_voices() {
        let registry = synthetic_registry();
        let voices = vec![
            test_voice("minimax-turbo", true, false, 300, 88),
            test_voice("local-piper", true, true, 50, 65),
            test_voice("groq-whisper", true, false, 150, 88),
            test_voice("dead-voice", false, false, 10, 99),
        ];
        let selection = select_voice_stack(&registry, &voices);

        let brain = selection.brain.expect("brain selected");
        assert_eq!(brain.id, "fastbrain/flash-3.1");

        // Cloud TTS is preferred even though the local voice ranks higher.
        let tts = selection.tts.expect("tts selected");
        assert_eq!(tts.id, "minimax-turbo");

        let stt = selection.stt.expect("stt selected");
        assert_eq!(stt.id, "groq-whisper");

        assert!(selection.rationale.contains("120ms TTFT"));
        assert!(selection.rationale.contains("minimax-turbo"));
    }

    #[test]
    fn select_voice_stack_falls_back_to_local_tts_without_cloud_voices() {
        let registry = synthetic_registry();
        let voices = vec![
            test_voice("local-piper", true, true, 50, 65),
            test_voice("dead-cloud", false, false, 10, 99),
        ];
        let selection = select_voice_stack(&registry, &voices);
        let tts = selection.tts.expect("local tts fallback");
        assert_eq!(tts.id, "local-piper");
        assert!(tts.local);
    }

    #[test]
    fn select_voice_stack_handles_no_voices() {
        let registry = synthetic_registry();
        let selection = select_voice_stack(&registry, &[]);
        assert!(selection.tts.is_none());
        assert!(selection.stt.is_none());
        assert!(selection.brain.is_some());
        assert!(selection.rationale.contains("no TTS voice available"));
    }

    #[test]
    fn the_chosen_brain_is_used_when_it_can_answer() {
        let registry = synthetic_registry();
        let selection = select_voice_stack_with_brain(&registry, &[], Some("slowbrain/thinker"));
        let brain = selection.brain.expect("the chosen brain is used");
        assert_eq!(brain.id, "slowbrain/thinker");
        assert!(
            selection.rationale.contains("thinker brain"),
            "the chosen brain is named: {}",
            selection.rationale
        );
    }

    #[test]
    fn a_chosen_brain_that_cannot_answer_falls_back_and_says_so() {
        let registry = synthetic_registry();
        let selection = select_voice_stack_with_brain(&registry, &[], Some("ghost/nothing"));
        let brain = selection.brain.expect("the automatic brain is used");
        assert_eq!(brain.id, "fastbrain/flash-3.1");
        assert!(
            selection.rationale.contains("ghost/nothing"),
            "the reason is kept: {}",
            selection.rationale
        );
    }
}
