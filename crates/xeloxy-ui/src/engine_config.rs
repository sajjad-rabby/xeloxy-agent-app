//! The configuration XELOXY gives its OpenCode sidecar.
//!
//! The sidecar reads `$XDG_CONFIG_HOME/opencode/opencode.json`, and the
//! supervisor points `XDG_CONFIG_HOME` at the profile. XELOXY writes that
//! file, so the agent runs under XELOXY's rules instead of inheriting
//! another application's configuration from the environment.
//!
//! The file uses the OpenCode V2 shape:
//!
//! * `permissions` — an ordered list of `{action, resource, effect}` rules,
//!   so a tool that wants to write, run a command or reach an MCP server
//!   asks the shared gate first. The gate is the only thing that can allow
//!   it, and the answer is recorded in one audit log.
//! * `agents` — XELOXY's own agent, so the sidecar answers as XELOXY.
//!   The V2 name for the agent's prompt is `system`.
//! * `provider` — the providers XELOXY has connected, so the sidecar can
//!   serve them without reading another application's configuration.
//! * `plugin` — the computer plugin XELOXY ships, so the sidecar can reach
//!   the local bridge that owns the native helper.
//!
//! The provider keys are not in the file. The file names the environment
//! variable the key is handed to the sidecar in with `{env:NAME}`, and the
//! supervisor gives the child process that variable. The secret is never
//! written down. The bridge's bearer token is not in the file either: it
//! travels in the runtime environment, which is a separate channel from the
//! provider credentials.

use std::path::{Path, PathBuf};

use serde_json::{json, Map, Value};
use xeloxy_core::{ApiStyle, ModelDefinition, ProviderDefinition, XeloxyPaths};

/// The agent the sidecar runs as.
pub const AGENT_NAME: &str = xeloxy_engine::AGENT_NAME;

/// The system prompt XELOXY's agent runs with.
///
/// The prompt is the one the in-process engine gets as well, so the answer
/// does not depend on which engine answered. It says what XELOXY is, that
/// the machine is reachable through tools, and which tools the sidecar
/// offers.
fn agent_prompt() -> String {
    crate::agent_prompt::opencode()
}

/// The configuration the sidecar is given.
pub fn config() -> Value {
    json!({
        "$schema": "https://opencode.ai/config.json",
        "permissions": [
            { "action": "edit", "resource": "*", "effect": "ask" },
            { "action": "shell", "resource": "*", "effect": "ask" },
            { "action": "webfetch", "resource": "*", "effect": "ask" },
            { "action": "external_directory", "resource": "*", "effect": "ask" },
            // The sidecar names an MCP tool `<server>_<tool>`, and the server
            // name is not known here, so the rule matches any action with an
            // underscore in it. The last matching rule wins, so the one
            // built-in action that is not an MCP tool is allowed again below
            // and keeps the answer the base policy gives it.
            { "action": "*_*", "resource": "*", "effect": "ask" },
            { "action": "experimental_image_generate", "resource": "*", "effect": "allow" }
        ],
        "agents": {
            AGENT_NAME: {
                "description": "XELOXY's own agent",
                "mode": "primary",
                "system": agent_prompt()
            }
        },
        "default_agent": AGENT_NAME
    })
}

/// The name of the folder the computer plugin lives in.
pub const PLUGIN_DIR_NAME: &str = "xeloxy-computer";

/// The entry point the engine looks for at the root of a plugin folder.
///
/// The engine imports the folder itself, not a file inside it, and it only
/// looks for an entry point at the root. A folder whose root holds none of
/// these is loaded as an empty plugin.
const PLUGIN_ENTRY_FILES: [&str; 3] = ["index.ts", "index.js", "server.js"];

/// How far up the tree the source folder is looked for.
///
/// The program is built into `target/debug`, so the source tree is three
/// levels up. The bound keeps a search from wandering to the root of a
/// drive and finding something that is not XELOXY's.
const PLUGIN_SEARCH_DEPTH: usize = 6;

/// The computer plugin the sidecar is given.
///
/// The engine loads a plugin from a **directory**, and it looks for an
/// entry point at the root of that directory. The folder is named by an
/// absolute path with forward slashes, which is the form the engine turns
/// into a file URL itself. A percent-encoded `file://` URL also works, but
/// the plain path needs no encoding and therefore cannot be broken by a
/// folder whose name holds a space or a character outside ASCII.
///
/// The folder is looked for in three places, in this order:
///
/// 1. beside the program — `plugins/xeloxy-computer` — which is where the
///    installer puts it, so an installed copy loads the plugin it shipped;
/// 2. up the tree from the program, which finds the source folder a
///    development build was made from;
/// 3. up the tree from the working directory, for the same reason.
///
/// `None` means there is no plugin to load. The sidecar then has no
/// computer tools, which is an honest state rather than a broken one.
pub fn plugin_directory() -> Option<PathBuf> {
    plugin_directory_from(
        xeloxy_engine::config::program_dir().as_deref(),
        std::env::current_dir().ok().as_deref(),
    )
}

/// The plugin folder, given the two places the search starts from.
///
/// The two are parameters so the order can be tested without changing the
/// machine.
pub fn plugin_directory_from(program: Option<&Path>, current: Option<&Path>) -> Option<PathBuf> {
    if let Some(dir) = program {
        // The installed layout: the plugin travels with the program.
        let beside = dir.join("plugins").join(PLUGIN_DIR_NAME);
        if has_entry_point(&beside) {
            return Some(beside);
        }
        // The development layout: the program sits in the build folder of
        // the source tree it was built from.
        for ancestor in dir.ancestors().skip(1).take(PLUGIN_SEARCH_DEPTH) {
            let candidate = ancestor.join("plugins").join(PLUGIN_DIR_NAME);
            if has_entry_point(&candidate) {
                return Some(candidate);
            }
        }
    }
    if let Some(dir) = current {
        for ancestor in dir.ancestors().take(PLUGIN_SEARCH_DEPTH) {
            let candidate = ancestor.join("plugins").join(PLUGIN_DIR_NAME);
            if has_entry_point(&candidate) {
                return Some(candidate);
            }
        }
    }
    None
}

/// Whether a folder holds an entry point the engine can import.
fn has_entry_point(directory: &Path) -> bool {
    PLUGIN_ENTRY_FILES
        .iter()
        .any(|name| directory.join(name).is_file())
}

/// The name the engine knows the plugin folder by.
///
/// The path is absolute and uses forward slashes. The engine turns it into
/// a file URL itself, percent-encoding whatever needs encoding, so a folder
/// whose name holds a space is loaded the same way as any other.
pub fn plugin_spec(directory: &Path) -> String {
    directory.to_string_lossy().replace('\\', "/")
}

/// The environment variable a provider's key is handed to the sidecar in.
pub fn provider_env_name(provider_id: &str) -> String {
    let mut name = String::from("XELOXY_PROVIDER_");
    for character in provider_id.chars() {
        if character.is_ascii_alphanumeric() {
            name.push(character.to_ascii_uppercase());
        } else {
            name.push('_');
        }
    }
    name
}

/// The OpenCode package a provider's wire protocol is spoken with.
///
/// A provider whose protocol has no package here is left out of the
/// sidecar's configuration rather than named wrongly: a wrong package would
/// fail at the first request instead of at the start.
///
/// The names are the bare npm package names the V2 configuration loads. The generic `@ai-sdk/openai` package posts to the OpenAI
/// Responses API, which most OpenAI-compatible servers — NVIDIA NIM among
/// them — do not serve, so a compatible endpoint is named with
/// `@ai-sdk/openai-compatible`, which speaks only `/chat/completions`.
fn npm_package(style: ApiStyle) -> Option<&'static str> {
    match style {
        ApiStyle::OpenAiCompatible | ApiStyle::NvidiaNim | ApiStyle::MiniMax | ApiStyle::Ollama => {
            Some("@ai-sdk/openai-compatible")
        }
        ApiStyle::Anthropic => Some("@ai-sdk/anthropic"),
        ApiStyle::Gemini => Some("@ai-sdk/google"),
        ApiStyle::Custom => None,
    }
}

/// The providers the sidecar is told about.
///
/// Only the providers XELOXY has connected are named, because a provider
/// without a key would be offered and then fail. The key itself is not in
/// the file: the file names the environment variable it is handed to the
/// sidecar in.
pub fn provider_block(
    providers: &[ProviderDefinition],
    models: &[ModelDefinition],
    connected: &[String],
) -> Value {
    let mut block = Map::new();
    for provider in providers {
        if !connected.iter().any(|id| id == &provider.id) {
            continue;
        }
        let Some(npm) = npm_package(provider.api_style) else {
            continue;
        };
        let provider_id = xeloxy_core::api_provider_id(&provider.id);
        let mut entries = Map::new();
        for model in models
            .iter()
            .filter(|model| model.provider_id == provider.id)
        {
            let (_api_provider, api_model) = model.api_model();
            // V2 names the model twice: the key is how the configuration
            // file refers to it and how a session asks for it, and `id` is
            // the name the provider itself serves it under. The two cannot
            // be collapsed: NVIDIA NIM serves `nvidia/nemotron-...` and
            // answers a request for the bare name with a 404, while a
            // session has to ask for the key it was given.
            entries.insert(
                api_model,
                json!({
                    "id": model.model.clone(),
                    "name": model.display_name,
                }),
            );
        }
        if entries.is_empty() {
            continue;
        }
        block.insert(
            provider_id.to_string(),
            json!({
                "npm": npm,
                "name": provider.name,
                "options": {
                    "baseURL": provider.base_url,
                    "apiKey": format!("{{env:{}}}", provider_env_name(&provider.id)),
                },
                "models": Value::Object(entries),
            }),
        );
    }
    Value::Object(block)
}

/// The configuration the sidecar is given, with the providers in it.
pub fn config_with_providers(
    providers: &[ProviderDefinition],
    models: &[ModelDefinition],
    connected: &[String],
) -> Value {
    let mut value = config();
    let block = provider_block(providers, models, connected);
    if !block.as_object().is_some_and(|map| map.is_empty()) {
        value["provider"] = block;
    }
    value
}

/// The environment variables the sidecar is given for the provider keys.
pub fn provider_env(
    providers: &[ProviderDefinition],
    connected: &[String],
    keys: &dyn Fn(&str) -> Option<String>,
) -> Vec<(String, String)> {
    providers
        .iter()
        .filter(|provider| connected.iter().any(|id| id == &provider.id))
        .filter_map(|provider| {
            let key = keys(&provider.id)?;
            Some((provider_env_name(&provider.id), key))
        })
        .collect()
}

/// The directory the sidecar is given as `XDG_CONFIG_HOME`.
///
/// It is also where the sidecar looks for its own configuration, so the
/// profile owns both the file and the directory it is read from.
pub fn config_home(paths: &XeloxyPaths) -> PathBuf {
    paths.config_dir().join("engine").join("config")
}

/// Where the configuration is written.
///
/// The sidecar reads `$XDG_CONFIG_HOME/opencode/opencode.json`. It does not
/// read the file named by `OPENCODE_CONFIG`, so writing anywhere else leaves
/// the sidecar with no providers at all. The path is derived from
/// [`config_home`] so the file and the variable cannot drift apart.
pub fn config_path(paths: &XeloxyPaths) -> PathBuf {
    config_home(paths).join("opencode").join("opencode.json")
}

/// Write the configuration and return the path.
///
/// The file is written on every start, so a change to XELOXY's rules reaches
/// the sidecar without a manual step. It holds no secret: the provider keys
/// stay in the credential vault and are handed to the sidecar through the
/// environment.
///
/// The computer plugin is named in the file when it is found. The engine
/// loads it from the folder XELOXY points at, so the sidecar can call the
/// bridge without XELOXY handing out any credential in the file.
pub fn write(
    paths: &XeloxyPaths,
    providers: &[ProviderDefinition],
    models: &[ModelDefinition],
    connected: &[String],
) -> std::io::Result<PathBuf> {
    let path = config_path(paths);
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent)?;
    }
    let mut value = config_with_providers(providers, models, connected);
    if let Some(directory) = plugin_directory() {
        value["plugin"] = json!([plugin_spec(&directory)]);
    }
    let text = serde_json::to_string_pretty(&value)
        .map_err(|err| std::io::Error::new(std::io::ErrorKind::InvalidData, err))?;
    std::fs::write(&path, text)?;
    Ok(path)
}

/// Whether the file at this path is XELOXY's own configuration.
///
/// A file that is not there yet is XELOXY's, because XELOXY writes it.
pub fn is_ours(path: &Path) -> bool {
    let Ok(text) = std::fs::read_to_string(path) else {
        return true;
    };
    let Ok(value) = serde_json::from_str::<Value>(&text) else {
        return false;
    };
    value
        .get("default_agent")
        .and_then(Value::as_str)
        .is_some_and(|name| name == AGENT_NAME)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_sidecar_asks_before_it_writes_or_runs_a_command() {
        let value = config();
        let rules = value["permissions"].as_array().expect("a list of rules");
        for action in ["edit", "shell", "webfetch", "external_directory"] {
            let rule = rules
                .iter()
                .find(|rule| rule["action"] == action)
                .unwrap_or_else(|| panic!("a rule for {action}"));
            assert_eq!(rule["resource"], "*");
            assert_eq!(rule["effect"], "ask");
        }
    }

    #[test]
    fn the_sidecar_asks_before_it_uses_an_mcp_tool() {
        let value = config();
        let rules = value["permissions"].as_array().expect("a list of rules");
        let mcp = rules
            .iter()
            .position(|rule| rule["action"] == "*_*")
            .unwrap_or_else(|| panic!("a rule for the MCP tool actions"));
        assert_eq!(rules[mcp]["resource"], "*");
        assert_eq!(rules[mcp]["effect"], "ask");
        // The last matching rule wins, so the one built-in action that is
        // not an MCP tool keeps the answer the base policy gives it.
        let image = rules
            .iter()
            .position(|rule| rule["action"] == "experimental_image_generate")
            .unwrap_or_else(|| panic!("a rule for image generation"));
        assert_eq!(rules[image]["effect"], "allow");
        assert!(mcp < image, "the image rule has to come after the MCP rule");
    }

    #[test]
    fn the_sidecar_runs_as_xeloxy() {
        let value = config();
        assert_eq!(value["default_agent"], AGENT_NAME);
        assert_eq!(value["agents"][AGENT_NAME]["mode"], "primary");
        assert!(value["agents"][AGENT_NAME]["system"]
            .as_str()
            .is_some_and(|prompt| prompt.contains("You are XELOXY")));
    }

    /// The sidecar's prompt names the computer tools.
    ///
    /// The sidecar carries the computer plugin, so the agent can drive this
    /// machine. A prompt that does not name those tools leaves the model
    /// guessing, and a model that does not know it has a screen says it
    /// cannot see one.
    #[test]
    fn the_sidecar_prompt_names_the_computer_tools() {
        let prompt = config()["agents"][AGENT_NAME]["system"]
            .as_str()
            .expect("the prompt")
            .to_string();
        for tool in [
            "computer_discover",
            "computer_open",
            "computer_observe",
            "computer_act",
            "computer_zoom",
            "computer_status",
            "computer_close",
        ] {
            assert!(prompt.contains(tool), "`{tool}` is not named: {prompt}");
        }
        assert!(
            prompt.contains("You have access to this computer"),
            "the prompt does not tell the model it has the machine: {prompt}"
        );
    }

    #[test]
    fn the_configuration_holds_no_secret() {
        let text = serde_json::to_string(&config()).unwrap();
        assert!(!text.to_lowercase().contains("apikey"));
        assert!(!text.to_lowercase().contains("nvapi"));
    }

    #[test]
    fn a_file_written_by_xeloxy_is_recognised() {
        let dir = tempfile::tempdir().expect("a temporary directory");
        let paths = XeloxyPaths::new(dir.path().join("profile"));
        paths.ensure().expect("the profile is created");
        let path = write(&paths, &[], &[], &[]).expect("the configuration is written");
        assert!(is_ours(&path));
    }

    #[test]
    fn the_configuration_is_written_where_the_sidecar_reads_it() {
        let dir = tempfile::tempdir().expect("a temporary directory");
        let paths = XeloxyPaths::new(dir.path().join("profile"));
        paths.ensure().expect("the profile is created");
        let path = write(&paths, &[], &[], &[]).expect("the configuration is written");
        assert_eq!(
            path,
            config_home(&paths).join("opencode").join("opencode.json")
        );
        assert!(path.ends_with("engine/config/opencode/opencode.json"));
    }

    /// The bridge's bearer value reaches the sidecar through the runtime
    /// environment and never through the file on disk.
    ///
    /// The file is readable by anything that can read the profile, so a
    /// credential in it would not be a secret. The runtime environment is a
    /// separate channel from the provider credentials, and it is redacted
    /// out of the sidecar's output before it is logged.
    #[test]
    fn the_written_configuration_carries_no_bridge_credential() {
        let dir = tempfile::tempdir().expect("a temporary directory");
        let paths = XeloxyPaths::new(dir.path().join("profile"));
        paths.ensure().expect("the profile is created");
        let path = write(&paths, &[], &[], &[]).expect("the configuration is written");
        let text = std::fs::read_to_string(&path).expect("the configuration is readable");
        assert!(
            !text.contains(crate::computer_bridge::BRIDGE_TOKEN_ENV),
            "the token variable was written: {text}"
        );
        assert!(
            !text.contains(crate::computer_bridge::BRIDGE_URL_ENV),
            "the url variable was written: {text}"
        );
        assert!(
            !text.contains("Bearer "),
            "a bearer value was written: {text}"
        );
    }

    fn nvidia() -> ProviderDefinition {
        ProviderDefinition {
            id: "nvidia-nim".to_string(),
            name: "NVIDIA NIM".to_string(),
            kind: xeloxy_core::ProviderKind::Cloud,
            base_url: "https://integrate.api.nvidia.com/v1".to_string(),
            env_key: Some("NVIDIA_API_KEY".to_string()),
            api_style: ApiStyle::NvidiaNim,
            docs_url: None,
            priority: 1,
            tags: Vec::new(),
            supports_vision: false,
            supports_tools: true,
            supports_streaming: true,
            local: false,
            voice_capable: false,
        }
    }

    fn nemotron() -> ModelDefinition {
        ModelDefinition {
            id: "nvidia-nim/nvidia/nemotron-3.5-lightning-30b-a3b".to_string(),
            provider_id: "nvidia-nim".to_string(),
            model: "nvidia/nemotron-3.5-lightning-30b-a3b".to_string(),
            display_name: "Nemotron 3.5 Lightning".to_string(),
            context_window: 262_144,
            cost_tier: xeloxy_core::CostTier::Free,
            ttft_ms: 100,
            capabilities: Vec::new(),
            effort_levels: Vec::new(),
            voice_capable: false,
            tts_capable: false,
            stt_capable: false,
            local: false,
        }
    }

    #[test]
    fn a_connected_provider_is_named_for_the_sidecar() {
        let block = provider_block(&[nvidia()], &[nemotron()], &["nvidia-nim".to_string()]);
        let provider = &block["nvidia"];
        assert_eq!(provider["npm"], "@ai-sdk/openai-compatible");
        assert_eq!(
            provider["options"]["baseURL"],
            "https://integrate.api.nvidia.com/v1"
        );
        assert_eq!(
            provider["models"]["nemotron-3.5-lightning-30b-a3b"]["id"],
            "nvidia/nemotron-3.5-lightning-30b-a3b"
        );
        // The key is what a session asks for; `id` is what the provider
        // serves. Collapsing them sends the bare name to the provider, which
        // answers 404.
        assert!(provider["models"]["nemotron-3.5-lightning-30b-a3b"]
            .get("modelID")
            .is_none());
    }

    #[test]
    fn a_provider_that_is_not_connected_is_not_named() {
        let block = provider_block(&[nvidia()], &[nemotron()], &[]);
        assert!(block.as_object().is_some_and(|map| map.is_empty()));
    }

    #[test]
    fn the_provider_key_is_named_by_its_variable_and_never_written() {
        let block = provider_block(&[nvidia()], &[nemotron()], &["nvidia-nim".to_string()]);
        assert_eq!(
            block["nvidia"]["options"]["apiKey"],
            "{env:XELOXY_PROVIDER_NVIDIA_NIM}"
        );
        let text = serde_json::to_string(&block).unwrap();
        assert!(!text.contains("nvapi-"));
    }

    #[test]
    fn the_key_is_handed_over_in_the_environment() {
        let env = provider_env(&[nvidia()], &["nvidia-nim".to_string()], &|id: &str| {
            (id == "nvidia-nim").then(|| "secret-key".to_string())
        });
        assert_eq!(
            env,
            vec![(
                "XELOXY_PROVIDER_NVIDIA_NIM".to_string(),
                "secret-key".to_string()
            )]
        );
    }

    #[test]
    fn a_disconnected_provider_is_not_handed_over() {
        let env = provider_env(&[nvidia()], &[], &|_| Some("secret-key".to_string()));
        assert!(env.is_empty());
    }

    #[test]
    fn a_provider_without_a_key_is_not_handed_over() {
        let env = provider_env(&[nvidia()], &["nvidia-nim".to_string()], &|_| None);
        assert!(env.is_empty());
    }

    #[test]
    fn a_file_from_another_application_is_not_ours() {
        let dir = tempfile::tempdir().expect("a temporary directory");
        let path = dir.path().join("opencode.json");
        std::fs::write(&path, r#"{"default_agent":"someone-else"}"#).unwrap();
        assert!(!is_ours(&path));
    }

    fn plugin_folder(root: &Path) -> PathBuf {
        let folder = root.join("plugins").join(PLUGIN_DIR_NAME);
        std::fs::create_dir_all(&folder).expect("the plugin folder is created");
        std::fs::write(
            folder.join("index.ts"),
            "export { default } from \"./src/index.ts\";",
        )
        .expect("the entry point is written");
        folder
    }

    #[test]
    fn the_plugin_the_installer_shipped_is_found_beside_the_program() {
        let dir = tempfile::tempdir().expect("a temporary directory");
        let folder = plugin_folder(dir.path());
        let found = plugin_directory_from(Some(dir.path()), None).expect("the plugin is found");
        assert_eq!(found, folder);
    }

    #[test]
    fn the_plugin_in_the_source_tree_is_found_from_a_build_folder() {
        let dir = tempfile::tempdir().expect("a temporary directory");
        let folder = plugin_folder(dir.path());
        let built = dir.path().join("target").join("debug");
        std::fs::create_dir_all(&built).expect("the build folder is created");
        let found = plugin_directory_from(Some(&built), None).expect("the plugin is found");
        assert_eq!(found, folder);
    }

    #[test]
    fn a_folder_without_an_entry_point_is_not_a_plugin() {
        let dir = tempfile::tempdir().expect("a temporary directory");
        let folder = dir.path().join("plugins").join(PLUGIN_DIR_NAME);
        std::fs::create_dir_all(&folder).expect("the folder is created");
        // The engine imports the root entry point and nothing else, so a
        // folder that holds only the sources is loaded as an empty plugin.
        std::fs::write(folder.join("src-index.ts"), "// not an entry point").unwrap();
        assert!(plugin_directory_from(Some(dir.path()), None).is_none());
    }

    #[test]
    fn the_plugin_is_named_by_an_absolute_path_with_forward_slashes() {
        let dir = tempfile::tempdir().expect("a temporary directory");
        let folder = plugin_folder(dir.path());
        let spec = plugin_spec(&folder);
        assert!(Path::new(&spec).is_absolute(), "the path was {spec}");
        assert!(!spec.contains('\\'), "the path was {spec}");
        // A space in the folder is left as it is: the engine percent-encodes
        // the path itself, so a space does not have to be encoded here.
        assert!(!spec.contains("%20"));
        // The named folder is the folder that was found.
        assert_eq!(Path::new(&spec), folder);
    }
}
