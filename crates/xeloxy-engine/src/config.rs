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
