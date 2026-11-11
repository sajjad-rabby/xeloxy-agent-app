//! The configuration XELOXY gives its OpenCode sidecar.
//!
//! The sidecar reads the file named by `OPENCODE_CONFIG`. XELOXY writes
//! its own, so the agent runs under XELOXY's rules instead of inheriting
//! another application's configuration from the environment.
//!
//! Two things are in the file:
//!
//! * the permission rules, so a tool that wants to write or run a command
//!   asks the shared gate first. The gate is the only thing that can allow
//!   it, and the answer is recorded in one audit log.
//! * XELOXY's own agent, so the sidecar answers as XELOXY.

use std::path::{Path, PathBuf};

use serde_json::{json, Value};
use xeloxy_core::XeloxyPaths;

/// The agent the sidecar runs as.
pub const AGENT_NAME: &str = "xeloxy";

/// The system prompt XELOXY's agent runs with.
const AGENT_PROMPT: &str = "\
You are XELOXY, a precise and friendly personal assistant.

You work inside the XELOXY desktop app. The user is talking to XELOXY, not to \
another product.

When you use a tool that writes a file or runs a command, the user is asked to \
approve it first. Say what you are about to do in one short sentence, then make \
the call. Never claim a tool ran when it did not.

Keep answers short and concrete. Prefer doing the work over describing it.";

/// The configuration the sidecar is given.
pub fn config() -> Value {
    json!({
        "permission": {
            "edit": "ask",
            "bash": "ask",
            "webfetch": "ask"
        },
        "agent": {
            AGENT_NAME: {
                "description": "XELOXY's own agent",
                "mode": "primary",
                "prompt": AGENT_PROMPT
            }
        },
        "default_agent": AGENT_NAME
    })
}

/// Where the configuration is written.
pub fn config_path(paths: &XeloxyPaths) -> PathBuf {
    paths.config_dir().join("engine").join("opencode.json")
}

/// Write the configuration and return the path.
///
/// The file is written on every start, so a change to XELOXY's rules reaches
/// the sidecar without a manual step. It holds no secret: the provider keys
/// stay in the credential vault.
pub fn write(paths: &XeloxyPaths) -> std::io::Result<PathBuf> {
    let path = config_path(paths);
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent)?;
    }
    let text = serde_json::to_string_pretty(&config())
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
        let permission = &value["permission"];
        assert_eq!(permission["edit"], "ask");
        assert_eq!(permission["bash"], "ask");
        assert_eq!(permission["webfetch"], "ask");
    }

    #[test]
    fn the_sidecar_runs_as_xeloxy() {
        let value = config();
        assert_eq!(value["default_agent"], AGENT_NAME);
        assert_eq!(value["agent"][AGENT_NAME]["mode"], "primary");
        assert!(value["agent"][AGENT_NAME]["prompt"]
            .as_str()
            .is_some_and(|prompt| prompt.contains("You are XELOXY")));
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
        let path = write(&paths).expect("the configuration is written");
        assert!(is_ours(&path));
    }

    #[test]
    fn a_file_from_another_application_is_not_ours() {
        let dir = tempfile::tempdir().expect("a temporary directory");
        let path = dir.path().join("opencode.json");
        std::fs::write(&path, r#"{"default_agent":"someone-else"}"#).unwrap();
        assert!(!is_ours(&path));
    }
}
