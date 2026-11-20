//! XELOXY voice engine.
//!
//! Multi provider voice discovery, ranking, spoken cadence shaping, text to
//! speech, speech to text and FFT based lip sync analysis. Every provider
//! integration degrades gracefully: a failed network call surfaces as an
//! [`xeloxy_core::XeloxyError::Voice`] (or an empty result) and never panics.

pub mod brain;
pub mod codec;
pub mod discovery;
pub mod fft;
pub mod rank;
pub mod session;
pub mod stt;
pub mod tts;

#[cfg(test)]
pub(crate) mod test_support;

pub use brain::{select_voice_brain, spoken_cadence_prompt, strip_markdown_for_speech};
pub use codec::{base64_decode, base64_encode, hex_decode, wav_bytes, wav_read, WavData};
pub use discovery::VoiceDiscovery;
pub use fft::{viseme_for_energy, FftAnalyzer};
pub use rank::{is_stt_engine, rank_voices, select_voice_stack, select_voice_stack_with_brain};
pub use session::{
    AudioDevice, AudioDeviceInfo, AudioDeviceKind, AudioFrame, AudioRingBuffer, CancelToken,
    DeviceError, Utterance, VadEvent, VoiceActivityDetector, VoiceError, VoiceEvent, VoiceProvider,
    VoiceRuntime, VoiceSession, VoiceSessionState, VoiceStats,
};
pub use stt::SttEngine;
pub use tts::TtsEngine;
