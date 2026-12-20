//! Multi provider text to speech.
//!
//! [`TtsEngine::synthesize`] dispatches on the voice's engine family and
//! always returns a mono 24 kHz [`AudioChunk`] with the PCM bytes base64
//! encoded by the hand written encoder in [`crate::codec`].

use std::time::Duration;

use xeloxy_core::{AudioChunk, HideConsole, Result, VoiceProfile, XeloxyError};

use crate::codec::{base64_encode, hex_decode, multipart_boundary, multipart_fields, wav_read};
use crate::discovery::find_on_path;

const HTTP_TIMEOUT: Duration = Duration::from_secs(60);
/// The sample rate every engine result is normalised to.
const OUTPUT_RATE: u32 = 24_000;
/// The NVIDIA speech endpoint. It takes multipart form data and answers with
/// a WAV file.
const NVIDIA_SYNTHESIZE_URL: &str = "https://877104f7-e885-42b9-8de8-f6e4c6303969.invocation.api.nvcf.nvidia.com/v1/audio/synthesize";
/// The rate the NVIDIA endpoint is asked for. The service rejects some rates
/// that its own schema allows, so the documented default is used.
const NVIDIA_SAMPLE_RATE: &str = "22050";

/// A helper that drives the Windows SAPI voices through `System.Speech`.
///
/// The text arrives on stdin and the rendered audio is written to the WAV
/// file named by the `XELOXY_SAPI_OUT` environment variable. The path is
/// passed that way, because a path with a space in it would need quoting in
/// a command line.
///
/// XELOXY's avatar is a young woman, so the voice is one too. The system
/// default is usually a man's voice, so a female voice is chosen when the
/// machine has one. The choice falls back to the default rather than
/// failing, because a voice that speaks is better than no voice at all.
///
/// The helper is Windows PowerShell rather than Python: the `pyttsx3` route
/// writes an empty file on machines whose speech stack is configured in a
/// way that library cannot drive, and a voice that renders nothing is the
/// same as no voice at all.
const SAPI_COMMAND: &str = "Add-Type -AssemblyName System.Speech; \
$s=New-Object System.Speech.Synthesis.SpeechSynthesizer; \
$v=$s.GetInstalledVoices() | Where-Object { $_.Enabled -and $_.VoiceInfo.Gender -eq 'Female' } | Select-Object -First 1; \
if ($v) { $s.SelectVoice($v.VoiceInfo.Name) }; \
$s.SetOutputToWaveFile($env:XELOXY_SAPI_OUT); \
$s.Speak([Console]::In.ReadToEnd()); \
$s.Dispose()";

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
        } else if engine.contains("sapi") {
            self.synthesize_sapi(voice, text).await
        } else {
            Err(XeloxyError::Voice(format!(
                "unsupported tts engine `{}`",
                voice.engine
            )))
        }
    }

    /// NVIDIA Magpie TTS.
    ///
    /// The endpoint takes `multipart/form-data` and answers with a WAV file,
    /// which is decoded and resampled to the standard output rate.
    async fn synthesize_nvidia(
        &self,
        voice: &VoiceProfile,
        text: &str,
        api_key: Option<&str>,
    ) -> Result<AudioChunk> {
        let key = require_key(api_key, "nvidia")?;
        let boundary = multipart_boundary();
        let language = nvidia_language_for(text, &voice.language);
        let language = language.as_str();
        let voice_name = nvidia_voice_name(voice);
        let mut fields: Vec<(&str, &str)> = vec![
            ("text", text),
            ("language", language),
            ("sample_rate_hz", NVIDIA_SAMPLE_RATE),
        ];
        if let Some(name) = voice_name.as_deref() {
            fields.push(("voice", name));
        }
        let body = multipart_fields(&boundary, &fields);

        let response = self
            .client
            .post(NVIDIA_SYNTHESIZE_URL)
            .timeout(Duration::from_secs(15))
            .bearer_auth(key)
            .header(
                reqwest::header::CONTENT_TYPE,
                format!("multipart/form-data; boundary={boundary}"),
            )
            .body(body)
            .send()
            .await
            .map_err(|error| XeloxyError::Voice(format!("nvidia tts request failed: {error}")))?;

        let bytes = audio_body(response, "nvidia").await?;
        let wav = wav_read(&bytes).ok_or_else(|| {
            XeloxyError::Voice("nvidia tts returned an unreadable wav file".to_string())
        })?;
        if wav.samples.is_empty() {
            return Err(XeloxyError::Voice(
                "nvidia tts returned an empty wav file".to_string(),
            ));
        }
        let samples = resample_mono(&wav.samples, wav.sample_rate, OUTPUT_RATE);
        let mut pcm = Vec::with_capacity(samples.len() * 2);
        for sample in &samples {
            pcm.extend_from_slice(&sample.to_le_bytes());
        }
        Ok(chunk(base64_encode(&pcm)))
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
        let payload = minimax_payload(bare_voice_id(voice), text);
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
        pcm_chunk(&audio, "minimax")
    }

    /// OpenAI speech: the response body is the raw audio bytes.
    async fn synthesize_openai(
        &self,
        voice: &VoiceProfile,
        text: &str,
        api_key: Option<&str>,
    ) -> Result<AudioChunk> {
        let key = require_key(api_key, "openai")?;
        let payload = openai_payload(bare_voice_id(voice), text);
        let response = self
            .client
            .post("https://api.openai.com/v1/audio/speech")
            .bearer_auth(key)
            .json(&payload)
            .send()
            .await
            .map_err(|error| XeloxyError::Voice(format!("openai tts request failed: {error}")))?;
        let bytes = audio_body(response, "openai").await?;
        pcm_chunk(&bytes, "openai")
    }

    /// ElevenLabs text to speech: the response body is the raw audio bytes.
    async fn synthesize_elevenlabs(
        &self,
        voice: &VoiceProfile,
        text: &str,
        api_key: Option<&str>,
    ) -> Result<AudioChunk> {
        let key = require_key(api_key, "elevenlabs")?;
        let url = elevenlabs_url(bare_voice_id(voice));
        let payload = elevenlabs_payload(text);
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
        pcm_chunk(&bytes, "elevenlabs")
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
            // A desktop application must not open a console window every
            // time it speaks.
            .hide_console()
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

    /// Windows SAPI through `System.Speech`: an offline voice that needs no
    /// key and no Python.
    ///
    /// The helper writes a WAV file, which is read back, downmixed and
    /// resampled to the standard output rate.
    async fn synthesize_sapi(&self, voice: &VoiceProfile, text: &str) -> Result<AudioChunk> {
        let powershell = find_on_path(&["powershell", "powershell.exe"]).ok_or_else(|| {
            XeloxyError::Voice(
                "Windows PowerShell is not on PATH, so the SAPI voice cannot run".to_string(),
            )
        })?;
        let wav_path = std::env::temp_dir().join(format!("xeloxy-sapi-{}.wav", unique_suffix()));

        let mut child = tokio::process::Command::new(&powershell)
            .arg("-NoProfile")
            .arg("-ExecutionPolicy")
            .arg("Bypass")
            .arg("-Command")
            .arg(SAPI_COMMAND)
            .env("XELOXY_SAPI_OUT", &wav_path)
            .stdin(std::process::Stdio::piped())
            .stdout(std::process::Stdio::piped())
            .stderr(std::process::Stdio::piped())
            // A desktop application must not open a console window every
            // time it speaks.
            .hide_console()
            .spawn()
            .map_err(|error| {
                XeloxyError::Voice(format!("failed to start the SAPI helper: {error}"))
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
            .map_err(|error| XeloxyError::Voice(format!("the SAPI helper failed: {error}")))?;

        let rendered = std::fs::read(&wav_path).ok();
        let _ = std::fs::remove_file(&wav_path);

        let Some(rendered) = rendered else {
            let stderr = String::from_utf8_lossy(&output.stderr);
            return Err(XeloxyError::Voice(format!(
                "the SAPI helper produced no audio (exit {}): {}",
                output.status,
                stderr.chars().take(200).collect::<String>()
            )));
        };
        let wav = wav_read(&rendered).ok_or_else(|| {
            XeloxyError::Voice("the SAPI helper produced an unreadable wav file".to_string())
        })?;
        if wav.samples.is_empty() {
            return Err(XeloxyError::Voice(
                "the SAPI helper produced an empty wav file".to_string(),
            ));
        }

        let samples = resample_mono(&wav.samples, wav.sample_rate, OUTPUT_RATE);
        let mut pcm = Vec::with_capacity(samples.len() * 2);
        for sample in &samples {
            pcm.extend_from_slice(&sample.to_le_bytes());
        }
        let _ = voice;
        Ok(chunk(base64_encode(&pcm)))
    }
}

/// The OpenAI speech request. `response_format: "pcm"` is what makes the
/// body raw 24 kHz mono PCM; without it OpenAI answers MP3, which would be
/// mislabelled as PCM downstream.
fn openai_payload(voice_id: &str, text: &str) -> serde_json::Value {
    serde_json::json!({
        "model": "gpt-4o-mini-tts",
        "voice": voice_id,
        "input": text,
        "response_format": "pcm",
    })
}

/// The ElevenLabs request URL. The output format is a query parameter;
/// `pcm_24000` is raw 24 kHz mono PCM. Without it ElevenLabs answers MP3.
fn elevenlabs_url(voice_id: &str) -> String {
    format!("https://api.elevenlabs.io/v1/text-to-speech/{voice_id}?output_format=pcm_24000")
}

/// The ElevenLabs speech request body.
fn elevenlabs_payload(text: &str) -> serde_json::Value {
    serde_json::json!({
        "text": text,
        "model_id": "eleven_multilingual_v2",
    })
}

/// The MiniMax T2A request. `audio_setting` pins the answer to raw PCM at
/// the standard output rate, mono; without it MiniMax answers MP3.
fn minimax_payload(voice_id: &str, text: &str) -> serde_json::Value {
    serde_json::json!({
        "model": "speech-02-turbo",
        "text": text,
        "stream": false,
        "voice_setting": { "voice_id": voice_id },
        "audio_setting": {
            "sample_rate": OUTPUT_RATE,
            "format": "pcm",
            "channel": 1,
        },
    })
}

/// True when the bytes look like an MP3 stream: an ID3 tag, or an MPEG
/// audio frame sync with a plausible header.
///
/// Raw PCM has no header, so a provider that ignored the PCM request and
/// answered MP3 is recognised here instead of being played as noise.
fn looks_like_mp3(bytes: &[u8]) -> bool {
    if bytes.starts_with(b"ID3") {
        return true;
    }
    if bytes.len() < 3 {
        return false;
    }
    // Frame sync: eleven set bits.
    if bytes[0] != 0xFF || bytes[1] & 0xE0 != 0xE0 {
        return false;
    }
    let version = (bytes[1] >> 3) & 0b11;
    let layer = (bytes[1] >> 1) & 0b11;
    let bitrate = (bytes[2] >> 4) & 0b1111;
    let sample_rate = (bytes[2] >> 2) & 0b11;
    // Reserved version, reserved layer, and the forbidden/free bitrate and
    // reserved sample-rate indices never appear in a real frame header.
    version != 0b01 && layer != 0 && bitrate != 0 && bitrate != 0b1111 && sample_rate != 0b11
}

/// Wrap cloud audio as the canonical PCM chunk, refusing anything that is
/// not PCM.
fn pcm_chunk(bytes: &[u8], provider: &str) -> Result<AudioChunk> {
    if bytes.is_empty() {
        return Err(XeloxyError::Voice(format!(
            "{provider} tts returned no audio"
        )));
    }
    if looks_like_mp3(bytes) {
        return Err(XeloxyError::Voice(format!(
            "{provider} tts returned MP3 audio instead of the requested PCM; refusing to mislabel it"
        )));
    }
    Ok(chunk(base64_encode(bytes)))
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

/// A short unique suffix for temporary file names.
///
/// The name is drawn from the random source rather than from the process id
/// and a counter, so another program on this machine cannot guess where the
/// synthesised speech is going to be written.
fn unique_suffix() -> String {
    uuid::Uuid::new_v4().to_string()
}

/// The voice id without the `<provider>/` prefix, as the APIs expect it.
fn bare_voice_id(voice: &VoiceProfile) -> &str {
    voice.id.rsplit('/').next().unwrap_or(&voice.id)
}

/// Magpie Multilingual speaks these languages. Choose the language from the
/// script of the reply so a reply in one of them is not read as English.
fn nvidia_language_for(text: &str, configured: &str) -> String {
    let has = |start: char, end: char| text.chars().any(|ch| ch >= start && ch <= end);
    if has('\u{0900}', '\u{097F}') {
        return "hi-IN".to_string();
    }
    if has('\u{0600}', '\u{06FF}') {
        return "ar-XA".to_string();
    }
    if has('\u{3040}', '\u{30FF}') {
        return "ja-JP".to_string();
    }
    if has('\u{AC00}', '\u{D7AF}') {
        return "ko-KR".to_string();
    }
    if has('\u{4E00}', '\u{9FFF}') {
        return "zh-CN".to_string();
    }
    if configured.trim().is_empty() {
        "en-US".to_string()
    } else {
        configured.trim().to_string()
    }
}

/// The NVIDIA voice to request, when the profile names a real voice.
///
/// The known engine profiles (`magpie-tts-multilingual` and friends) are
/// model names rather than voice names, so the service picks its own default
/// for those.
fn nvidia_voice_name(voice: &VoiceProfile) -> Option<String> {
    let bare = bare_voice_id(voice);
    if bare.starts_with("magpie-tts-")
        || bare.starts_with("fastpitch-")
        || bare.starts_with("parakeet-")
    {
        return None;
    }
    Some(bare.to_string())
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

    #[cfg(windows)]
    #[tokio::test]
    async fn windows_sapi_synthesizes_audio() {
        let engine = TtsEngine::new();
        let profile = VoiceProfile {
            id: "local/sapi".to_string(),
            provider_id: "local".to_string(),
            engine: "sapi".to_string(),
            display_name: "Windows SAPI TTS (local)".to_string(),
            language: "en-US".to_string(),
            gender: Some("female".to_string()),
            quality: 45,
            latency_ms: 250,
            local: true,
            available: true,
        };
        let chunk = engine
            .synthesize(&profile, "Hello, I am your assistant.", None)
            .await
            .expect("SAPI must synthesize on Windows");
        assert!(!chunk.pcm_base64.is_empty());
        assert_eq!(chunk.sample_rate, 24_000);
    }

    #[test]
    fn cloud_requests_ask_for_pcm() {
        let openai = openai_payload("alloy", "hello");
        assert_eq!(openai["response_format"], "pcm");
        assert_eq!(openai["voice"], "alloy");
        assert_eq!(openai["input"], "hello");

        assert_eq!(
            elevenlabs_url("voice-123"),
            "https://api.elevenlabs.io/v1/text-to-speech/voice-123?output_format=pcm_24000"
        );
        assert_eq!(elevenlabs_payload("hello")["text"], "hello");

        let minimax = minimax_payload("turbo", "hello");
        assert_eq!(minimax["audio_setting"]["sample_rate"], 24_000);
        assert_eq!(minimax["audio_setting"]["format"], "pcm");
        assert_eq!(minimax["audio_setting"]["channel"], 1);
    }

    #[test]
    fn mp3_bodies_are_refused_instead_of_mislabelled_as_pcm() {
        // ID3-tagged MP3.
        let mut id3 = b"ID3".to_vec();
        id3.extend_from_slice(&[0x04, 0x00, 0x00, 0x00, 0x00, 0x00, 0x21]);
        assert!(looks_like_mp3(&id3));
        let error = pcm_chunk(&id3, "openai").expect_err("ID3 must be refused");
        assert!(error.to_string().contains("MP3"), "{error}");

        // A bare MPEG frame: sync, MPEG-1 Layer III, 128 kbps, 44.1 kHz.
        let frame = [0xFF, 0xFB, 0x90, 0x00, 0x00, 0x00];
        assert!(looks_like_mp3(&frame));
        assert!(pcm_chunk(&frame, "elevenlabs").is_err());
        assert!(pcm_chunk(&frame, "minimax").is_err());
    }

    #[test]
    fn real_pcm_is_accepted() {
        // Quiet 16-bit samples, including a loud one whose bytes are not a
        // frame sync.
        let pcm: Vec<u8> = [0i16, 120, -240, 30_000, -30_000]
            .iter()
            .flat_map(|sample| sample.to_le_bytes())
            .collect();
        assert!(!looks_like_mp3(&pcm));
        let chunk = pcm_chunk(&pcm, "openai").expect("pcm is accepted");
        assert_eq!(chunk.sample_rate, 24_000);
        assert_eq!(chunk.channels, 1);
        assert!(pcm_chunk(&[], "openai").is_err());
    }
}
