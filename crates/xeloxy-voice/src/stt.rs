//! Multi provider speech to text.
//!
//! [`SttEngine::transcribe`] dispatches on the profile's engine family.
//! Multipart request bodies are built by hand (no multipart crate): the
//! boundary and body bytes are constructed in [`multipart_body`].

use std::sync::atomic::{AtomicU64, Ordering};
use std::time::Duration;

use xeloxy_core::{HideConsole, Result, VoiceProfile, XeloxyError};

use crate::discovery::{find_on_path, read_body};

const HTTP_TIMEOUT: Duration = Duration::from_secs(60);
/// A local whisper run gets more time: the Python tool loads a model first.
const LOCAL_WHISPER_TIMEOUT: Duration = Duration::from_secs(180);

const GROQ_TRANSCRIPTIONS_URL: &str = "https://api.groq.com/openai/v1/audio/transcriptions";
const NVIDIA_TRANSCRIPTIONS_URL: &str = "https://integrate.api.nvidia.com/v1/audio/transcriptions";
const OPENAI_TRANSCRIPTIONS_URL: &str = "https://api.openai.com/v1/audio/transcriptions";

static BOUNDARY_COUNTER: AtomicU64 = AtomicU64::new(0);

/// Speech to text engine.
pub struct SttEngine {
    client: reqwest::Client,
}

impl Default for SttEngine {
    fn default() -> Self {
        Self::new()
    }
}

impl SttEngine {
    /// Create an STT engine with a 60 second request timeout.
    pub fn new() -> Self {
        let client = reqwest::Client::builder()
            .timeout(HTTP_TIMEOUT)
            .user_agent("xeloxy-voice/0.1")
            .build()
            .unwrap_or_else(|_| reqwest::Client::new());
        Self { client }
    }

    /// Transcribe mono 16 bit PCM bytes with the engine described by
    /// `profile`. `api_key` is required for every cloud engine; the local
    /// whisper.cpp engine ignores it.
    pub async fn transcribe(
        &self,
        profile: &VoiceProfile,
        pcm_bytes: &[u8],
        api_key: Option<&str>,
    ) -> Result<String> {
        if pcm_bytes.is_empty() {
            return Err(XeloxyError::Voice("stt received no audio".to_string()));
        }
        let engine = profile.engine.to_ascii_lowercase();
        if engine.contains("parakeet") {
            self.transcribe_nvidia(pcm_bytes, api_key).await
        } else if engine.contains("whisper-cpp") || (profile.local && engine.contains("whisper")) {
            self.transcribe_local(pcm_bytes).await
        } else if engine.contains("whisper") {
            match profile.provider_id.as_str() {
                "groq" => self.transcribe_groq(pcm_bytes, api_key).await,
                "openai" => self.transcribe_openai(pcm_bytes, api_key).await,
                other => Err(XeloxyError::Voice(format!(
                    "unsupported stt provider `{other}`"
                ))),
            }
        } else {
            Err(XeloxyError::Voice(format!(
                "unsupported stt engine `{}`",
                profile.engine
            )))
        }
    }

    /// Groq Whisper: multipart `file` + `model=whisper-large-v3-turbo`.
    async fn transcribe_groq(&self, pcm_bytes: &[u8], api_key: Option<&str>) -> Result<String> {
        let key = require_key(api_key, "groq")?;
        let boundary = next_boundary();
        let body = multipart_body(
            &boundary,
            &[("model", "whisper-large-v3-turbo")],
            "audio.wav",
            "audio/wav",
            &crate::codec::wav_bytes(pcm_bytes, 16_000),
        );
        let response = self
            .client
            .post(GROQ_TRANSCRIPTIONS_URL)
            .bearer_auth(key)
            .header(
                reqwest::header::CONTENT_TYPE,
                format!("multipart/form-data; boundary={boundary}"),
            )
            .body(body)
            .send()
            .await
            .map_err(|error| XeloxyError::Voice(format!("groq stt request failed: {error}")))?;
        let bytes = read_body(response, "groq").await?;
        Ok(transcript_from_json(&bytes, "groq"))
    }

    /// NVIDIA Parakeet: multipart `file` upload.
    async fn transcribe_nvidia(&self, pcm_bytes: &[u8], api_key: Option<&str>) -> Result<String> {
        let key = require_key(api_key, "nvidia")?;
        let boundary = next_boundary();
        let body = multipart_body(
            &boundary,
            &[],
            "audio.wav",
            "audio/wav",
            &crate::codec::wav_bytes(pcm_bytes, 16_000),
        );
        let response = self
            .client
            .post(NVIDIA_TRANSCRIPTIONS_URL)
            .bearer_auth(key)
            .header(
                reqwest::header::CONTENT_TYPE,
                format!("multipart/form-data; boundary={boundary}"),
            )
            .body(body)
            .send()
            .await
            .map_err(|error| XeloxyError::Voice(format!("nvidia stt request failed: {error}")))?;
        let bytes = read_body(response, "nvidia").await?;
        Ok(transcript_from_json(&bytes, "nvidia"))
    }

    /// OpenAI Whisper: multipart `file` + `model=whisper-1`.
    async fn transcribe_openai(&self, pcm_bytes: &[u8], api_key: Option<&str>) -> Result<String> {
        let key = require_key(api_key, "openai")?;
        let boundary = next_boundary();
        let body = multipart_body(
            &boundary,
            &[("model", "whisper-1")],
            "audio.wav",
            "audio/wav",
            &crate::codec::wav_bytes(pcm_bytes, 16_000),
        );
        let response = self
            .client
            .post(OPENAI_TRANSCRIPTIONS_URL)
            .bearer_auth(key)
            .header(
                reqwest::header::CONTENT_TYPE,
                format!("multipart/form-data; boundary={boundary}"),
            )
            .body(body)
            .send()
            .await
            .map_err(|error| XeloxyError::Voice(format!("openai stt request failed: {error}")))?;
        let bytes = read_body(response, "openai").await?;
        Ok(transcript_from_json(&bytes, "openai"))
    }

    /// Local speech to text: write the PCM to a temporary WAV file and run a
    /// local whisper binary over it.
    ///
    /// Two dialects exist and they are not interchangeable: whisper.cpp ships
    /// as `whisper-cli` and prints the transcript on stdout, while the Python
    /// `whisper` command line tool takes different arguments and writes a
    /// text file. Each gets its own runner.
    async fn transcribe_local(&self, pcm_bytes: &[u8]) -> Result<String> {
        let wav_path = std::env::temp_dir().join(format!("xeloxy-voice-{}.wav", next_boundary()));
        write_wav(&wav_path, pcm_bytes, 16_000)
            .map_err(|error| XeloxyError::Voice(format!("failed to write temp wav: {error}")))?;

        let result = if let Some(binary) = find_on_path(&["whisper-cli", "whisper-cli.exe"]) {
            self.run_whisper_cpp(&binary, &wav_path).await
        } else if let Some(binary) = find_on_path(&["whisper", "whisper.exe"]) {
            self.run_whisper_python(&binary, &wav_path).await
        } else {
            Err(XeloxyError::Voice(
                "no local whisper binary found on PATH (looked for whisper-cli and whisper)"
                    .to_string(),
            ))
        };

        // Remove the temp file no matter how the run went.
        let _ = std::fs::remove_file(&wav_path);
        result
    }

    /// whisper.cpp: `whisper-cli -f audio.wav -otxt` prints the transcript.
    async fn run_whisper_cpp(
        &self,
        binary: &std::path::Path,
        wav: &std::path::Path,
    ) -> Result<String> {
        let output = tokio::time::timeout(
            LOCAL_WHISPER_TIMEOUT,
            tokio::process::Command::new(binary)
                .arg("-f")
                .arg(wav)
                .arg("-otxt")
                .stdout(std::process::Stdio::piped())
                .stderr(std::process::Stdio::piped())
                // A desktop application must not open a console window
                // every time it transcribes.
                .hide_console()
                .output(),
        )
        .await
        .map_err(|_| XeloxyError::Voice("whisper-cli timed out while transcribing".to_string()))
        .and_then(|result| {
            result
                .map_err(|error| XeloxyError::Voice(format!("failed to run whisper-cli: {error}")))
        })?;

        if !output.status.success() {
            let stderr = String::from_utf8_lossy(&output.stderr);
            return Err(XeloxyError::Voice(format!(
                "whisper-cli exited with {}: {}",
                output.status,
                stderr.chars().take(200).collect::<String>()
            )));
        }
        Ok(parse_whisper_stdout(&String::from_utf8_lossy(
            &output.stdout,
        )))
    }

    /// Python whisper: `whisper audio.wav --model small --output_dir dir
    /// --output_format txt` writes `<stem>.txt` next to the audio.
    async fn run_whisper_python(
        &self,
        binary: &std::path::Path,
        wav: &std::path::Path,
    ) -> Result<String> {
        let out_dir = std::env::temp_dir().join(format!("xeloxy-whisper-{}", next_boundary()));
        std::fs::create_dir_all(&out_dir).map_err(|error| {
            XeloxyError::Voice(format!("failed to create whisper output dir: {error}"))
        })?;

        let model = cached_whisper_model().unwrap_or_else(|| "base".to_string());
        let mut command = tokio::process::Command::new(binary);
        command
            .arg(wav)
            .arg("--model")
            .arg(&model)
            .arg("--output_dir")
            .arg(&out_dir)
            .arg("--output_format")
            .arg("txt");
        if let Some(cache) = whisper_cache_dir() {
            command.arg("--model_dir").arg(cache);
        }
        // A desktop application must not open a console window every time
        // it transcribes.
        command.hide_console();

        let output = tokio::time::timeout(
            LOCAL_WHISPER_TIMEOUT,
            command
                .stdout(std::process::Stdio::piped())
                .stderr(std::process::Stdio::piped())
                .output(),
        )
        .await
        .map_err(|_| XeloxyError::Voice("whisper timed out while transcribing".to_string()))
        .and_then(|result| {
            result.map_err(|error| XeloxyError::Voice(format!("failed to run whisper: {error}")))
        })?;

        let stem = wav
            .file_stem()
            .map(|stem| stem.to_string_lossy().to_string())
            .unwrap_or_default();
        let transcript_path = out_dir.join(format!("{stem}.txt"));
        let transcript = std::fs::read_to_string(&transcript_path).unwrap_or_default();
        let _ = std::fs::remove_dir_all(&out_dir);

        if !output.status.success() && transcript.trim().is_empty() {
            let stderr = String::from_utf8_lossy(&output.stderr);
            return Err(XeloxyError::Voice(format!(
                "whisper exited with {}: {}",
                output.status,
                stderr.chars().take(200).collect::<String>()
            )));
        }
        Ok(transcript.trim().to_string())
    }
}

/// The directory the Python whisper command line tool caches models in.
fn whisper_cache_dir() -> Option<std::path::PathBuf> {
    if let Ok(dir) = std::env::var("XELOXY_WHISPER_MODEL_DIR") {
        if !dir.trim().is_empty() {
            return Some(std::path::PathBuf::from(dir));
        }
    }
    let home = std::env::var_os("HOME").or_else(|| std::env::var_os("USERPROFILE"))?;
    let dir = std::path::PathBuf::from(home)
        .join(".cache")
        .join("whisper");
    dir.is_dir().then_some(dir)
}

/// The best Python whisper model that is already downloaded.
///
/// The command line tool downloads a model on demand, which is a large and
/// slow operation, so an already cached model is preferred.
fn cached_whisper_model() -> Option<String> {
    cached_whisper_model_in(&whisper_cache_dir()?)
}

/// The best already downloaded model inside a whisper cache directory.
fn cached_whisper_model_in(dir: &std::path::Path) -> Option<String> {
    for name in ["small", "base", "tiny", "medium", "large-v3", "large"] {
        if dir.join(format!("{name}.pt")).is_file() {
            return Some(name.to_string());
        }
    }
    None
}

/// Build a `multipart/form-data` body by hand.
///
/// `fields` are simple `name=value` text parts emitted before the binary
/// `file` part.
fn multipart_body(
    boundary: &str,
    fields: &[(&str, &str)],
    filename: &str,
    content_type: &str,
    file: &[u8],
) -> Vec<u8> {
    let mut body = Vec::with_capacity(file.len() + 512);
    for (name, value) in fields {
        body.extend_from_slice(
            format!(
                "--{boundary}\r\nContent-Disposition: form-data; name=\"{name}\"\r\n\r\n{value}\r\n"
            )
            .as_bytes(),
        );
    }
    body.extend_from_slice(
        format!(
            "--{boundary}\r\nContent-Disposition: form-data; name=\"file\"; filename=\"{filename}\"\r\nContent-Type: {content_type}\r\n\r\n"
        )
        .as_bytes(),
    );
    body.extend_from_slice(file);
    body.extend_from_slice(format!("\r\n--{boundary}--\r\n").as_bytes());
    body
}

/// A unique multipart boundary derived from the clock and a counter.
fn next_boundary() -> String {
    let counter = BOUNDARY_COUNTER.fetch_add(1, Ordering::Relaxed);
    let nanos = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|elapsed| elapsed.as_nanos())
        .unwrap_or(0);
    format!("xeloxy-voice-{nanos:032x}-{counter:08x}")
}

/// Extract the transcript from a JSON response with a `text` field, falling
/// back to the raw body text.
fn transcript_from_json(body: &[u8], provider: &str) -> String {
    if let Ok(value) = serde_json::from_slice::<serde_json::Value>(body) {
        if let Some(text) = value.get("text").and_then(|v| v.as_str()) {
            return text.to_string();
        }
    }
    let raw = String::from_utf8_lossy(body).trim().to_string();
    if raw.is_empty() {
        tracing::debug!(provider, "stt response was empty");
    }
    raw
}

/// Collapse whisper.cpp stdout lines (`[00:00:00.000 --> 00:00:02.000] text`)
/// into a single transcript string.
fn parse_whisper_stdout(stdout: &str) -> String {
    let mut lines: Vec<String> = Vec::new();
    for line in stdout.lines() {
        let trimmed = line.trim();
        if trimmed.is_empty() {
            continue;
        }
        let text = if trimmed.starts_with('[') {
            match trimmed.find("] ") {
                Some(index) => trimmed[index + 2..].trim(),
                None => trimmed,
            }
        } else {
            trimmed
        };
        if !text.is_empty() {
            lines.push(text.to_string());
        }
    }
    lines.join(" ")
}

/// Write mono 16 bit PCM bytes as a canonical 44 byte header WAV file.
fn write_wav(path: &std::path::Path, pcm: &[u8], sample_rate: u32) -> std::io::Result<()> {
    std::fs::write(path, crate::codec::wav_bytes(pcm, sample_rate))
}

/// Map a missing key to a descriptive error.
fn require_key<'a>(api_key: Option<&'a str>, provider: &str) -> Result<&'a str> {
    api_key
        .filter(|key| !key.trim().is_empty())
        .ok_or_else(|| XeloxyError::Voice(format!("{provider} stt requires an api key")))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn profile(engine: &str, provider_id: &str, local: bool) -> VoiceProfile {
        VoiceProfile {
            id: format!("{provider_id}/{engine}"),
            provider_id: provider_id.to_string(),
            engine: engine.to_string(),
            display_name: engine.to_string(),
            language: "en-US".to_string(),
            gender: None,
            quality: 80,
            latency_ms: 200,
            local,
            available: true,
        }
    }

    #[test]
    fn multipart_body_has_correct_structure() {
        let body = multipart_body(
            "BOUNDARY",
            &[("model", "whisper-large-v3-turbo")],
            "audio.wav",
            "audio/wav",
            &[0xde, 0xad, 0xbe, 0xef],
        );
        let text = String::from_utf8_lossy(&body);
        assert!(text.starts_with("--BOUNDARY\r\n"));
        assert!(text.contains(
            "Content-Disposition: form-data; name=\"model\"\r\n\r\nwhisper-large-v3-turbo\r\n"
        ));
        assert!(
            text.contains("Content-Disposition: form-data; name=\"file\"; filename=\"audio.wav\"")
        );
        assert!(text.contains("Content-Type: audio/wav"));
        assert!(text.ends_with("\r\n--BOUNDARY--\r\n"));
        // The binary payload must survive verbatim.
        assert!(body
            .windows(4)
            .any(|window| window == [0xde, 0xad, 0xbe, 0xef]));
    }

    #[test]
    fn boundaries_are_unique() {
        let a = next_boundary();
        let b = next_boundary();
        assert_ne!(a, b);
        assert!(a.starts_with("xeloxy-voice-"));
    }

    #[test]
    fn transcript_parsing_prefers_text_field() {
        let json = br#"{"text":"hello world"}"#;
        assert_eq!(transcript_from_json(json, "groq"), "hello world");
        assert_eq!(transcript_from_json(b"not json", "groq"), "not json");
        assert_eq!(transcript_from_json(b"", "groq"), "");
    }

    #[test]
    fn whisper_stdout_parsing_strips_timestamps() {
        let stdout = "[00:00:00.000 --> 00:00:02.000]  Hello there.\n[00:00:02.000 --> 00:00:04.500]  General Kenobi.\n";
        assert_eq!(parse_whisper_stdout(stdout), "Hello there. General Kenobi.");
        assert_eq!(parse_whisper_stdout(""), "");
        assert_eq!(parse_whisper_stdout("plain line"), "plain line");
    }

    #[tokio::test]
    async fn transcribe_requires_api_key_for_cloud_engines() {
        let engine = SttEngine::new();
        let error = engine
            .transcribe(
                &profile("whisper-large-v3-turbo", "groq", false),
                &[0u8; 64],
                None,
            )
            .await
            .expect_err("missing key must fail");
        assert!(error.to_string().contains("api key"));
    }

    #[tokio::test]
    async fn transcribe_rejects_empty_audio_and_unknown_engines() {
        let engine = SttEngine::new();
        let error = engine
            .transcribe(
                &profile("whisper-large-v3-turbo", "groq", false),
                &[],
                Some("key"),
            )
            .await
            .expect_err("empty audio must fail");
        assert!(error.to_string().contains("no audio"));

        let error = engine
            .transcribe(
                &profile("telepathy", "test", false),
                &[0u8; 64],
                Some("key"),
            )
            .await
            .expect_err("unknown engine must fail");
        assert!(error.to_string().contains("unsupported stt engine"));
    }

    #[test]
    fn wav_header_is_canonical() {
        let path = std::env::temp_dir().join(format!("xeloxy-voice-test-{}.wav", next_boundary()));
        write_wav(&path, &[0, 1, 2, 3], 16_000).expect("wav write");
        let bytes = std::fs::read(&path).expect("wav read");
        let _ = std::fs::remove_file(&path);
        assert_eq!(&bytes[0..4], b"RIFF");
        assert_eq!(&bytes[8..12], b"WAVE");
        assert_eq!(&bytes[12..16], b"fmt ");
        // 44 byte header + 4 data bytes.
        assert_eq!(bytes.len(), 48);
        assert_eq!(
            u32::from_le_bytes([bytes[40], bytes[41], bytes[42], bytes[43]]),
            4
        );
    }

    #[test]
    fn cached_model_prefers_the_best_downloaded_one() {
        let dir = std::env::temp_dir().join(format!("xeloxy-whisper-cache-{}", next_boundary()));
        std::fs::create_dir_all(&dir).expect("cache dir");
        assert_eq!(cached_whisper_model_in(&dir), None);

        std::fs::write(dir.join("base.pt"), b"stub").expect("base model");
        assert_eq!(cached_whisper_model_in(&dir).as_deref(), Some("base"));

        std::fs::write(dir.join("small.pt"), b"stub").expect("small model");
        assert_eq!(cached_whisper_model_in(&dir).as_deref(), Some("small"));

        let _ = std::fs::remove_dir_all(&dir);
    }
}
