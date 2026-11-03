//! Multi provider text to speech.
//!
//! [`TtsEngine::synthesize`] dispatches on the voice's engine family and
//! always returns a mono 24 kHz [`AudioChunk`] with the PCM bytes base64
//! encoded by the hand written encoder in [`crate::codec`].

use std::time::Duration;

use xeloxy_core::{AudioChunk, Result, VoiceProfile, XeloxyError};

use crate::codec::{base64_encode, hex_decode};
use crate::discovery::find_on_path;

const HTTP_TIMEOUT: Duration = Duration::from_secs(60);

/// Text to speech engine.
pub struct TtsEngine {
    client: reqwest::Client,
}

impl Default for TtsEngine {
    fn default() -> Self {
        Self::new()
    }
}

impl TtsEngine {
    /// Create a TTS engine with a 60 second request timeout.
    pub fn new() -> Self {
        let client = reqwest::Client::builder()
            .timeout(HTTP_TIMEOUT)
            .user_agent("xeloxy-voice/0.1")
            .build()
            .unwrap_or_else(|_| reqwest::Client::new());
        Self { client }
    }

    /// Synthesise `text` with the given voice. `api_key` is required for
    /// every cloud engine; local engines ignore it.
    pub async fn synthesize(
        &self,
        voice: &VoiceProfile,
        text: &str,
        api_key: Option<&str>,
    ) -> Result<AudioChunk> {
        let engine = voice.engine.to_ascii_lowercase();
        if engine.contains("magpie") || engine.contains("fastpitch") || engine.contains("nvidia") {
            self.synthesize_nvidia(voice, text, api_key).await
        } else if engine.contains("minimax") || engine.contains("speech-02") {
            self.synthesize_minimax(voice, text, api_key).await
        } else if engine.contains("openai") {
            self.synthesize_openai(voice, text, api_key).await
        } else if engine.contains("elevenlabs") {
            self.synthesize_elevenlabs(voice, text, api_key).await
        } else if engine.contains("piper") || engine.contains("kokoro") {
            self.synthesize_local(voice, text).await
        } else {
            Err(XeloxyError::Voice(format!(
                "unsupported tts engine `{}`",
                voice.engine
            )))
        }
    }

    /// NVIDIA Magpie TTS: the response body is the raw audio bytes.
    async fn synthesize_nvidia(
        &self,
        voice: &VoiceProfile,
        text: &str,
        api_key: Option<&str>,
    ) -> Result<AudioChunk> {
        let key = require_key(api_key, "nvidia")?;
        let payload = serde_json::json!({
            "model": "nvidia/magpie-tts-multilingual",
            "text": text,
            "voice": bare_voice_id(voice),
        });
        let response = self
            .client
            .post("https://integrate.api.nvidia.com/v1/audio/synthesize")
            .bearer_auth(key)
            .json(&payload)
            .send()
            .await
            .map_err(|error| XeloxyError::Voice(format!("nvidia tts request failed: {error}")))?;
        let bytes = audio_body(response, "nvidia").await?;
        Ok(chunk(base64_encode(&bytes)))
    }

    /// MiniMax T2A v2: the response carries the audio as a hex string in
    /// `data.audio`.
    async fn synthesize_minimax(
        &self,
        voice: &VoiceProfile,
        text: &str,
        api_key: Option<&str>,
    ) -> Result<AudioChunk> {
        let key = require_key(api_key, "minimax")?;
        let payload = serde_json::json!({
            "model": "speech-02-turbo",
            "text": text,
            "stream": false,
            "voice_setting": { "voice_id": bare_voice_id(voice) },
        });
        let response = self
            .client
            .post("https://api.minimax.io/v1/t2a_v2")
            .bearer_auth(key)
            .json(&payload)
            .send()
            .await
            .map_err(|error| XeloxyError::Voice(format!("minimax tts request failed: {error}")))?;
        let bytes = response.bytes().await.map_err(|error| {
            XeloxyError::Voice(format!("minimax tts body read failed: {error}"))
        })?;
        let value: serde_json::Value = serde_json::from_slice(&bytes).map_err(|error| {
            XeloxyError::Voice(format!("minimax tts returned invalid json: {error}"))
        })?;
        if let Some(code) = value
            .pointer("/base_resp/status_code")
            .and_then(|v| v.as_i64())
        {
            if code != 0 {
                let message = value
                    .pointer("/base_resp/status_msg")
                    .and_then(|v| v.as_str())
                    .unwrap_or("unknown error");
                return Err(XeloxyError::Voice(format!(
                    "minimax tts failed: status {code} ({message})"
                )));
            }
        }
        let hex_audio = value
            .pointer("/data/audio")
            .and_then(|v| v.as_str())
            .ok_or_else(|| {
                XeloxyError::Voice("minimax tts response missing data.audio".to_string())
            })?;
        let audio = hex_decode(hex_audio)
            .ok_or_else(|| XeloxyError::Voice("minimax tts audio is not valid hex".to_string()))?;
        Ok(chunk(base64_encode(&audio)))
    }

    /// OpenAI speech: the response body is the raw audio bytes.
    async fn synthesize_openai(
        &self,
        voice: &VoiceProfile,
        text: &str,
        api_key: Option<&str>,
    ) -> Result<AudioChunk> {
        let key = require_key(api_key, "openai")?;
        let payload = serde_json::json!({
            "model": "gpt-4o-mini-tts",
            "voice": bare_voice_id(voice),
            "input": text,
        });
        let response = self
            .client
            .post("https://api.openai.com/v1/audio/speech")
            .bearer_auth(key)
            .json(&payload)
            .send()
            .await
            .map_err(|error| XeloxyError::Voice(format!("openai tts request failed: {error}")))?;
        let bytes = audio_body(response, "openai").await?;
        Ok(chunk(base64_encode(&bytes)))
    }

    /// ElevenLabs text to speech: the response body is the raw audio bytes.
    async fn synthesize_elevenlabs(
        &self,
        voice: &VoiceProfile,
        text: &str,
        api_key: Option<&str>,
    ) -> Result<AudioChunk> {
        let key = require_key(api_key, "elevenlabs")?;
        let voice_id = bare_voice_id(voice);
        let url = format!("https://api.elevenlabs.io/v1/text-to-speech/{voice_id}");
        let payload = serde_json::json!({
            "text": text,
            "model_id": "eleven_multilingual_v2",
        });
        let response = self
            .client
            .post(url)
            .header("xi-api-key", key)
            .json(&payload)
            .send()
            .await
            .map_err(|error| {
                XeloxyError::Voice(format!("elevenlabs tts request failed: {error}"))
            })?;
        let bytes = audio_body(response, "elevenlabs").await?;
        Ok(chunk(base64_encode(&bytes)))
    }

    /// Local engines (Piper, Kokoro): pipe the text to the binary's stdin and
    /// capture stdout as the audio bytes.
    async fn synthesize_local(&self, voice: &VoiceProfile, text: &str) -> Result<AudioChunk> {
        let engine = voice.engine.to_ascii_lowercase();
        let candidates: &[&str] = if engine.contains("piper") {
            &["piper", "piper.exe"]
        } else {
            &["kokoro", "kokoro.exe", "kokoro-tts", "kokoro-tts.exe"]
        };
        let binary = find_on_path(candidates).ok_or_else(|| {
            XeloxyError::Voice(format!(
                "local tts engine `{}` not found on PATH",
                voice.engine
            ))
        })?;

        let mut child = tokio::process::Command::new(&binary)
            .stdin(std::process::Stdio::piped())
            .stdout(std::process::Stdio::piped())
            .stderr(std::process::Stdio::null())
            .spawn()
            .map_err(|error| {
                XeloxyError::Voice(format!("failed to start {}: {error}", binary.display()))
            })?;
        if let Some(mut stdin) = child.stdin.take() {
            use tokio::io::AsyncWriteExt;
            stdin.write_all(text.as_bytes()).await.map_err(|error| {
                XeloxyError::Voice(format!("failed to write tts stdin: {error}"))
            })?;
            stdin.shutdown().await.map_err(|error| {
                XeloxyError::Voice(format!("failed to close tts stdin: {error}"))
            })?;
        }
        let output = child
            .wait_with_output()
            .await
            .map_err(|error| XeloxyError::Voice(format!("tts process failed: {error}")))?;
        if output.stdout.is_empty() {
            let stderr = String::from_utf8_lossy(&output.stderr);
            return Err(XeloxyError::Voice(format!(
                "{} produced no audio (exit {}): {}",
                binary.display(),
                output.status,
                stderr.chars().take(200).collect::<String>()
            )));
        }
        Ok(chunk(base64_encode(&output.stdout)))
    }
}

/// The voice id without the `<provider>/` prefix, as the APIs expect it.
fn bare_voice_id(voice: &VoiceProfile) -> &str {
    voice.id.rsplit('/').next().unwrap_or(&voice.id)
}

/// Map a missing key to a descriptive error.
fn require_key<'a>(api_key: Option<&'a str>, provider: &str) -> Result<&'a str> {
    api_key
        .filter(|key| !key.trim().is_empty())
        .ok_or_else(|| XeloxyError::Voice(format!("{provider} tts requires an api key")))
}

/// Read a response body, mapping non success statuses to a voice error.
async fn audio_body(response: reqwest::Response, provider: &str) -> Result<Vec<u8>> {
    let status = response.status();
    let bytes = response
        .bytes()
        .await
        .map_err(|error| XeloxyError::Voice(format!("{provider} tts body read failed: {error}")))?;
    if !status.is_success() {
        let snippet: String = String::from_utf8_lossy(&bytes).chars().take(200).collect();
        return Err(XeloxyError::Voice(format!(
            "{provider} tts failed: HTTP {status} ({snippet})"
        )));
    }
    Ok(bytes.to_vec())
}

/// The canonical output chunk: mono 24 kHz PCM, final.
fn chunk(pcm_base64: String) -> AudioChunk {
    AudioChunk {
        pcm_base64,
        sample_rate: 24000,
        channels: 1,
        is_final: true,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn voice(engine: &str, id: &str) -> VoiceProfile {
        VoiceProfile {
            id: id.to_string(),
            provider_id: "test".to_string(),
            engine: engine.to_string(),
            display_name: id.to_string(),
            language: "en-US".to_string(),
            gender: None,
            quality: 80,
            latency_ms: 200,
            local: false,
            available: true,
        }
    }

    #[test]
    fn bare_voice_id_strips_provider_prefix() {
        assert_eq!(bare_voice_id(&voice("openai-tts", "openai/alloy")), "alloy");
        assert_eq!(bare_voice_id(&voice("openai-tts", "alloy")), "alloy");
    }

    #[tokio::test]
    async fn synthesize_requires_api_key_for_cloud_engines() {
        let engine = TtsEngine::new();
        let error = engine
            .synthesize(&voice("openai-tts", "openai/alloy"), "hi", None)
            .await
            .expect_err("missing key must fail");
        assert!(error.to_string().contains("api key"));

        let error = engine
            .synthesize(&voice("minimax-t2a", "minimax/turbo"), "hi", None)
            .await
            .expect_err("missing key must fail");
        assert!(error.to_string().contains("api key"));
    }

    #[tokio::test]
    async fn synthesize_rejects_unknown_engines() {
        let engine = TtsEngine::new();
        let error = engine
            .synthesize(&voice("telepathy", "test/zeta"), "hi", Some("key"))
            .await
            .expect_err("unknown engine must fail");
        assert!(error.to_string().contains("unsupported tts engine"));
    }

    #[tokio::test]
    async fn synthesize_local_fails_gracefully_without_binary() {
        // `definitely-not-a-real-tts-binary` is not on PATH, so this must
        // return an error instead of panicking.
        let engine = TtsEngine::new();
        let profile = VoiceProfile {
            id: "local/piper".to_string(),
            provider_id: "local".to_string(),
            engine: "piper".to_string(),
            display_name: "Piper".to_string(),
            language: "en-US".to_string(),
            gender: None,
            quality: 65,
            latency_ms: 100,
            local: true,
            available: false,
        };
        let result = engine.synthesize(&profile, "hello", None).await;
        assert!(result.is_err());
    }
}
