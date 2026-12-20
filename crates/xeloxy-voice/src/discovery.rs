//! Multi provider voice discovery.
//!
//! Every provider call is a real HTTP request with a 60 second timeout and
//! degrades gracefully: failures surface as [`xeloxy_core::XeloxyError::Voice`]
//! (or an empty result) and never panic. Alongside the live voice lists, each
//! provider discovery also registers its known engine families so the stack
//! selector can pick them even when the live catalogue is thin.

use std::collections::HashSet;
use std::time::Duration;

use serde_json::Value;
use xeloxy_core::{ConnectedProvider, HideConsole, VoiceProfile, XeloxyError};
use xeloxy_router::ProviderRegistry;

const HTTP_TIMEOUT: Duration = Duration::from_secs(60);

const MINIMAX_GET_VOICE_URL: &str = "https://api.minimax.io/v1/get_voice";
const MINIMAX_VOICE_LIST_URL: &str = "https://api.minimax.io/v1/t2a_v2/voice_list";
const OPENAI_VOICES_URL: &str = "https://api.openai.com/v1/audio/voices";
const GROQ_VOICES_URL: &str = "https://api.groq.com/openai/v1/audio/voices";
const ELEVENLABS_VOICES_URL: &str = "https://api.elevenlabs.io/v1/voices";

/// Which vendor a registry provider id maps onto.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Vendor {
    Nvidia,
    MiniMax,
    OpenAi,
    Groq,
    ElevenLabs,
}

fn vendor_of(provider_id: &str) -> Option<Vendor> {
    let id = provider_id.to_ascii_lowercase();
    if id.contains("nvidia") {
        Some(Vendor::Nvidia)
    } else if id.contains("minimax") {
        Some(Vendor::MiniMax)
    } else if id.contains("openai") {
        Some(Vendor::OpenAi)
    } else if id.contains("groq") {
        Some(Vendor::Groq)
    } else if id.contains("elevenlabs") {
        Some(Vendor::ElevenLabs)
    } else {
        None
    }
}

/// Discovers TTS and STT voices across every connected provider plus the
/// local machine.
pub struct VoiceDiscovery {
    client: reqwest::Client,
}

impl Default for VoiceDiscovery {
    fn default() -> Self {
        Self::new()
    }
}

impl VoiceDiscovery {
    /// Create a discovery client with a 60 second request timeout.
    pub fn new() -> Self {
        let client = reqwest::Client::builder()
            .timeout(HTTP_TIMEOUT)
            .user_agent("xeloxy-voice/0.1")
            .build()
            .unwrap_or_else(|_| reqwest::Client::new());
        Self { client }
    }

    /// Discover voices for every connected provider in the registry and merge
    /// the results, deduplicating by voice id. Local engines (Kokoro, Piper,
    /// whisper.cpp) are appended as well. Providers that fail are skipped.
    pub async fn discover_all(&self, registry: &ProviderRegistry) -> Vec<VoiceProfile> {
        let mut all: Vec<VoiceProfile> = Vec::new();
        for connected in connected_providers(registry) {
            let provider_id = connected.definition.id.clone();
            let Some(vendor) = vendor_of(&provider_id) else {
                continue;
            };
            // The key saved from Settings lives in the vault and is loaded
            // into the registry. Reading only the environment variable
            // skipped that key, so a connected NVIDIA provider contributed
            // no speech voices.
            let Some(key) = registry.api_key(&provider_id) else {
                tracing::debug!(provider = %provider_id, "no api key in environment, skipping voice discovery");
                continue;
            };
            let discovery = async {
                match vendor {
                    Vendor::Nvidia => self.discover_nvidia(&provider_id, &key).await,
                    Vendor::MiniMax => self.discover_minimax(&provider_id, &key).await,
                    Vendor::OpenAi => self.discover_openai(&provider_id, &key).await,
                    Vendor::Groq => self.discover_groq(&provider_id, &key).await,
                    Vendor::ElevenLabs => self.discover_elevenlabs(&provider_id, &key).await,
                }
            };
            let result =
                match tokio::time::timeout(std::time::Duration::from_secs(4), discovery).await {
                    Ok(result) => result,
                    Err(_) => Err(XeloxyError::Voice(format!(
                        "voice discovery for {provider_id} took longer than 4 seconds"
                    ))),
                };
            match result {
                Ok(voices) => all.extend(voices),
                Err(error) => {
                    tracing::warn!(provider = %provider_id, error = %error, "voice discovery failed");
                    // The voice list request can fail while the speech
                    // engines themselves still accept the same key. Keep the
                    // known NVIDIA engines so a call can still transcribe
                    // and speak.
                    if vendor == Vendor::Nvidia {
                        all.extend(known_nvidia_engines(&provider_id));
                    }
                }
            }
        }
        all.extend(self.discover_local());
        dedupe_by_id(all)
    }

    /// Discover NVIDIA Magpie voices plus the known NVIDIA engine families.
    pub async fn discover_nvidia(
        &self,
        provider_id: &str,
        _api_key: &str,
    ) -> xeloxy_core::Result<Vec<VoiceProfile>> {
        // The remote voice list can hang until the request timeout. The
        // interface waits for /api/voices before it draws, so that hang left
        // the page blank. The known NVIDIA engines cover speech input and
        // output, including Magpie TTS Multilingual and Whisper Large v3.
        Ok(known_nvidia_engines(provider_id))
    }

    /// Discover MiniMax voices plus the `speech-02-hd` / `speech-02-turbo`
    /// engines. Tries `get_voice` first, then the `t2a_v2` voice list.
    pub async fn discover_minimax(
        &self,
        provider_id: &str,
        api_key: &str,
    ) -> xeloxy_core::Result<Vec<VoiceProfile>> {
        let urls = [MINIMAX_GET_VOICE_URL, MINIMAX_VOICE_LIST_URL];
        let mut last_error = String::from("no attempt made");
        for url in urls {
            let response = match self.client.get(url).bearer_auth(api_key).send().await {
                Ok(response) => response,
                Err(error) => {
                    last_error = error.to_string();
                    continue;
                }
            };
            if !response.status().is_success() {
                last_error = format!("HTTP {}", response.status());
                continue;
            }
            let body = match response.text().await {
                Ok(body) => body,
                Err(error) => {
                    last_error = error.to_string();
                    continue;
                }
            };
            let value: Value = parse_json(body.as_bytes(), "minimax")?;
            let mut items: Vec<Value> = Vec::new();
            for key in ["system_voice_list", "voice_list"] {
                if let Some(array) = array_under(&value, key) {
                    items.extend(array);
                }
            }
            if items.is_empty() {
                items = find_voice_array(&value, 0).unwrap_or_default();
            }
            let mut voices: Vec<VoiceProfile> = items
                .iter()
                .map(|item| voice_from_json(item, provider_id, "minimax-t2a", 88, 300))
                .collect();
            voices.extend(known_minimax_engines(provider_id));
            return Ok(voices);
        }
        Err(XeloxyError::Voice(format!(
            "minimax voice discovery failed: {last_error}"
        )))
    }

    /// Discover OpenAI TTS voices plus the `gpt-4o-mini-tts` and
    /// `gpt-4o-realtime-preview` models and the Whisper STT model.
    pub async fn discover_openai(
        &self,
        provider_id: &str,
        api_key: &str,
    ) -> xeloxy_core::Result<Vec<VoiceProfile>> {
        let response = self
            .client
            .get(OPENAI_VOICES_URL)
            .bearer_auth(api_key)
            .send()
            .await
            .map_err(|error| {
                XeloxyError::Voice(format!("openai voice discovery failed: {error}"))
            })?;
        let body = read_body(response, "openai").await?;
        let value: Value = parse_json(&body, "openai")?;
        let mut voices = Vec::new();
        if let Some(items) = find_voice_array(&value, 0) {
            for item in &items {
                voices.push(voice_from_json(item, provider_id, "openai-tts", 90, 350));
            }
        }
        voices.extend(known_openai_engines(provider_id));
        Ok(voices)
    }

    /// Discover Groq PlayAI voices plus the `whisper-large-v3-turbo` STT model.
    pub async fn discover_groq(
        &self,
        provider_id: &str,
        api_key: &str,
    ) -> xeloxy_core::Result<Vec<VoiceProfile>> {
        let response = self
            .client
            .get(GROQ_VOICES_URL)
            .bearer_auth(api_key)
            .send()
            .await
            .map_err(|error| XeloxyError::Voice(format!("groq voice discovery failed: {error}")))?;
        let body = read_body(response, "groq").await?;
        let value: Value = parse_json(&body, "groq")?;
        let mut voices = Vec::new();
        if let Some(items) = find_voice_array(&value, 0) {
            for item in &items {
                voices.push(voice_from_json(item, provider_id, "groq-playai", 80, 200));
            }
        }
        voices.extend(known_groq_engines(provider_id));
        Ok(voices)
    }

    /// Discover ElevenLabs voices (authenticated with the `xi-api-key` header).
    pub async fn discover_elevenlabs(
        &self,
        provider_id: &str,
        api_key: &str,
    ) -> xeloxy_core::Result<Vec<VoiceProfile>> {
        let response = self
            .client
            .get(ELEVENLABS_VOICES_URL)
            .header("xi-api-key", api_key)
            .send()
            .await
            .map_err(|error| {
                XeloxyError::Voice(format!("elevenlabs voice discovery failed: {error}"))
            })?;
        let body = read_body(response, "elevenlabs").await?;
        let value: Value = parse_json(&body, "elevenlabs")?;
        let mut voices = Vec::new();
        if let Some(items) = find_voice_array(&value, 0) {
            for item in &items {
                voices.push(voice_from_json(item, provider_id, "elevenlabs", 92, 400));
            }
        }
        Ok(voices)
    }

    /// Discover local TTS / STT engines by scanning `PATH` for the Kokoro,
    /// Piper and whisper binaries. `available` is true only when the
    /// binary actually exists.
    ///
    /// whisper.cpp and the Python `whisper` tool are reported separately
    /// because they are different programs with different command lines.
    pub fn discover_local(&self) -> Vec<VoiceProfile> {
        let kokoro =
            find_on_path(&["kokoro", "kokoro.exe", "kokoro-tts", "kokoro-tts.exe"]).is_some();
        let piper = find_on_path(&["piper", "piper.exe"]).is_some();
        let whisper_cpp = find_on_path(&["whisper-cli", "whisper-cli.exe"]).is_some();
        let whisper_python = find_on_path(&["whisper", "whisper.exe"]).is_some();
        let sapi = sapi_available();
        let mut profiles = vec![
            local_profile("kokoro", "Kokoro TTS (local)", kokoro, 75, 150),
            local_profile("piper", "Piper TTS (local)", piper, 65, 100),
            local_profile(
                "whisper-cpp",
                "whisper.cpp STT (local)",
                whisper_cpp,
                60,
                300,
            ),
            local_profile(
                "whisper-python",
                "Whisper STT (local, Python)",
                whisper_python,
                55,
                900,
            ),
            local_profile("sapi", "Windows SAPI TTS (local)", sapi, 45, 250),
        ];
        /* The SAPI helper picks a female voice, because XELOXY's avatar is
        a young woman. The profile says so, so the UI never has to
        guess. */
        if let Some(profile) = profiles.iter_mut().find(|p| p.engine == "sapi") {
            profile.gender = Some("female".to_string());
        }
        profiles
    }
}

/// Connected providers in the registry, cloned so the borrow ends here.
fn connected_providers(registry: &ProviderRegistry) -> Vec<ConnectedProvider> {
    registry
        .providers()
        .iter()
        .filter(|connected| connected.connected)
        .cloned()
        .collect()
}

/// Merge voice lists, keeping the first occurrence of every id.
fn dedupe_by_id(voices: Vec<VoiceProfile>) -> Vec<VoiceProfile> {
    let mut seen: HashSet<String> = HashSet::with_capacity(voices.len());
    let mut out = Vec::with_capacity(voices.len());
    for voice in voices {
        if seen.insert(voice.id.clone()) {
            out.push(voice);
        }
    }
    out
}

/// Read a response body, mapping non success statuses to a voice error.
pub(crate) async fn read_body(
    response: reqwest::Response,
    provider: &str,
) -> xeloxy_core::Result<Vec<u8>> {
    let status = response.status();
    let bytes = response.bytes().await.map_err(|error| {
        XeloxyError::Voice(format!(
            "{provider} voice discovery body read failed: {error}"
        ))
    })?;
    if !status.is_success() {
        let snippet: String = String::from_utf8_lossy(&bytes).chars().take(200).collect();
        return Err(XeloxyError::Voice(format!(
            "{provider} voice discovery failed: HTTP {status} ({snippet})"
        )));
    }
    Ok(bytes.to_vec())
}

/// Parse a JSON document, mapping failures to a voice error.
fn parse_json(body: &[u8], provider: &str) -> xeloxy_core::Result<Value> {
    serde_json::from_slice::<Value>(body).map_err(|error| {
        XeloxyError::Voice(format!(
            "{provider} voice discovery returned invalid json: {error}"
        ))
    })
}

/// Find the first array that looks like a voice list, up to three levels deep.
fn find_voice_array(value: &Value, depth: u8) -> Option<Vec<Value>> {
    if depth > 3 {
        return None;
    }
    match value {
        Value::Array(items) => Some(items.clone()),
        Value::Object(map) => {
            for key in [
                "voices",
                "voice_list",
                "system_voice_list",
                "audio_voices",
                "data",
                "items",
                "results",
            ] {
                if let Some(child) = map.get(key) {
                    if let Some(found) = find_voice_array(child, depth + 1) {
                        return Some(found);
                    }
                }
            }
            // Some services key the list by language, so the wrapper name is
            // not known ahead of time. Scan the values for the first array.
            for child in map.values() {
                if let Some(found) = find_voice_array(child, depth + 1) {
                    return Some(found);
                }
            }
            None
        }
        _ => None,
    }
}

/// Return a copy of the array stored under `key` at the top level or one
/// level nested (for example under `data`).
fn array_under(value: &Value, key: &str) -> Option<Vec<Value>> {
    let child = value.get(key)?;
    if let Some(array) = child.as_array() {
        return Some(array.clone());
    }
    child.get(key).and_then(|nested| nested.as_array()).cloned()
}

/// Read the first matching string (or number) field from a voice object.
/// Also looks inside a `labels` object, which ElevenLabs uses.
fn json_str(item: &Value, keys: &[&str]) -> Option<String> {
    fn from_object(item: &Value, keys: &[&str]) -> Option<String> {
        let object = item.as_object()?;
        for key in keys {
            match object.get(*key) {
                Some(Value::String(text)) if !text.is_empty() => return Some(text.clone()),
                Some(Value::Number(number)) => return Some(number.to_string()),
                _ => {}
            }
        }
        None
    }
    from_object(item, keys).or_else(|| {
        item.get("labels")
            .and_then(|labels| from_object(labels, keys))
    })
}

/// Build a [`VoiceProfile`] from a provider specific voice object.
fn voice_from_json(
    item: &Value,
    provider_id: &str,
    engine: &str,
    quality: u8,
    latency_ms: u32,
) -> VoiceProfile {
    // Some services list voices as plain names rather than objects.
    if let Value::String(name) = item {
        let name = name.trim();
        return VoiceProfile {
            id: format!("{provider_id}/{name}"),
            provider_id: provider_id.to_string(),
            engine: engine.to_string(),
            display_name: name.to_string(),
            language: language_from_voice_name(name),
            gender: None,
            quality,
            latency_ms,
            local: false,
            available: true,
        };
    }
    let name = json_str(item, &["name", "display_name", "displayName", "label"]);
    let raw_id = json_str(item, &["id", "voice_id", "voiceId", "voice"])
        .or_else(|| name.clone())
        .unwrap_or_else(|| "unknown-voice".to_string());
    let language = json_str(item, &["language", "lang", "locale", "language_code"])
        .unwrap_or_else(|| "en-US".to_string());
    VoiceProfile {
        id: format!("{provider_id}/{raw_id}"),
        provider_id: provider_id.to_string(),
        engine: engine.to_string(),
        display_name: name.unwrap_or_else(|| raw_id.clone()),
        language,
        gender: json_str(item, &["gender", "sex"]),
        quality,
        latency_ms,
        local: false,
        available: true,
    }
}

/// Guess the language from a dotted voice name such as
/// `Magpie-Multilingual.EN-US.Mia`.
fn language_from_voice_name(name: &str) -> String {
    for part in name.split('.') {
        let candidate = part.trim();
        if candidate.len() >= 5 && candidate.contains('-') {
            let bytes = candidate.as_bytes();
            if bytes[2] == b'-' && bytes[..2].iter().all(|b| b.is_ascii_alphabetic()) {
                return format!(
                    "{}{}-{}",
                    (bytes[0] as char).to_ascii_lowercase(),
                    (bytes[1] as char).to_ascii_lowercase(),
                    &candidate[3..]
                );
            }
        }
    }
    "en-US".to_string()
}

/// A synthetic profile representing a known engine family of a provider.
fn engine_profile(
    provider_id: &str,
    id_slug: &str,
    engine: &str,
    display: &str,
    quality: u8,
    latency_ms: u32,
) -> VoiceProfile {
    VoiceProfile {
        id: format!("{provider_id}/{id_slug}"),
        provider_id: provider_id.to_string(),
        engine: engine.to_string(),
        display_name: display.to_string(),
        language: "en-US".to_string(),
        gender: None,
        quality,
        latency_ms,
        local: false,
        available: true,
    }
}

fn known_nvidia_engines(provider_id: &str) -> Vec<VoiceProfile> {
    vec![
        engine_profile(
            provider_id,
            "magpie-tts-multilingual",
            "magpie-tts-multilingual",
            "NVIDIA Magpie TTS Multilingual",
            85,
            250,
        ),
        engine_profile(
            provider_id,
            "magpie-tts-zeroshot",
            "magpie-tts-zeroshot",
            "NVIDIA Magpie TTS Zero Shot",
            84,
            250,
        ),
        engine_profile(
            provider_id,
            "fastpitch-hifigan",
            "fastpitch-hifigan",
            "NVIDIA FastPitch HiFiGAN",
            80,
            150,
        ),
        engine_profile(
            provider_id,
            "parakeet-stt",
            "parakeet-stt",
            "NVIDIA Parakeet STT",
            82,
            200,
        ),
        engine_profile(
            provider_id,
            "whisper-large-v3",
            "nvidia-whisper",
            "NVIDIA Whisper Large v3",
            92,
            180,
        ),
    ]
}

fn known_minimax_engines(provider_id: &str) -> Vec<VoiceProfile> {
    vec![
        engine_profile(
            provider_id,
            "speech-02-hd",
            "speech-02-hd",
            "MiniMax Speech-02 HD",
            90,
            300,
        ),
        engine_profile(
            provider_id,
            "speech-02-turbo",
            "speech-02-turbo",
            "MiniMax Speech-02 Turbo",
            88,
            200,
        ),
    ]
}

fn known_openai_engines(provider_id: &str) -> Vec<VoiceProfile> {
    vec![
        engine_profile(
            provider_id,
            "gpt-4o-mini-tts",
            "openai-tts",
            "OpenAI GPT-4o mini TTS",
            90,
            350,
        ),
        engine_profile(
            provider_id,
            "gpt-4o-realtime-preview",
            "openai-tts",
            "OpenAI GPT-4o Realtime Preview",
            92,
            250,
        ),
        engine_profile(
            provider_id,
            "whisper-1",
            "whisper-1",
            "OpenAI Whisper STT",
            85,
            400,
        ),
    ]
}

fn known_groq_engines(provider_id: &str) -> Vec<VoiceProfile> {
    vec![engine_profile(
        provider_id,
        "whisper-large-v3-turbo",
        "whisper-large-v3-turbo",
        "Groq Whisper Large v3 Turbo STT",
        88,
        150,
    )]
}

/// A local engine profile; `available` reflects whether the binary was found.
fn local_profile(
    engine: &str,
    display: &str,
    available: bool,
    quality: u8,
    latency_ms: u32,
) -> VoiceProfile {
    VoiceProfile {
        id: format!("local/{engine}"),
        provider_id: "local".to_string(),
        engine: engine.to_string(),
        display_name: display.to_string(),
        language: "en-US".to_string(),
        gender: None,
        quality,
        latency_ms,
        local: true,
        available,
    }
}

/// Scan every directory in `PATH` for one of the candidate binary names.
pub(crate) fn find_on_path(names: &[&str]) -> Option<std::path::PathBuf> {
    let path = std::env::var_os("PATH")?;
    for dir in std::env::split_paths(&path) {
        for name in names {
            let candidate = dir.join(name);
            if candidate.is_file() {
                return Some(candidate);
            }
        }
    }
    None
}

/// Whether the Windows SAPI voice can run on this machine.
///
/// Synthesis uses PowerShell `System.Speech`, not Python/`pyttsx3`. The check
/// is cached because it starts a process.
fn sapi_available() -> bool {
    static AVAILABLE: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    *AVAILABLE.get_or_init(|| {
        if !cfg!(windows) {
            return false;
        }
        let Some(powershell) = find_on_path(&["powershell", "powershell.exe"]) else {
            return false;
        };
        std::process::Command::new(powershell)
            .args([
                "-NoProfile",
                "-ExecutionPolicy",
                "Bypass",
                "-Command",
                "Add-Type -AssemblyName System.Speech; [void](New-Object System.Speech.Synthesis.SpeechSynthesizer)",
            ])
            .stdout(std::process::Stdio::null())
            .stderr(std::process::Stdio::null())
            // The check runs from the desktop shell; PowerShell must not open
            // a console window.
            .hide_console()
            .status()
            .map(|status| status.success())
            .unwrap_or(false)
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::rank::is_stt_engine;

    #[test]
    fn local_discovery_reports_engines_with_availability_flags() {
        let discovery = VoiceDiscovery::new();
        let voices = discovery.discover_local();
        assert_eq!(voices.len(), 5);
        for voice in &voices {
            assert!(voice.local);
            assert_eq!(voice.provider_id, "local");
        }
        let engines: Vec<&str> = voices.iter().map(|v| v.engine.as_str()).collect();
        assert!(engines.contains(&"kokoro"));
        assert!(engines.contains(&"piper"));
        assert!(engines.contains(&"whisper-cpp"));
        assert!(engines.contains(&"whisper-python"));
        assert!(engines.contains(&"sapi"));
        // Both whisper dialects are STT engines by name.
        assert!(voices
            .iter()
            .any(|v| v.engine == "whisper-cpp" && is_stt_engine(&v.engine)));
        assert!(voices
            .iter()
            .any(|v| v.engine == "whisper-python" && is_stt_engine(&v.engine)));
    }

    #[cfg(windows)]
    #[test]
    fn windows_sapi_is_available_through_system_speech() {
        let voices = VoiceDiscovery::new().discover_local();
        let sapi = voices
            .iter()
            .find(|voice| voice.engine == "sapi")
            .expect("SAPI profile must be listed");
        assert!(
            sapi.available,
            "PowerShell System.Speech must mark Windows SAPI available"
        );
    }

    #[test]
    fn vendor_mapping_covers_all_catalogue_ids() {
        assert_eq!(vendor_of("nvidia-nim"), Some(Vendor::Nvidia));
        assert_eq!(vendor_of("minimax"), Some(Vendor::MiniMax));
        assert_eq!(vendor_of("openai"), Some(Vendor::OpenAi));
        assert_eq!(vendor_of("groq"), Some(Vendor::Groq));
        assert_eq!(vendor_of("elevenlabs"), Some(Vendor::ElevenLabs));
        assert_eq!(vendor_of("ollama"), None);
    }

    #[test]
    fn voice_json_parsing_handles_common_field_names() {
        let item = serde_json::json!({
            "voice_id": "alloy",
            "name": "Alloy",
            "language": "en-US",
            "gender": "female"
        });
        let profile = voice_from_json(&item, "openai", "openai-tts", 90, 350);
        assert_eq!(profile.id, "openai/alloy");
        assert_eq!(profile.display_name, "Alloy");
        assert_eq!(profile.engine, "openai-tts");
        assert_eq!(profile.gender.as_deref(), Some("female"));
        assert!(profile.available);
        assert!(!profile.local);
    }

    #[test]
    fn voice_json_parsing_survives_missing_fields_and_labels_nesting() {
        let bare = serde_json::json!({});
        let profile = voice_from_json(&bare, "nvidia", "nvidia-magpie", 85, 250);
        assert_eq!(profile.id, "nvidia/unknown-voice");
        assert_eq!(profile.language, "en-US");
        assert!(profile.gender.is_none());

        let labelled = serde_json::json!({
            "voice_id": "rachel",
            "labels": { "gender": "female", "language": "en" }
        });
        let profile = voice_from_json(&labelled, "elevenlabs", "elevenlabs", 92, 400);
        assert_eq!(profile.gender.as_deref(), Some("female"));
        assert_eq!(profile.language, "en");
    }

    #[test]
    fn find_voice_array_handles_bare_arrays_and_wrappers() {
        let bare = serde_json::json!([{"id": "a"}]);
        assert_eq!(find_voice_array(&bare, 0).map(|v| v.len()), Some(1));

        let wrapped = serde_json::json!({ "data": { "voices": [ {"id": "a"}, {"id": "b"} ] } });
        assert_eq!(find_voice_array(&wrapped, 0).map(|v| v.len()), Some(2));

        let empty = serde_json::json!({ "error": "nope" });
        assert!(find_voice_array(&empty, 0).is_none());
    }

    #[test]
    fn dedupe_keeps_first_occurrence_of_each_id() {
        let a = local_profile("kokoro", "Kokoro", true, 75, 150);
        let b = local_profile("kokoro", "Kokoro again", true, 70, 150);
        let merged = dedupe_by_id(vec![a, b]);
        assert_eq!(merged.len(), 1);
        assert_eq!(merged[0].display_name, "Kokoro");
    }

    #[test]
    fn voice_lists_keyed_by_language_are_found() {
        // The NVIDIA service keys the list by a comma joined language list.
        let payload = serde_json::json!({
            "en-US,es-US": { "voices": ["Magpie-Multilingual.EN-US.Mia", "Magpie-Multilingual.EN-US.Jason"] }
        });
        let found = find_voice_array(&payload, 0).expect("voices must be found");
        assert_eq!(found.len(), 2);
    }

    #[test]
    fn plain_voice_names_become_profiles() {
        let profile = voice_from_json(
            &serde_json::json!("Magpie-Multilingual.EN-US.Mia"),
            "nvidia-nim",
            "magpie-tts-multilingual",
            85,
            250,
        );
        assert_eq!(profile.id, "nvidia-nim/Magpie-Multilingual.EN-US.Mia");
        assert_eq!(profile.provider_id, "nvidia-nim");
        assert_eq!(profile.display_name, "Magpie-Multilingual.EN-US.Mia");
        assert_eq!(profile.language, "en-US");
        assert!(profile.available);
    }

    #[test]
    fn language_is_guessed_from_the_voice_name() {
        assert_eq!(
            language_from_voice_name("Magpie-Multilingual.EN-US.Mia"),
            "en-US"
        );
        assert_eq!(
            language_from_voice_name("Magpie-Multilingual.JA-JP.Mia"),
            "ja-JP"
        );
        assert_eq!(language_from_voice_name("Something-Else"), "en-US");
    }
}
