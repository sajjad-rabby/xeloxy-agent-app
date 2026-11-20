//! Installing, upgrading and removing XELOXY.
//!
//! The installer is deliberately boring: it copies files, writes a
//! manifest of exactly what it placed, and registers the program so
//! Windows can uninstall it. Everything it does is recorded, so an
//! uninstall removes exactly what was installed and nothing else.
//!
//! Two rules hold throughout:
//!
//! 1. **The profile is never touched.** Configuration, memory, skills and
//!    the MCP registry live in the profile directory. An upgrade replaces
//!    the program files and leaves the profile alone.
//! 2. **Nothing is claimed that was not done.** The manifest lists the
//!    files that were actually written, and the uninstall entry is only
//!    registered after the files are in place.

use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

/// The name of the manifest the installer writes.
pub const MANIFEST_NAME: &str = "install-manifest.json";

/// What the installer placed on the machine.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Manifest {
    /// The version that was installed.
    pub version: String,
    /// Where the program files live.
    pub install_dir: PathBuf,
    /// Where the profile lives.
    pub profile_dir: PathBuf,
    /// The files that were written, relative to `install_dir`.
    pub files: Vec<String>,
    /// The shortcuts that were created.
    pub shortcuts: Vec<PathBuf>,
    /// When the install happened, in epoch milliseconds.
    pub installed_at: i64,
}

/// The outcome of an install.
#[derive(Debug, Clone)]
pub struct InstallReport {
    /// The directory the program was installed into.
    pub install_dir: PathBuf,
    /// The directory the profile lives in.
    pub profile_dir: PathBuf,
    /// The files that were written.
    pub files: Vec<PathBuf>,
    /// Whether an earlier installation was replaced.
    pub upgraded: bool,
}

/// What preparing the profile did.
#[derive(Debug, Clone)]
pub struct ProfileReport {
    /// The profile directory.
    pub profile_dir: PathBuf,
    /// Whether the profile was created by this run.
    pub created: bool,
    /// Whether a default configuration was written.
    pub config_written: bool,
}

/// Where the program files go by default.
///
/// The drive is part of the default because a machine with a small system
/// drive should not have the program land on it.
///
/// The path is the dedicated Rust tree, `E:\XELOXY-Rust\app`. It is
/// deliberately not `E:\Xeloxy`: that is the legacy Python installation
/// with the person's own data in it, and the Rust program must never
/// share a folder with it.
pub fn default_install_dir() -> PathBuf {
    PathBuf::from(r"E:\XELOXY-Rust\app")
}

/// Where the profile goes by default.
///
/// `E:\XELOXY-Rust\profile`, beside the program rather than inside it,
/// so the profile can be backed up or copied without the program files.
/// The logs land in `profile\logs` and the cache in `E:\XELOXY-Rust\cache`.
pub fn default_profile_dir() -> PathBuf {
    PathBuf::from(r"E:\XELOXY-Rust\profile")
}

/// Copy one file, creating the parent directory when it is missing.
fn copy_file(source: &Path, destination: &Path) -> std::io::Result<()> {
    if let Some(parent) = destination.parent() {
        std::fs::create_dir_all(parent)?;
    }
    std::fs::copy(source, destination)?;
    Ok(())
}

/// Prepare the profile.
///
/// The directories are created and a default configuration is written when
/// there is none. An existing profile is left exactly as it is: the
/// person's own configuration is never overwritten.
pub fn prepare_profile(profile_dir: &Path) -> std::io::Result<ProfileReport> {
    let existed = profile_dir.is_dir();
    std::fs::create_dir_all(profile_dir)?;

    let config = profile_dir.join("config").join("xeloxy.json");
    let config_written = !config.is_file();
    if config_written {
        if let Some(parent) = config.parent() {
            std::fs::create_dir_all(parent)?;
        }
        std::fs::write(&config, default_config())?;
    }

    Ok(ProfileReport {
        profile_dir: profile_dir.to_path_buf(),
        created: !existed,
        config_written,
    })
}

/// Install the program files.
///
/// `payload` is the list of files to place, as `(source, relative
/// destination)` pairs. The profile is not touched here: it is prepared
/// separately, so the staged flow can report on it before anything is
/// written.
pub fn install(
    payload: &[(PathBuf, String)],
    install_dir: &Path,
    profile_dir: &Path,
    version: &str,
) -> std::io::Result<InstallReport> {
    let manifest_path = install_dir.join(MANIFEST_NAME);
    let upgraded = manifest_path.is_file();

    std::fs::create_dir_all(install_dir)?;

    let mut files = Vec::new();
    for (source, relative) in payload {
        let destination = install_dir.join(relative);
        copy_file(source, &destination)?;
        files.push(destination);
    }

    // The program is told where its profile is, so an installed copy
    // opens the profile it was installed with rather than a new one.
    std::fs::write(
        install_dir.join(xeloxy_core::PROFILE_POINTER),
        profile_dir.to_string_lossy().as_bytes(),
    )?;

    let manifest = Manifest {
        version: version.to_string(),
        install_dir: install_dir.to_path_buf(),
        profile_dir: profile_dir.to_path_buf(),
        files: payload
            .iter()
            .map(|(_, relative)| relative.clone())
            .collect(),
        shortcuts: Vec::new(),
        installed_at: chrono_now(),
    };
    let raw = serde_json::to_string_pretty(&manifest)
        .map_err(|error| std::io::Error::new(std::io::ErrorKind::InvalidData, error))?;
    std::fs::write(&manifest_path, raw)?;

    Ok(InstallReport {
        install_dir: install_dir.to_path_buf(),
        profile_dir: profile_dir.to_path_buf(),
        files,
        upgraded,
    })
}

/// Record the shortcuts that were created.
///
/// The manifest is the record of what the installer placed, so the
/// shortcuts belong in it. Without them an uninstall would leave them
/// behind.
pub fn record_shortcuts(install_dir: &Path, shortcuts: &[PathBuf]) -> std::io::Result<()> {
    let manifest_path = install_dir.join(MANIFEST_NAME);
    if !manifest_path.is_file() {
        return Ok(());
    }
    let raw = std::fs::read_to_string(&manifest_path)?;
    let mut manifest: Manifest = serde_json::from_str(&raw)
        .map_err(|error| std::io::Error::new(std::io::ErrorKind::InvalidData, error))?;
    manifest.shortcuts = shortcuts.to_vec();
    let raw = serde_json::to_string_pretty(&manifest)
        .map_err(|error| std::io::Error::new(std::io::ErrorKind::InvalidData, error))?;
    std::fs::write(&manifest_path, raw)
}

/// Remove the program files.
///
/// The profile is left alone unless `remove_profile` is asked for. The
/// manifest is read first, so only the files that were installed are
/// removed.
pub fn uninstall(install_dir: &Path, remove_profile: bool) -> std::io::Result<UninstallReport> {
    let manifest_path = install_dir.join(MANIFEST_NAME);
    let mut removed = Vec::new();
    let mut profile_removed = false;
    let mut profile_dir = None;

    if manifest_path.is_file() {
        let raw = std::fs::read_to_string(&manifest_path)?;
        let manifest: Manifest = serde_json::from_str(&raw)
            .map_err(|error| std::io::Error::new(std::io::ErrorKind::InvalidData, error))?;
        profile_dir = Some(manifest.profile_dir.clone());

        for relative in &manifest.files {
            let path = install_dir.join(relative);
            if path.is_file() && std::fs::remove_file(&path).is_ok() {
                removed.push(path);
            }
        }
        for shortcut in &manifest.shortcuts {
            if shortcut.is_file() && std::fs::remove_file(shortcut).is_ok() {
                removed.push(shortcut.clone());
            }
        }

        // The pointer to the profile goes with the program.
        let pointer = install_dir.join(xeloxy_core::PROFILE_POINTER);
        if pointer.is_file() && std::fs::remove_file(&pointer).is_ok() {
            removed.push(pointer);
        }

        if remove_profile && manifest.profile_dir.is_dir() {
            std::fs::remove_dir_all(&manifest.profile_dir)?;
            profile_removed = true;
        }

        let _ = std::fs::remove_file(&manifest_path);
    }

    // The directory is only removed when it is empty, so a file the
    // installer did not place is never destroyed by accident.
    let _ = std::fs::remove_dir(install_dir);

    Ok(UninstallReport {
        removed,
        profile_removed,
        profile_dir,
    })
}

/// What an uninstall removed.
#[derive(Debug, Clone)]
pub struct UninstallReport {
    /// The files that were removed.
    pub removed: Vec<PathBuf>,
    /// Whether the profile was removed too.
    pub profile_removed: bool,
    /// The profile the install was using, when the manifest knew it.
    pub profile_dir: Option<PathBuf>,
}

/// The configuration a fresh profile starts with.
pub fn default_config() -> String {
    serde_json::to_string_pretty(&serde_json::json!({
        "ui_port": 4173,
        "engine_port": 4096,
        "routing_mode": "auto_route",
        "voice_mode": "auto_best",
        "preferred_provider": null,
        "preferred_model": null,
        "preferred_voice": null,
        "preferred_voice_brain": null,
        "local_vram_budget_mb": 4400,
        "avatar_vram_budget_mb": 950,
        "worker_threads": 4,
        "engine_enabled": true,
        "mcp_enabled": true,
        "memory_enabled": true,
        "python_enabled": true
    }))
    .unwrap_or_else(|_| "{}".to_string())
}

/// The current time in epoch milliseconds.
fn chrono_now() -> i64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|duration| duration.as_millis() as i64)
        .unwrap_or(0)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn payload(dir: &Path) -> Vec<(PathBuf, String)> {
        let source = dir.join("source.exe");
        std::fs::write(&source, b"binary").unwrap();
        vec![(source, "XELOXY.exe".to_string())]
    }

    /// Prepare the profile and install the files, the way the staged
    /// flow does.
    fn install_all(
        dir: &Path,
        install_dir: &Path,
        profile_dir: &Path,
        version: &str,
    ) -> (InstallReport, ProfileReport) {
        let profile = prepare_profile(profile_dir).unwrap();
        let report = install(&payload(dir), install_dir, profile_dir, version).unwrap();
        (report, profile)
    }

    #[test]
    fn an_install_places_the_files_and_writes_a_manifest() {
        let dir = tempfile::tempdir().unwrap();
        let install_dir = dir.path().join("install");
        let profile_dir = dir.path().join("profile");
        let files = payload(dir.path());

        let profile = prepare_profile(&profile_dir).unwrap();
        let report = install(&files, &install_dir, &profile_dir, "0.1.0").unwrap();
        assert!(!report.upgraded);
        assert!(profile.created);
        assert!(profile.config_written);
        assert!(install_dir.join("XELOXY.exe").is_file());
        assert!(install_dir.join(MANIFEST_NAME).is_file());
        assert!(profile_dir.join("config").join("xeloxy.json").is_file());
    }

    #[test]
    fn preparing_the_profile_again_keeps_the_persons_own_configuration() {
        let dir = tempfile::tempdir().unwrap();
        let profile_dir = dir.path().join("profile");

        let first = prepare_profile(&profile_dir).unwrap();
        assert!(first.created);
        assert!(first.config_written);

        let config = profile_dir.join("config").join("xeloxy.json");
        std::fs::write(&config, "{\"mine\":true}").unwrap();

        let second = prepare_profile(&profile_dir).unwrap();
        assert!(!second.created, "the profile was reported as new");
        assert!(!second.config_written, "the configuration was overwritten");
        assert_eq!(std::fs::read_to_string(&config).unwrap(), "{\"mine\":true}");
    }

    #[test]
    fn an_upgrade_keeps_the_profile() {
        let dir = tempfile::tempdir().unwrap();
        let install_dir = dir.path().join("install");
        let profile_dir = dir.path().join("profile");

        install_all(dir.path(), &install_dir, &profile_dir, "0.1.0");
        let config = profile_dir.join("config").join("xeloxy.json");
        std::fs::write(&config, "{\"mine\":true}").unwrap();

        let (report, profile) = install_all(dir.path(), &install_dir, &profile_dir, "0.2.0");
        assert!(report.upgraded);
        assert!(!profile.created);
        assert!(!profile.config_written);
        // The person's own configuration is untouched.
        assert_eq!(std::fs::read_to_string(&config).unwrap(), "{\"mine\":true}");
    }

    #[test]
    fn an_uninstall_removes_only_what_was_installed() {
        let dir = tempfile::tempdir().unwrap();
        let install_dir = dir.path().join("install");
        let profile_dir = dir.path().join("profile");
        install_all(dir.path(), &install_dir, &profile_dir, "0.1.0");

        // A file the installer did not place.
        let stranger = install_dir.join("notes.txt");
        std::fs::write(&stranger, "keep me").unwrap();

        let report = uninstall(&install_dir, false).unwrap();
        assert!(!install_dir.join("XELOXY.exe").exists());
        assert!(!install_dir.join(MANIFEST_NAME).exists());
        assert!(
            stranger.is_file(),
            "a file the installer did not place was removed"
        );
        assert!(
            profile_dir.is_dir(),
            "the profile was removed without being asked"
        );
        assert!(!report.profile_removed);
    }

    #[test]
    fn an_uninstall_can_remove_the_profile_when_asked() {
        let dir = tempfile::tempdir().unwrap();
        let install_dir = dir.path().join("install");
        let profile_dir = dir.path().join("profile");
        install_all(dir.path(), &install_dir, &profile_dir, "0.1.0");

        let report = uninstall(&install_dir, true).unwrap();
        assert!(report.profile_removed);
        assert!(!profile_dir.exists());
    }

    #[test]
    fn the_default_config_is_valid_json() {
        let raw = default_config();
        let parsed: serde_json::Value = serde_json::from_str(&raw).unwrap();
        assert_eq!(parsed["ui_port"], 4173);
        assert_eq!(parsed["engine_enabled"], true);
    }

    #[test]
    fn the_defaults_are_the_dedicated_rust_tree_on_e() {
        assert_eq!(default_install_dir(), PathBuf::from(r"E:\XELOXY-Rust\app"));
        assert_eq!(
            default_profile_dir(),
            PathBuf::from(r"E:\XELOXY-Rust\profile")
        );
    }

    #[test]
    fn the_defaults_never_point_at_the_legacy_python_installation() {
        // `E:\Xeloxy` is the legacy Python tree with the person's own
        // data in it. The Rust program must never share a folder with it.
        for path in [default_install_dir(), default_profile_dir()] {
            let text = path.to_string_lossy().to_lowercase();
            assert!(
                !text.starts_with(r"e:\xeloxy\\"),
                "the default points at the legacy Python tree: {text}"
            );
            assert!(
                !text.starts_with(r"e:\xeloxy agent"),
                "the default points at the old Rust build folder: {text}"
            );
        }
    }

    #[test]
    fn the_profile_sits_beside_the_program_and_the_cache_beside_the_profile() {
        // The profile is a sibling of the program, so the cache lands on
        // `E:\XELOXY-Rust\cache` and the logs on
        // `E:\XELOXY-Rust\profile\logs`.
        let paths = xeloxy_core::paths::XeloxyPaths::new(default_profile_dir());
        assert_eq!(paths.cache_dir(), PathBuf::from(r"E:\XELOXY-Rust\cache"));
        assert_eq!(
            paths.logs_dir(),
            PathBuf::from(r"E:\XELOXY-Rust\profile\logs")
        );
    }
}
