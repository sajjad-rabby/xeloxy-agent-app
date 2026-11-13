//! Engine configuration and binary discovery.

use std::path::PathBuf;

/// How the engine is launched and supervised.
#[derive(Debug, Clone, PartialEq)]
pub struct EngineConfig {
    /// Explicit binary path. `None` means auto-detect.
    pub binary: Option<String>,
    pub port: u16,
    pub hostname: String,
    pub workdir: Option<PathBuf>,
    /// The OpenCode configuration file the sidecar is given.
    ///
    /// The sidecar reads the file named by `OPENCODE_CONFIG`. XELOXY writes
    /// its own, so the sidecar runs under XELOXY's rules and does not
    /// inherit another application's configuration from the environment.
    pub config_path: Option<PathBuf>,
    /// The sidecar's own data directory (`XDG_DATA_HOME`).
    ///
    /// OpenCode keeps its database, its log and its snapshots in one data
    /// directory. Two applications that share it share one SQLite file, and
    /// the schema in that file belongs to whichever build wrote it last. The
    /// sidecar is given its own directory under the XELOXY profile, so it
    /// cannot be broken by another application's database and cannot break
    /// that application's database either.
    pub data_dir: Option<PathBuf>,
    /// The sidecar's own configuration directory (`XDG_CONFIG_HOME`).
    ///
    /// Without it the sidecar reads the configuration of whatever else is
    /// installed on the machine: another application's providers, skills and
    /// servers. XELOXY's own configuration is the only one it should read.
    pub config_home: Option<PathBuf>,
    /// Environment variables the sidecar is given, e.g. the provider keys.
    ///
    /// The keys are handed to the child process and are never written to a
    /// file: the configuration names the variable, not the secret.
    pub provider_env: Vec<(String, String)>,
    pub startup_timeout_ms: u64,
    pub max_restarts: u32,
    pub heartbeat_ms: u64,
}

impl Default for EngineConfig {
    fn default() -> Self {
        Self {
            binary: None,
            port: 4096,
            hostname: "127.0.0.1".to_string(),
            workdir: None,
            config_path: None,
            data_dir: None,
            config_home: None,
            provider_env: Vec::new(),
            // The last readiness rung sends a real model request, and a
            // cold provider can take the better part of a minute to answer
            // it. The timeout has to cover that request, not just the
            // process start, or a healthy engine is reported as failed.
            startup_timeout_ms: 90_000,
            max_restarts: 5,
            heartbeat_ms: 10_000,
        }
    }
}

impl EngineConfig {
    /// Resolve the OpenCode binary: explicit path, then `XELOXY_OPENCODE_BIN`,
    /// then `opencode` on PATH, then the OpenWork desktop sidecar.
    ///
    /// On Windows a package manager also drops an extensionless shell
    /// script next to the real executable. That file cannot be run by the
    /// operating system, so it is never accepted as the engine binary.
    pub fn resolve_binary(&self) -> Option<String> {
        if let Some(binary) = &self.binary {
            if !binary.is_empty() {
                return Some(binary.clone());
            }
        }
        if let Ok(explicit) = std::env::var("XELOXY_OPENCODE_BIN") {
            if !explicit.trim().is_empty() {
                return Some(explicit.trim().to_string());
            }
        }
        if let Some(found) = find_on_path("opencode.exe") {
            return Some(found);
        }
        if cfg!(windows) {
            // A `.cmd` launcher is run through the command interpreter, so
            // it is only accepted when no real executable is available.
            if let Some(found) = find_on_path("opencode.cmd") {
                return Some(found);
            }
        } else if let Some(found) = find_on_path("opencode") {
            return Some(found);
        }
        let sidecar = PathBuf::from(std::env::var("LOCALAPPDATA").unwrap_or_default())
            .join("Programs")
            .join("@openworkdesktop")
            .join("resources")
            .join("sidecars")
            .join("opencode.exe");
        if sidecar.exists() {
            return Some(sidecar.to_string_lossy().to_string());
        }
        None
    }

    /// Base URL of the supervised server.
    pub fn base_url(&self) -> String {
        format!("http://{}:{}", self.hostname, self.port)
    }
}

/// Look for an executable on `PATH`.
pub fn find_on_path(name: &str) -> Option<String> {
    let path = std::env::var_os("PATH")?;
    for dir in std::env::split_paths(&path) {
        let candidate = dir.join(name);
        if candidate.is_file() {
            return Some(candidate.to_string_lossy().to_string());
        }
    }
    None
}
