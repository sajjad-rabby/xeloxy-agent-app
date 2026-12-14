//! Python runtime backed by `uv` (Astral) with a project local virtualenv.

use std::ffi::OsStr;
use std::path::{Path, PathBuf};
use std::process::Stdio;

use tokio::process::Command;
use xeloxy_core::{HideConsole, Result, XeloxyError};

/// Result of running a Python command.
#[derive(Debug, Clone, PartialEq)]
pub struct CommandOutput {
    pub status: i32,
    pub stdout: String,
    pub stderr: String,
}

impl CommandOutput {
    pub fn success(&self) -> bool {
        self.status == 0
    }
}

/// A uv managed Python environment.
#[derive(Debug, Clone)]
pub struct PythonRuntime {
    uv: PathBuf,
    venv_dir: PathBuf,
}

impl PythonRuntime {
    /// Locate `uv` and prepare the virtualenv directory.
    pub fn discover(venv_dir: impl Into<PathBuf>) -> Result<Self> {
        let uv = find_uv().ok_or_else(|| {
            XeloxyError::Config("uv not found on PATH (install Astral's uv)".into())
        })?;
        Ok(Self::with_uv(uv, venv_dir))
    }

    /// A runtime that uses a known `uv`.
    ///
    /// The path is given rather than looked up, so the layout of the
    /// virtualenv can be checked on a machine that has no `uv` installed.
    pub fn with_uv(uv: impl Into<PathBuf>, venv_dir: impl Into<PathBuf>) -> Self {
        Self {
            uv: uv.into(),
            venv_dir: venv_dir.into(),
        }
    }

    pub fn uv_path(&self) -> &Path {
        &self.uv
    }

    pub fn venv_dir(&self) -> &Path {
        &self.venv_dir
    }

    /// The interpreter inside the virtualenv.
    pub fn python_executable(&self) -> PathBuf {
        if cfg!(windows) {
            self.venv_dir.join("Scripts").join("python.exe")
        } else {
            self.venv_dir.join("bin").join("python")
        }
    }

    /// `uv --version`.
    pub async fn uv_version(&self) -> Result<String> {
        let output = self.run_uv(&["--version"]).await?;
        Ok(output.stdout.trim().to_string())
    }

    /// Create the virtualenv if needed and install the requested packages.
    pub async fn ensure_env(&self, packages: &[&str]) -> Result<PathBuf> {
        std::fs::create_dir_all(&self.venv_dir).map_err(|e| XeloxyError::io(&self.venv_dir, e))?;

        if !self.python_executable().exists() {
            let output = self
                .run_uv(&["venv", &self.venv_dir.to_string_lossy()])
                .await?;
            if !output.success() {
                return Err(XeloxyError::Config(format!(
                    "uv venv failed: {}",
                    output.stderr.trim()
                )));
            }
        }

        if !packages.is_empty() {
            let python = self.python_executable().to_string_lossy().to_string();
            let mut args = vec!["pip", "install"];
            args.extend_from_slice(packages);
            args.push("--python");
            args.push(&python);
            let output = self.run_uv(&args).await?;
            if !output.success() {
                return Err(XeloxyError::Config(format!(
                    "uv pip install failed: {}",
                    output.stderr.trim()
                )));
            }
        }

        Ok(self.python_executable())
    }

    /// Run a script with the virtualenv interpreter.
    pub async fn run_script(&self, script: &Path, args: &[String]) -> Result<CommandOutput> {
        let mut command = Command::new(self.python_executable());
        command.arg(script);
        command.args(args);
        command.stdin(Stdio::null());
        self.run(command).await
    }

    /// Run a snippet of Python code.
    pub async fn run_inline(&self, code: &str) -> Result<CommandOutput> {
        let mut command = Command::new(self.python_executable());
        command.arg("-c").arg(code);
        command.stdin(Stdio::null());
        self.run(command).await
    }

    async fn run_uv(&self, args: &[&str]) -> Result<CommandOutput> {
        let mut command = Command::new(&self.uv);
        command.args(args);
        command.stdin(Stdio::null());
        self.run(command).await
    }

    async fn run(&self, mut command: Command) -> Result<CommandOutput> {
        // A desktop application must not open a console window every time
        // it runs a script.
        command.hide_console();
        let output = command
            .output()
            .await
            .map_err(|e| XeloxyError::Config(format!("python command failed: {e}")))?;
        Ok(CommandOutput {
            status: output.status.code().unwrap_or(-1),
            stdout: String::from_utf8_lossy(&output.stdout).to_string(),
            stderr: String::from_utf8_lossy(&output.stderr).to_string(),
        })
    }
}

/// Find `uv` on PATH or in the usual install locations.
pub fn find_uv() -> Option<PathBuf> {
    find_uv_with(
        std::env::var_os("PATH").as_deref(),
        std::env::var_os("XELOXY_UV_BIN").as_deref(),
        std::env::var_os("LOCALAPPDATA").as_deref(),
    )
}

/// Find `uv` against a given environment.
///
/// The environment is passed in so the lookup can be checked without
/// changing the machine's own `PATH`: a test that asserted `uv` was
/// installed passed on one workstation and failed on every machine that
/// did not have it.
///
/// The order is the same as the machine's: an explicit path first, then
/// the `PATH`, then the usual install folder.
pub(crate) fn find_uv_with(
    path: Option<&OsStr>,
    explicit: Option<&OsStr>,
    local_app_data: Option<&OsStr>,
) -> Option<PathBuf> {
    if let Some(explicit) = explicit {
        let candidate = PathBuf::from(explicit);
        if candidate.is_file() {
            return Some(candidate);
        }
    }
    if let Some(path) = path {
        for dir in std::env::split_paths(path) {
            for name in ["uv.exe", "uv"] {
                let candidate = dir.join(name);
                if candidate.is_file() {
                    return Some(candidate);
                }
            }
        }
    }
    if let Some(local) = local_app_data {
        let candidate = PathBuf::from(local)
            .join("Programs")
            .join("Python")
            .join("Python312")
            .join("Scripts")
            .join("uv.exe");
        if candidate.is_file() {
            return Some(candidate);
        }
    }
    None
}
