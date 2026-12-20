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
/// How long the warm worker may take to load its model.
const WORKER_LOAD_TIMEOUT: Duration = Duration::from_secs(120);
/// How long the warm worker may take to answer one piece of work.
const WORKER_REPLY_TIMEOUT: Duration = Duration::from_secs(120);

/// The worker that keeps the speech to text model loaded.
const WORKER_SCRIPT: &str = include_str!("worker.py");

const GROQ_TRANSCRIPTIONS_URL: &str = "https://api.groq.com/openai/v1/audio/transcriptions";
/// Hosted NVIDIA Parakeet CTC endpoint. The general
/// `integrate.api.nvidia.com/v1/audio/transcriptions` route returns 404.
const NVIDIA_TRANSCRIPTIONS_URL: &str =
    "https://1598d209-5e27-4d3c-8079-4751568b1081.invocation.api.nvcf.nvidia.com/v1/audio/transcriptions";
/// Hosted NVIDIA Whisper Large v3 endpoint. Whisper detects the spoken
/// language, including Bengali, when the language is `multi`.
const NVIDIA_WHISPER_TRANSCRIPTIONS_URL: &str =
    "https://b702f636-f60c-4a3d-a6f4-f3568c13bd7d.invocation.api.nvcf.nvidia.com/v1/audio/transcriptions";
const OPENAI_TRANSCRIPTIONS_URL: &str = "https://api.openai.com/v1/audio/transcriptions";

static BOUNDARY_COUNTER: AtomicU64 = AtomicU64::new(0);

/// Speech to text engine.
pub struct SttEngine {
    client: reqwest::Client,
    /// The warm local worker, when one is running.
    worker: tokio::sync::Mutex<WorkerState>,
}

/// The state of the warm local worker.
enum WorkerState {
    /// No worker has been tried yet.
    Fresh,
    /// A worker is running with its model loaded.
    Ready(Box<LocalWorker>),
    /// The worker cannot run on this machine, so the command line tool is
    /// used instead.
    Unavailable,
}

/// What went wrong in the warm worker.
enum WorkerError {
    /// The worker answered, but could not do the work. The worker is still
    /// alive and is kept.
    Refused(String),
    /// The worker is gone. It is dropped and not started again.
    Gone(String),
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
        Self {
            client,
            worker: tokio::sync::Mutex::new(WorkerState::Fresh),
        }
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
        if engine.contains("nvidia-whisper") {
            self.transcribe_nvidia_whisper(pcm_bytes, api_key).await
        } else if engine.contains("parakeet") {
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

    /// Transcribe with NVIDIA Nemotron 3 Nano Omni through the hosted chat
    /// completions API. Used when the dedicated speech recognition function
    /// is not available to the account. This model supports English speech.
    pub async fn transcribe_nvidia_omni(
        &self,
        pcm_bytes: &[u8],
        api_key: Option<&str>,
    ) -> Result<String> {
        let key = require_key(api_key, "nvidia")?;
        let wav = crate::codec::wav_bytes(pcm_bytes, 16_000);
        let audio = format!(
            "data:audio/wav;base64,{}",
            crate::codec::base64_encode(&wav)
        );
        let body = serde_json::json!({
            "model": "nvidia/nemotron-3-nano-omni-30b-a3b-reasoning",
            "messages": [{
                "role": "user",
                "content": [
                    { "type": "audio_url", "audio_url": { "url": audio } },
                    { "type": "text", "text": "Transcribe this audio exactly as spoken, in the language and writing system the speaker used. Return only the transcript, with no explanation." }
                ]
            }],
            "max_tokens": 1024,
            "temperature": 0.2,
            "chat_template_kwargs": { "enable_thinking": false }
        });
        let response = self
            .client
            .post("https://integrate.api.nvidia.com/v1/chat/completions")
            .bearer_auth(key)
            .json(&body)
            .send()
            .await
            .map_err(|error| {
                XeloxyError::Voice(format!("nvidia omni transcription request failed: {error}"))
            })?;
        let status = response.status();
        let bytes = response.bytes().await.map_err(|error| {
            XeloxyError::Voice(format!(
                "nvidia omni transcription response failed: {error}"
            ))
        })?;
        if !status.is_success() {
            return Err(XeloxyError::Voice(format!(
                "nvidia omni transcription failed: HTTP {} {}",
                status.as_u16(),
                String::from_utf8_lossy(&bytes)
                    .chars()
                    .take(240)
                    .collect::<String>()
            )));
        }
        let value: serde_json::Value = serde_json::from_slice(&bytes).map_err(|error| {
            XeloxyError::Voice(format!(
                "nvidia omni transcription returned invalid json: {error}"
            ))
        })?;
        let text = value
            .pointer("/choices/0/message/content")
            .and_then(|item| item.as_str())
            .unwrap_or("")
            .trim()
            .to_string();
        Ok(text)
    }

    /// NVIDIA-hosted Whisper Large v3, with automatic language detection.
    async fn transcribe_nvidia_whisper(
        &self,
        pcm_bytes: &[u8],
        api_key: Option<&str>,
    ) -> Result<String> {
        let key = require_key(api_key, "nvidia")?;
        let boundary = next_boundary();
        let body = multipart_body(
            &boundary,
            &[("language", "multi")],
            "audio.wav",
            "audio/wav",
            &crate::codec::wav_bytes(pcm_bytes, 16_000),
        );
        let response = self
            .client
            .post(NVIDIA_WHISPER_TRANSCRIPTIONS_URL)
            .bearer_auth(key)
            .header(
                reqwest::header::CONTENT_TYPE,
                format!("multipart/form-data; boundary={boundary}"),
            )
            .body(body)
            .send()
            .await
            .map_err(|error| {
                XeloxyError::Voice(format!("nvidia whisper request failed: {error}"))
            })?;
        let bytes = read_body(response, "nvidia whisper").await?;
        Ok(transcript_from_json(&bytes, "nvidia whisper"))
    }

    /// NVIDIA Parakeet: multipart `file` upload.
    async fn transcribe_nvidia(&self, pcm_bytes: &[u8], api_key: Option<&str>) -> Result<String> {
        let key = require_key(api_key, "nvidia")?;
        let boundary = next_boundary();
        let body = multipart_body(
            &boundary,
            &[("language", "en-US")],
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
    ///
    /// The command line tool loads its model on every run, and the load is
    /// most of the time a transcription takes. A warm worker loads the model
    /// once and stays alive, so the work after the first one is only the
    /// transcription. The worker is used when it can run; the command line
    /// tool is the fallback when it cannot.
    async fn transcribe_local(&self, pcm_bytes: &[u8]) -> Result<String> {
        let wav_path = std::env::temp_dir().join(format!("xeloxy-voice-{}.wav", unique_name()));
        write_wav(&wav_path, pcm_bytes, 16_000)
            .map_err(|error| XeloxyError::Voice(format!("failed to write temp wav: {error}")))?;

        let result = match self.transcribe_with_worker(&wav_path).await {
            Ok(text) => Ok(text),
            Err(WorkerError::Refused(message)) => Err(XeloxyError::Voice(message)),
            Err(WorkerError::Gone(message)) => {
                // The worker is not usable on this machine, so the command
                // line tool takes the work.
                let _ = message;
                self.transcribe_with_cli(&wav_path).await
            }
        };

        // Remove the temp file no matter how the run went.
        let _ = std::fs::remove_file(&wav_path);
        result
    }

    /// The command line tool, which loads its model on every run.
    async fn transcribe_with_cli(&self, wav_path: &std::path::Path) -> Result<String> {
        if let Some(binary) = find_on_path(&["whisper-cli", "whisper-cli.exe"]) {
            self.run_whisper_cpp(&binary, wav_path).await
        } else if let Some(binary) = find_on_path(&["whisper", "whisper.exe"]) {
            self.run_whisper_python(&binary, wav_path).await
        } else {
            Err(XeloxyError::Voice(
                "no local whisper binary found on PATH (looked for whisper-cli and whisper)"
                    .to_string(),
            ))
        }
    }

    /// The warm worker, started when it is needed and kept for the next
    /// piece of work.
    async fn transcribe_with_worker(
        &self,
        wav_path: &std::path::Path,
    ) -> std::result::Result<String, WorkerError> {
        let mut state = self.worker.lock().await;
        if matches!(*state, WorkerState::Unavailable) {
            return Err(WorkerError::Gone(
                "the warm speech to text worker is not available on this machine".to_string(),
            ));
        }
        if let WorkerState::Ready(worker) = &mut *state {
            return match worker.transcribe(wav_path).await {
                Ok(text) => Ok(text),
                Err(WorkerError::Refused(message)) => Err(WorkerError::Refused(message)),
                Err(WorkerError::Gone(message)) => {
                    *state = WorkerState::Unavailable;
                    Err(WorkerError::Gone(message))
                }
            };
        }

        let mut worker = match LocalWorker::start().await {
            Ok(worker) => worker,
            Err(message) => {
                *state = WorkerState::Unavailable;
                return Err(WorkerError::Gone(message));
            }
        };
        let outcome = worker.transcribe(wav_path).await;
        match outcome {
            Ok(text) => {
                *state = WorkerState::Ready(Box::new(worker));
                Ok(text)
            }
            Err(WorkerError::Refused(message)) => {
                // The worker is alive and answered, so it is kept.
                *state = WorkerState::Ready(Box::new(worker));
                Err(WorkerError::Refused(message))
            }
            Err(WorkerError::Gone(message)) => {
                *state = WorkerState::Unavailable;
                Err(WorkerError::Gone(message))
            }
        }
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
                // Detect the spoken language instead of assuming English,
                // so speech in Bangla and other languages is transcribed
                // in the language it was spoken.
                .arg("-l")
                .arg("auto")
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
        let out_dir = std::env::temp_dir().join(format!("xeloxy-whisper-{}", unique_name()));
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

/// The warm speech to text worker.
///
/// The worker is a Python process that loads the model once and then answers
/// one piece of work at a time. The protocol is one line each way: a path
/// in, a line out.
struct LocalWorker {
    child: tokio::process::Child,
    stdin: tokio::process::ChildStdin,
    stdout: tokio::io::BufReader<tokio::process::ChildStdout>,
    /// The script that was written for this worker, removed when it goes.
    script: std::path::PathBuf,
}

impl LocalWorker {
    /// Start the worker and wait for it to say that the model is loaded.
    async fn start() -> std::result::Result<Self, String> {
        let python = find_on_path(&["python", "python.exe", "python3", "python3.exe"])
            .ok_or_else(|| "no Python interpreter was found on PATH".to_string())?;
        let model = cached_faster_whisper_model().unwrap_or_else(|| "base".to_string());

        let script = std::env::temp_dir().join(format!("xeloxy-whisper-{}.py", unique_name()));
        std::fs::write(&script, WORKER_SCRIPT)
            .map_err(|error| format!("failed to write the speech to text worker: {error}"))?;

        let mut child = match tokio::process::Command::new(&python)
            .arg(&script)
            .arg(&model)
            .stdin(std::process::Stdio::piped())
            .stdout(std::process::Stdio::piped())
            .stderr(std::process::Stdio::piped())
            // A desktop application must not open a console window.
            .hide_console()
            .spawn()
        {
            Ok(child) => child,
            Err(error) => {
                let _ = std::fs::remove_file(&script);
                return Err(format!(
                    "failed to start the speech to text worker: {error}"
                ));
            }
        };
        let stdin = match child.stdin.take() {
            Some(stdin) => stdin,
            None => {
                let _ = std::fs::remove_file(&script);
                return Err("the speech to text worker has no input".to_string());
            }
        };
        let stdout = match child.stdout.take() {
            Some(stdout) => stdout,
            None => {
                let _ = std::fs::remove_file(&script);
                return Err("the speech to text worker has no output".to_string());
            }
        };
        let mut worker = Self {
            child,
            stdin,
            stdout: tokio::io::BufReader::new(stdout),
            script,
        };

        // The worker says it is ready once the model is loaded. A worker
        // that cannot load the model says nothing and goes away.
        match worker.read_line(WORKER_LOAD_TIMEOUT).await {
            Ok(line) if line.trim() == "__ready__" => Ok(worker),
            Ok(line) => {
                let _ = worker.stop().await;
                Err(format!(
                    "the speech to text worker answered in a way the app does not understand: {}",
                    line.trim().chars().take(120).collect::<String>()
                ))
            }
            Err(message) => {
                let _ = worker.stop().await;
                Err(message)
            }
        }
    }

    /// Transcribe one WAV file with the warm model.
    async fn transcribe(
        &mut self,
        wav: &std::path::Path,
    ) -> std::result::Result<String, WorkerError> {
        use tokio::io::AsyncWriteExt;
        self.stdin
            .write_all(format!("{}\n", wav.display()).as_bytes())
            .await
            .map_err(|error| {
                WorkerError::Gone(format!(
                    "the speech to text worker stopped accepting work: {error}"
                ))
            })?;
        let _ = self.stdin.flush().await;

        let line = self
            .read_line(WORKER_REPLY_TIMEOUT)
            .await
            .map_err(WorkerError::Gone)?;
        let line = line.trim_end();
        if let Some(text) = line.strip_prefix("__ok__") {
            return Ok(text.trim().to_string());
        }
        if let Some(message) = line.strip_prefix("__error__") {
            return Err(WorkerError::Refused(format!(
                "the speech to text worker could not transcribe: {}",
                message.trim()
            )));
        }
        Err(WorkerError::Refused(
            "the speech to text worker answered in a way the app does not understand".to_string(),
        ))
    }

    /// Read one line from the worker.
    async fn read_line(&mut self, timeout: Duration) -> std::result::Result<String, String> {
        use tokio::io::AsyncBufReadExt;
        let mut line = String::new();
        let read = tokio::time::timeout(timeout, self.stdout.read_line(&mut line)).await;
        match read {
            Err(_) => Err("the speech to text worker did not answer in time".to_string()),
            Ok(Err(error)) => Err(format!("the speech to text worker stopped: {error}")),
            Ok(Ok(0)) => Err("the speech to text worker went away".to_string()),
            Ok(Ok(_)) => Ok(line),
        }
    }

    /// Stop the worker and clean up after it.
    async fn stop(&mut self) {
        let _ = self.child.start_kill();
        let _ = self.child.wait().await;
        let _ = std::fs::remove_file(&self.script);
    }
}

impl Drop for LocalWorker {
    fn drop(&mut self) {
        let _ = self.child.start_kill();
        let _ = std::fs::remove_file(&self.script);
    }
}

/// The directory the faster-whisper models are cached in.
fn huggingface_cache_dir() -> Option<std::path::PathBuf> {
    if let Ok(dir) = std::env::var("HF_HOME") {
        if !dir.trim().is_empty() {
            let dir = std::path::PathBuf::from(dir).join("hub");
            return dir.is_dir().then_some(dir);
        }
    }
    let home = std::env::var_os("HOME").or_else(|| std::env::var_os("USERPROFILE"))?;
    let dir = std::path::PathBuf::from(home)
        .join(".cache")
        .join("huggingface")
        .join("hub");
    dir.is_dir().then_some(dir)
}

/// The best faster-whisper model that is already downloaded.
///
/// The worker downloads a model on demand, which is a large and slow
/// operation, so an already cached model is preferred.
fn cached_faster_whisper_model() -> Option<String> {
    cached_faster_whisper_model_in(&huggingface_cache_dir()?)
}

/// The best faster-whisper model in a given cache folder.
///
/// The base model is the one that is wanted: it is about three times
/// quicker than the small model and it writes the same words for ordinary
/// dictation. A bigger model is only used when the base one is not on the
/// machine.
fn cached_faster_whisper_model_in(dir: &std::path::Path) -> Option<String> {
    for name in ["base", "small", "tiny", "medium", "large-v3"] {
        if dir
            .join(format!("models--Systran--faster-whisper-{name}"))
            .is_dir()
        {
            return Some(name.to_string());
        }
    }
    None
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

/// A name for a temporary file or folder.
///
/// The name is drawn from the random source rather than from the clock, so
/// another program on this machine cannot guess where the recording or the
/// worker script is going to be written.
fn unique_name() -> String {
    uuid::Uuid::new_v4().to_string()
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

    /// The name of a temporary file is not worked out from the clock.
    ///
    /// The recording of the person and the worker script are written to the
    /// temporary folder, so the name has to be one another program on this
    /// machine cannot guess.
    #[test]
    fn a_temporary_name_cannot_be_guessed_from_the_clock() {
        let first = unique_name();
        let second = unique_name();
        assert_ne!(first, second);
        assert_eq!(first.len(), 36, "the name is a uuid");
        assert!(
            first.chars().all(|c| c.is_ascii_hexdigit() || c == '-'),
            "the name holds no clock reading: {first}"
        );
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

    #[test]
    fn the_cached_faster_whisper_model_is_the_best_one_on_disk() {
        let dir = std::env::temp_dir().join(format!("xeloxy-hf-cache-{}", next_boundary()));
        std::fs::create_dir_all(&dir).expect("cache dir");
        assert_eq!(cached_faster_whisper_model_in(&dir), None);

        std::fs::create_dir_all(dir.join("models--Systran--faster-whisper-small"))
            .expect("small model");
        assert_eq!(
            cached_faster_whisper_model_in(&dir).as_deref(),
            Some("small")
        );

        /* The base model is quicker, so it is the one that is wanted when
        both are on the machine. */
        std::fs::create_dir_all(dir.join("models--Systran--faster-whisper-base"))
            .expect("base model");
        assert_eq!(
            cached_faster_whisper_model_in(&dir).as_deref(),
            Some("base")
        );

        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn the_worker_script_speaks_the_protocol_the_app_expects() {
        // The app reads one line at a time, so the worker has to say the
        // same three words the Rust side looks for.
        assert!(WORKER_SCRIPT.contains("__ready__"));
        assert!(WORKER_SCRIPT.contains("__ok__"));
        assert!(WORKER_SCRIPT.contains("__error__"));
        // The script is embedded in the binary, so it must not depend on
        // anything outside the standard library and faster-whisper.
        assert!(WORKER_SCRIPT.contains("from faster_whisper import WhisperModel"));
    }
}
