//! Filesystem layout used by every subsystem.

use std::path::{Path, PathBuf};

use crate::error::{Result, XeloxyError};

/// Canonical on-disk layout for a XELOXY installation.
///
/// ```text
/// <root>/
///   config/xeloxy.json          runtime configuration
///   memory/wiki/*.md            Karpathy style markdown wiki
///   memory/index.json           BM25 + graph index
///   skills/<name>/SKILL.md      synthesised skills
///   plugins/*.py                python plugins
///   python/                     uv managed virtualenvs
///   logs/xeloxy.log             runtime log
///   mcp/servers.json            MCP server registry
/// ```
#[derive(Debug, Clone)]
pub struct XeloxyPaths {
    root: PathBuf,
}

impl XeloxyPaths {
    pub fn new(root: impl Into<PathBuf>) -> Self {
        Self { root: root.into() }
    }

    /// Root directory of the installation.
    pub fn root(&self) -> &Path {
        &self.root
    }

    pub fn config_dir(&self) -> PathBuf {
        self.root.join("config")
    }

    pub fn config_file(&self) -> PathBuf {
        self.config_dir().join("xeloxy.json")
    }

    /// The conversations and the workspaces they are bound to.
    pub fn sessions_file(&self) -> PathBuf {
        self.config_dir().join("sessions.json")
    }

    pub fn memory_dir(&self) -> PathBuf {
        self.root.join("memory")
    }

    pub fn wiki_dir(&self) -> PathBuf {
        self.memory_dir().join("wiki")
    }

    pub fn memory_index_file(&self) -> PathBuf {
        self.memory_dir().join("index.json")
    }

    pub fn skills_dir(&self) -> PathBuf {
        self.root.join("skills")
    }

    pub fn plugins_dir(&self) -> PathBuf {
        self.root.join("plugins")
    }

    pub fn python_dir(&self) -> PathBuf {
        self.root.join("python")
    }

    pub fn logs_dir(&self) -> PathBuf {
        self.root.join("logs")
    }

    pub fn log_file(&self) -> PathBuf {
        self.logs_dir().join("xeloxy.log")
    }

    pub fn mcp_dir(&self) -> PathBuf {
        self.root.join("mcp")
    }

    pub fn mcp_servers_file(&self) -> PathBuf {
        self.mcp_dir().join("servers.json")
    }

    /// The cache directory.
    ///
    /// The cache sits beside the profile rather than inside it, so a
    /// profile can be copied or backed up without carrying a browser
    /// cache with it. For an installed program the profile is
    /// `E:\XELOXY-Rust\profile`, so the cache is `E:\XELOXY-Rust\cache`.
    pub fn cache_dir(&self) -> PathBuf {
        match self.root.parent() {
            Some(parent) if !parent.as_os_str().is_empty() => parent.join("cache"),
            _ => self.root.join("cache"),
        }
    }

    /// The WebView2 user data folder.
    ///
    /// Without this the webview writes its profile into the user's local
    /// application data on the system drive, which puts part of an
    /// installed program back on C:.
    pub fn webview_data_dir(&self) -> PathBuf {
        self.cache_dir().join("webview2")
    }

    /// Create every directory the runtime expects.
    pub fn ensure(&self) -> Result<()> {
        for dir in [
            self.config_dir(),
            self.memory_dir(),
            self.wiki_dir(),
            self.skills_dir(),
            self.plugins_dir(),
            self.python_dir(),
            self.logs_dir(),
            self.mcp_dir(),
        ] {
            std::fs::create_dir_all(&dir).map_err(|e| XeloxyError::io(&dir, e))?;
        }
        Ok(())
    }

    /// The root used when nothing else is specified.
    ///
    /// The order is deliberate, and it is the same for the command line
    /// and the desktop shell, so both always use the same profile:
    ///
    /// 1. `XELOXY_HOME` â€” an explicit override.
    /// 2. `profile-path.txt` next to the running program â€” what the
    ///    installer writes, so an installed copy uses the profile it was
    ///    installed with.
    /// 3. The working directory's `.xeloxy` â€” what a checkout wants.
    pub fn discover_default() -> Self {
        if let Some(home) = std::env::var_os("XELOXY_HOME") {
            if !home.is_empty() {
                return Self::new(PathBuf::from(home));
            }
        }
        if let Some(path) = installed_profile_path() {
            return Self::new(path);
        }
        let base = std::env::current_dir().unwrap_or_else(|_| PathBuf::from("."));
        Self::new(base.join(".xeloxy"))
    }

    /// Root used for user level configuration (not project scoped).
    pub fn user_root() -> Self {
        let base = dirs::config_dir()
            .or_else(dirs::home_dir)
            .unwrap_or_else(|| PathBuf::from("."));
        Self::new(base.join("xeloxy"))
    }
}

/// The name of the file the installer writes next to the program.
pub const PROFILE_POINTER: &str = "profile-path.txt";

/// The profile root the program uses when nothing else is specified.
///
/// This is the same resolution [`XeloxyPaths::discover_default`] performs,
/// exposed on its own for the parts of the program that need only the
/// root.
pub fn default_profile_root() -> PathBuf {
    XeloxyPaths::discover_default().root().to_path_buf()
}

/// The profile an installed program was installed with.
///
/// The installer writes the profile location next to the program, so an
/// installed copy always opens the profile it was installed with rather
/// than a new one somewhere else.
pub fn installed_profile_path() -> Option<PathBuf> {
    let pointer = profile_pointer_path()?;
    let raw = std::fs::read_to_string(pointer).ok()?;
    parse_profile_pointer(&raw)
}

/// Where the pointer to the profile is written.
///
/// The pointer sits next to the program, so an installed copy opens the
/// profile it was installed with rather than a new one somewhere else.
pub fn profile_pointer_path() -> Option<PathBuf> {
    let exe = std::env::current_exe().ok()?;
    Some(exe.parent()?.join(PROFILE_POINTER))
}

/// Read a profile path out of the pointer file.
///
/// A text editor on Windows may leave a byte order mark in front of the
/// path, and that mark is not whitespace, so it has to go explicitly.
pub fn parse_profile_pointer(raw: &str) -> Option<PathBuf> {
    let trimmed = raw.trim().trim_start_matches('\u{feff}').trim();
    if trimmed.is_empty() {
        return None;
    }
    Some(PathBuf::from(trimmed))
}

/// Where the active profile root came from.
///
/// The command line and the desktop shell print this so there is never a
/// question about which directory holds the configuration.
pub fn profile_source() -> String {
    if let Some(home) = std::env::var_os("XELOXY_HOME") {
        if !home.is_empty() {
            return format!("XELOXY_HOME={}", home.to_string_lossy());
        }
    }
    if installed_profile_path().is_some() {
        return format!("the installed profile pointer ({PROFILE_POINTER})");
    }
    "the working directory (.xeloxy)".to_string()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_plain_pointer_is_read_as_written() {
        let path = parse_profile_pointer("E:\\XELOXY-Rust\\profile").expect("a path");
        assert_eq!(path, PathBuf::from("E:\\XELOXY-Rust\\profile"));
    }

    #[test]
    fn a_byte_order_mark_does_not_become_part_of_the_path() {
        let path = parse_profile_pointer("\u{feff}E:\\XELOXY-Rust\\profile").expect("a path");
        assert_eq!(path, PathBuf::from("E:\\XELOXY-Rust\\profile"));
    }

    #[test]
    fn surrounding_whitespace_is_ignored() {
        let path = parse_profile_pointer("  E:\\XELOXY-Rust\\profile \r\n").expect("a path");
        assert_eq!(path, PathBuf::from("E:\\XELOXY-Rust\\profile"));
    }

    #[test]
    fn an_empty_pointer_is_not_a_profile() {
        assert!(parse_profile_pointer("").is_none());
        assert!(parse_profile_pointer("   \r\n").is_none());
        assert!(parse_profile_pointer("\u{feff}").is_none());
    }
}
