//! Voice endpoints: text to speech with lip sync frames, and speech to text.
//!
//! Both endpoints resolve the voice stack from the provider registry, so a
//! request never names a credential. The PCM that comes back or goes in is
//! mono 16 bit little endian, base64 encoded in JSON.

use axum::extract::State;
use axum::http::StatusCode;
use axum::response::{IntoResponse, Response};
use axum::Json;
use serde::Deserialize;
use serde_json::{json, Value};
use xeloxy_core::{AvatarState, Viseme, XeloxyError};
use xeloxy_voice::{base64_decode, is_stt_engine, select_voice_stack, FftAnalyzer};

use crate::state::SharedState;

/// Longest text one synthesis request may carry.
const MAX_TEXT_CHARS: usize = 4_000;
/// Largest PCM payload accepted for transcription (about four minutes of
/// 24 kHz mono 16 bit audio).
const MAX_PCM_BYTES: usize = 12 * 1024 * 1024;
/// FFT window for lip sync, in samples.
const FRAME_FFT: usize = 1_024;
/// Hop between lip sync frames, in samples.
const FRAME_HOP: usize = 512;
/// Sample rate every cloud STT engine expects.
const STT_RATE: u32 = 16_000;

#[derive(Debug, Deserialize)]
pub struct SpeakRequest {
    pub text: String,
    #[serde(default)]
    pub voice_id: Option<String>,
}

#[derive(Debug, Deserialize)]
pub struct TranscribeRequest {
    pub pcm_base64: String,
    #[serde(default)]
    pub sample_rate: Option<u32>,
    #[serde(default)]
    pub voice_id: Option<String>,
}

/// `POST /api/voice/speak`
pub async fn speak(
    State(state): State<SharedState>,
    Json(request): Json<SpeakRequest>,
) -> Response {
    let text = request.text.trim().to_string();
    if text.is_empty() {
        return bad_request("text is empty");
    }
    if text.chars().count() > MAX_TEXT_CHARS {
        return bad_request("text is too long");
    }

    let automatic_voice = request.voice_id.is_none();
    let (voice, key) = {
        let router = state.router.read().await;
        let discovered = state.voice.discover_all(router.registry()).await;
        let voice = match request.voice_id {
            Some(id) => match discovered.iter().find(|voice| voice.id == id) {
                Some(voice) => voice.clone(),
                None => return not_found("unknown voice"),
            },
            None => match select_voice_stack(router.registry(), &discovered).tts {
                Some(voice) => voice,
                None => return unavailable("no text to speech voice is available"),
            },
        };
        let key = router.registry().api_key(&voice.provider_id);
        (voice, key)
    };

    if is_stt_engine(&voice.engine) {
        return bad_request("that voice only transcribes speech");
    }
    if !voice.available {
        return unavailable("that voice is not available");
    }

    state.bus.publish(xeloxy_core::AppEvent::AvatarState {
        state: AvatarState::Speaking,
    });
    let mut voice = voice;
    // The hosted NVIDIA speech endpoint has not been reachable from this
    // computer. After it fails once, speak with the Windows voice directly
    // for a while instead of waiting for the same request to time out again.
    let skip_nvidia =
        automatic_voice && voice.provider_id.contains("nvidia") && nvidia_speech_recently_failed();
    if skip_nvidia {
        let local = {
            let router = state.router.read().await;
            state
                .voice
                .discover_all(router.registry())
                .await
                .into_iter()
                .find(|item| item.engine == "sapi" && item.available)
        };
        if let Some(local) = local {
            voice = local;
        }
    }
    let key = if voice.engine == "sapi" { None } else { key };
    let chunk = match state.tts.synthesize(&voice, &text, key.as_deref()).await {
        Ok(chunk) => chunk,
        Err(error) => {
            if voice.provider_id.contains("nvidia") {
                remember_nvidia_speech_failure();
            }
            // If the cloud voice cannot be reached, speak with the Windows
            // voice on this computer so a call still has an audible reply.
            let local = {
                let router = state.router.read().await;
                state
                    .voice
                    .discover_all(router.registry())
                    .await
                    .into_iter()
                    .find(|item| item.engine == "sapi" && item.available && item.id != voice.id)
            };
            let fallback = match local {
                Some(local) if automatic_voice => {
                    match state.tts.synthesize(&local, &text, None).await {
                        Ok(chunk) => {
                            tracing::warn!(error = %error, "cloud speech failed; using Windows SAPI");
                            voice = local;
                            Some(chunk)
                        }
                        Err(_) => None,
                    }
                }
                _ => None,
            };
            match fallback {
                Some(chunk) => chunk,
                None => {
                    state.bus.publish(xeloxy_core::AppEvent::AvatarState {
                        state: AvatarState::Error,
                    });
                    return upstream(&error.to_string());
                }
            }
        }
    };
    let Some(pcm) = base64_decode(&chunk.pcm_base64) else {
        state.bus.publish(xeloxy_core::AppEvent::AvatarState {
            state: AvatarState::Error,
        });
        return upstream("the voice engine returned undecodable audio");
    };
    let samples = pcm16(&pcm);
    let frames = lip_sync(&samples, chunk.sample_rate);
    let duration_ms = if chunk.sample_rate == 0 {
        0
    } else {
        (samples.len() as u64 * 1_000) / chunk.sample_rate as u64
    };

    (
        StatusCode::OK,
        Json(json!({
            "ok": true,
            "voice": {
                "id": voice.id,
                "provider_id": voice.provider_id,
                "name": voice.display_name,
                "engine": voice.engine,
            },
            "audio": {
                "pcm_base64": chunk.pcm_base64,
                "sample_rate": chunk.sample_rate,
                "channels": chunk.channels,
                "duration_ms": duration_ms,
            },
            "frames": frames,
        })),
    )
        .into_response()
}

/// `POST /api/voice/transcribe`
pub async fn transcribe(
    State(state): State<SharedState>,
    Json(request): Json<TranscribeRequest>,
) -> Response {
    let Some(pcm) = base64_decode(&request.pcm_base64) else {
        return bad_request("pcm_base64 is not valid base64");
    };
    if pcm.is_empty() {
        return bad_request("audio is empty");
    }
    if pcm.len() > MAX_PCM_BYTES {
        return bad_request("audio is too large");
    }
    let sample_rate = request.sample_rate.unwrap_or(STT_RATE);
    if !(4_000..=96_000).contains(&sample_rate) {
        return bad_request("sample_rate is out of range");
    }

    let automatic_stt = request.voice_id.is_none();
    let (voice, key) = {
        let router = state.router.read().await;
        let discovered = state.voice.discover_all(router.registry()).await;
        let voice = match request.voice_id {
            Some(id) => match discovered.iter().find(|voice| voice.id == id) {
                Some(voice) => voice.clone(),
                None => return not_found("unknown voice"),
            },
            None => match select_voice_stack(router.registry(), &discovered).stt {
                Some(voice) => voice,
                None => return unavailable("no speech to text voice is available"),
            },
        };
        let key = router.registry().api_key(&voice.provider_id);
        (voice, key)
    };

    if !is_stt_engine(&voice.engine) {
        return bad_request("that voice only synthesises speech");
    }
    if !voice.available {
        return unavailable("that voice is not available");
    }

    let samples = resample_mono(&pcm16(&pcm), sample_rate, STT_RATE);
    let mut bytes = Vec::with_capacity(samples.len() * 2);
    for sample in &samples {
        bytes.extend_from_slice(&sample.to_le_bytes());
    }

    state.bus.publish(xeloxy_core::AppEvent::AvatarState {
        state: AvatarState::Listening,
    });
    let mut voice = voice;
    // The hosted NVIDIA Whisper function is not available to this account,
    // and it answers 404. Automatic transcription goes straight to
    // Nemotron 3 Nano Omni, which accepts the audio through chat completions.
    let transcription = if voice.engine.contains("nvidia-whisper") && automatic_stt {
        match state
            .stt
            .transcribe_nvidia_omni(&bytes, key.as_deref())
            .await
        {
            Ok(text) => {
                voice.display_name = "Nemotron 3 Nano Omni 30B (NIM)".to_string();
                voice.engine = "nvidia-omni".to_string();
                Ok(text)
            }
            Err(error) => Err(error),
        }
    } else {
        match state.stt.transcribe(&voice, &bytes, key.as_deref()).await {
            Ok(text) => Ok(text),
            Err(error) if voice.provider_id.contains("nvidia") && automatic_stt => {
                match state
                    .stt
                    .transcribe_nvidia_omni(&bytes, key.as_deref())
                    .await
                {
                    Ok(text) => {
                        tracing::warn!(error = %error, "NVIDIA speech recognition failed; using Nemotron 3 Nano Omni");
                        voice.display_name = "Nemotron 3 Nano Omni 30B (NIM)".to_string();
                        voice.engine = "nvidia-omni".to_string();
                        Ok(text)
                    }
                    Err(fallback) => {
                        Err(XeloxyError::Voice(format!("{error}; fallback: {fallback}")))
                    }
                }
            }
            Err(error) => Err(error),
        }
    };
    match transcription {
        Ok(text) => {
            state.bus.publish(xeloxy_core::AppEvent::AvatarState {
                state: AvatarState::Idle,
            });
            (
                StatusCode::OK,
                Json(json!({
                    "ok": true,
                    "text": text,
                    "voice": {
                        "id": voice.id,
                        "provider_id": voice.provider_id,
                        "name": voice.display_name,
                        "engine": voice.engine,
                    },
                })),
            )
                .into_response()
        }
        Err(error) => {
            state.bus.publish(xeloxy_core::AppEvent::AvatarState {
                state: AvatarState::Error,
            });
            upstream(&error.to_string())
        }
    }
}

/// When the hosted NVIDIA speech endpoint last failed to answer.
static NVIDIA_SPEECH_FAILED_AT: std::sync::Mutex<Option<std::time::Instant>> =
    std::sync::Mutex::new(None);

/// How long a failed NVIDIA speech request keeps replies on the Windows voice.
const NVIDIA_SPEECH_RETRY_AFTER: std::time::Duration = std::time::Duration::from_secs(10 * 60);

fn nvidia_speech_recently_failed() -> bool {
    NVIDIA_SPEECH_FAILED_AT
        .lock()
        .ok()
        .and_then(|failed| *failed)
        .is_some_and(|failed| failed.elapsed() < NVIDIA_SPEECH_RETRY_AFTER)
}

fn remember_nvidia_speech_failure() {
    if let Ok(mut failed) = NVIDIA_SPEECH_FAILED_AT.lock() {
        *failed = Some(std::time::Instant::now());
    }
}

/// Little endian byte pairs to signed 16 bit samples.
fn pcm16(bytes: &[u8]) -> Vec<i16> {
    bytes
        .as_chunks::<2>()
        .0
        .iter()
        .map(|pair| i16::from_le_bytes(*pair))
        .collect()
}

/// Linear resampling for mono 16 bit audio.
fn resample_mono(samples: &[i16], from: u32, to: u32) -> Vec<i16> {
    if from == to || samples.is_empty() || from == 0 || to == 0 {
        return samples.to_vec();
    }
    let ratio = to as f64 / from as f64;
    let out_len = ((samples.len() as f64) * ratio).round() as usize;
    let mut out = Vec::with_capacity(out_len);
    for index in 0..out_len {
        let position = index as f64 / ratio;
        let base = position.floor() as usize;
        let fraction = position - base as f64;
        let low = samples[base.min(samples.len() - 1)] as f64;
        let high = samples[(base + 1).min(samples.len() - 1)] as f64;
        out.push((low + (high - low) * fraction).round() as i16);
    }
    out
}

/// One lip sync frame per hop, timestamped from the start of the audio.
fn lip_sync(samples: &[i16], sample_rate: u32) -> Vec<Value> {
    if samples.is_empty() || sample_rate == 0 {
        return Vec::new();
    }
    let mut analyzer = FftAnalyzer::new(sample_rate, FRAME_FFT);
    let mut frames = Vec::with_capacity(samples.len() / FRAME_HOP + 1);
    let mut start = 0;
    while start + FRAME_FFT <= samples.len() {
        let frame = analyzer.analyze(&samples[start..start + FRAME_FFT]);
        frames.push(json!({
            "time_ms": (start as u64 * 1_000) / sample_rate as u64,
            "viseme": viseme_name(frame.viseme),
            "openness": (frame.openness * 1_000.0).round() / 1_000.0,
            "energy": (frame.energy * 1_000.0).round() / 1_000.0,
        }));
        start += FRAME_HOP;
    }
    frames
}

fn viseme_name(viseme: Viseme) -> &'static str {
    match viseme {
        Viseme::Rest => "rest",
        Viseme::Closed => "closed",
        Viseme::Open => "open",
        Viseme::Wide => "wide",
        Viseme::Round => "round",
        Viseme::Narrow => "narrow",
    }
}

fn bad_request(message: &str) -> Response {
    (
        StatusCode::BAD_REQUEST,
        Json(json!({ "ok": false, "error": message })),
    )
        .into_response()
}

fn not_found(message: &str) -> Response {
    (
        StatusCode::NOT_FOUND,
        Json(json!({ "ok": false, "error": message })),
    )
        .into_response()
}

fn unavailable(message: &str) -> Response {
    (
        StatusCode::SERVICE_UNAVAILABLE,
        Json(json!({ "ok": false, "error": message })),
    )
        .into_response()
}

fn upstream(message: &str) -> Response {
    (
        StatusCode::BAD_GATEWAY,
        Json(json!({ "ok": false, "error": message })),
    )
        .into_response()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pcm16_reads_little_endian_pairs() {
        let bytes = [0x00, 0x00, 0xff, 0x7f, 0x00, 0x80, 0xff, 0xff];
        assert_eq!(pcm16(&bytes), vec![0, 32_767, -32_768, -1]);
        // An odd trailing byte is ignored rather than panicking.
        assert_eq!(pcm16(&[0x01]), Vec::<i16>::new());
    }

    #[test]
    fn resampling_preserves_duration_and_amplitude() {
        let sine: Vec<i16> = (0..16_000)
            .map(|i| {
                let phase = 2.0 * std::f64::consts::PI * 440.0 * i as f64 / 16_000.0;
                (phase.sin() * 8_000.0) as i16
            })
            .collect();
        let up = resample_mono(&sine, 16_000, 24_000);
        assert_eq!(up.len(), 24_000);
        let down = resample_mono(&sine, 16_000, 8_000);
        assert_eq!(down.len(), 8_000);
        assert!(up.iter().any(|sample| sample.abs() > 1_000));
        assert!(down.iter().any(|sample| sample.abs() > 1_000));
        assert_eq!(resample_mono(&sine, 24_000, 24_000), sine);
    }

    #[test]
    fn lip_sync_marks_speech_and_silence() {
        let rate = 24_000u32;
        let loud: Vec<i16> = (0..12_000)
            .map(|i| {
                let phase = 2.0 * std::f64::consts::PI * 220.0 * i as f64 / rate as f64;
                (phase.sin() * 12_000.0) as i16
            })
            .collect();
        let frames = lip_sync(&loud, rate);
        assert!(!frames.is_empty());
        assert_eq!(frames[0]["time_ms"], 0);
        assert!(frames
            .iter()
            .any(|frame| frame["openness"].as_f64().is_some_and(|value| value > 0.1)));

        let silence = vec![0i16; 4_000];
        let quiet = lip_sync(&silence, rate);
        assert!(!quiet.is_empty());
        assert!(quiet.iter().all(|frame| frame["viseme"] == "rest"));

        assert!(lip_sync(&[], rate).is_empty());
        assert!(lip_sync(&loud, 0).is_empty());
    }
}
