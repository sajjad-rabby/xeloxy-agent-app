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
    /// 1. `XELOXY_HOME` — an explicit override.
    /// 2. `profile-path.txt` next to the running program — what the
    ///    installer writes, so an installed copy uses the profile it was
    ///    installed with.
    /// 3. The working directory's `.xeloxy` — what a checkout wants.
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
    let exe = std::env::current_exe().ok()?;
    let pointer = exe.parent()?.join(PROFILE_POINTER);
    let raw = std::fs::read_to_string(pointer).ok()?;
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return None;
    }
    Some(PathBuf::from(trimmed))
}
