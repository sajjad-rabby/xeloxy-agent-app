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

use std::path::{Component, Path, PathBuf};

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
/// The path is the per-user program folder that the Windows setup uses:
/// `%LOCALAPPDATA%\Programs\XELOXY`. The two installers agree, so a
/// program installed by either one is found by the other, and a person
/// who installs twice does not end up with two copies.
///
/// It is deliberately not `E:\Xeloxy`: that is the legacy Python
/// installation with the person's own data in it, and the Rust program
/// must never share a folder with it.
///
/// It is also not inside `E:\XELOXY-Rust`. That folder holds the release
/// artifacts, the shared toolchains and the secrets. It is not an
/// install location, and nothing the person installs may write into it.
pub fn default_install_dir() -> PathBuf {
    default_local_app_data().join("Programs").join("XELOXY")
}

/// Where the profile goes by default.
///
/// `%LOCALAPPDATA%\XELOXY`, beside the program rather than inside it, so
/// the profile can be backed up or copied without the program files. The
/// logs land in `XELOXY\logs` and the cache in `XELOXY-cache`.
///
/// The profile is separate from the program folder because uninstalling
/// the program must never take the person's conversations with it.
pub fn default_profile_dir() -> PathBuf {
    default_local_app_data().join("XELOXY")
}

/// The user's local application data folder.
///
/// This is where Windows itself puts a per-user program's data, so the
/// installer follows the platform rather than inventing a location. The
/// name is read from the environment because Windows owns it.
fn default_local_app_data() -> PathBuf {
    if let Some(dir) = std::env::var_os("LOCALAPPDATA") {
        if !dir.is_empty() {
            return PathBuf::from(dir);
        }
    }
    if let Some(profile) = std::env::var_os("USERPROFILE") {
        if !profile.is_empty() {
            return PathBuf::from(profile).join("AppData").join("Local");
        }
    }
    PathBuf::from(".")
}

/// Copy one file, creating the parent directory when it is missing.
///
/// The installer can be run from the folder it installs into, and Windows
/// will not let a running program be overwritten. The old file is renamed
/// first, which Windows does allow, and the new one takes its place.
fn copy_file(source: &Path, destination: &Path) -> std::io::Result<()> {
    if let Some(parent) = destination.parent() {
        std::fs::create_dir_all(parent)?;
    }
    if is_the_running_program(destination) {
        return replace_the_running_program(source, destination);
    }
    std::fs::copy(source, destination)?;
    Ok(())
}

/// Whether this path is the program that is running now.
fn is_the_running_program(path: &Path) -> bool {
    let Ok(current) = std::env::current_exe() else {
        return false;
    };
    // The two paths are compared as the files they are, so a relative path
    // and an absolute one are recognised as the same program.
    let current = current.canonicalize().unwrap_or(current);
    let path = path.canonicalize().unwrap_or_else(|_| path.to_path_buf());
    current == path
}

/// Put a new file in the place of the program that is running now.
///
/// Windows will not let a running program be written to, but it does let
/// it be renamed. The old file is renamed beside the new one, the new one
/// is copied into its place, and a second copy of the installer is asked
/// to remove the renamed file once this one has gone. If the copy fails
/// the old file is renamed back, so the folder is never left without an
/// installer.
fn replace_the_running_program(source: &Path, destination: &Path) -> std::io::Result<()> {
    // The rename has to stay on the same drive, so the old file is renamed
    // beside the new one rather than moved to the temporary folder.
    let name = destination
        .file_name()
        .map(|name| name.to_string_lossy().to_string())
        .unwrap_or_else(|| "xeloxy-installer.exe".to_string());
    let old = destination.with_file_name(format!(
        "{}.old-{}-{}",
        name,
        std::process::id(),
        chrono_now()
    ));
    let _ = std::fs::remove_file(&old);
    std::fs::rename(destination, &old)?;
    match std::fs::copy(source, destination) {
        Ok(_) => {
            let _ = remove_when_unlocked(&old, destination);
            Ok(())
        }
        Err(err) => {
            let _ = std::fs::rename(&old, destination);
            Err(err)
        }
    }
}

/// Ask a second copy of the installer to remove a file that is still locked.
///
/// The file cannot be removed while this program is running, so the copy
/// that was just put in place is asked to do it. It waits for the lock to
/// go, which happens when this program ends.
fn remove_when_unlocked(old: &Path, helper: &Path) -> std::io::Result<()> {
    let mut command = std::process::Command::new(helper);
    command.arg("cleanup").arg("--remove").arg(old);
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        // The helper is not a window the person should see.
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        command.creation_flags(CREATE_NO_WINDOW);
    }
    command.spawn().map(|_| ())
}

/// Ask a copy of the installer to remove the program that is running now.
///
/// The file cannot be removed while this program is running, so a copy is
/// put in the temporary folder and asked to remove the file once this
/// program has gone. The copy removes itself afterwards, so nothing is
/// left behind.
fn remove_the_running_program_after_exit(path: &Path, install_dir: &Path) -> std::io::Result<()> {
    let helper = std::env::temp_dir().join(format!(
        "xeloxy-cleanup-{}-{}.exe",
        std::process::id(),
        chrono_now()
    ));
    let _ = std::fs::remove_file(&helper);
    std::fs::copy(std::env::current_exe()?, &helper)?;
    let mut command = std::process::Command::new(&helper);
    command
        .arg("cleanup")
        .arg("--remove")
        .arg(path)
        .arg("--remove-self")
        .arg("--remove-dir")
        .arg(install_dir);
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        // The helper is not a window the person should see.
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        command.creation_flags(CREATE_NO_WINDOW);
    }
    command.spawn().map(|_| ())
}

/// Prepare the profile.
///
/// The directories are created and a default configuration is written when
/// there is none. An existing profile is left exactly as it is: the
/// person's own configuration is never overwritten.
///
/// The one exception is the engine path. The installer owns that key,
/// because the engine it ships is the build the program was tested with.
/// It is written when the key is empty, and when it names a file that is
/// no longer there. A path the person chose and that still exists is left
/// alone. The configuration is backed up before it is changed.
pub fn prepare_profile(
    profile_dir: &Path,
    engine_binary: Option<&Path>,
) -> std::io::Result<ProfileReport> {
    let existed = profile_dir.is_dir();
    std::fs::create_dir_all(profile_dir)?;

    let config = profile_dir.join("config").join("xeloxy.json");
    let config_written = !config.is_file();
    if config_written {
        if let Some(parent) = config.parent() {
            std::fs::create_dir_all(parent)?;
        }
        let mut raw = default_config();
        if let Some(engine) = engine_binary {
            raw = with_engine_binary(&raw, engine)?;
        }
        std::fs::write(&config, raw)?;
    } else if let Some(engine) = engine_binary {
        set_engine_binary(&config, engine)?;
    }

    Ok(ProfileReport {
        profile_dir: profile_dir.to_path_buf(),
        created: !existed,
        config_written,
    })
}

/// Put the engine path into a configuration that has just been created.
fn with_engine_binary(raw: &str, engine: &Path) -> std::io::Result<String> {
    let mut value: serde_json::Value = serde_json::from_str(raw).map_err(invalid_data)?;
    if let Some(object) = value.as_object_mut() {
        object.insert(
            "engine_binary".to_string(),
            serde_json::Value::String(engine.to_string_lossy().to_string()),
        );
    }
    serde_json::to_string_pretty(&value).map_err(invalid_data)
}

/// Name the engine the installer shipped in an existing configuration.
///
/// The key is only changed when it is empty or when it names a file that
/// is no longer there. A path the person chose and that still exists is
/// left alone, because it is their choice and it works.
///
/// The configuration is copied to a backup file first, so a change can be
/// undone by hand.
pub fn set_engine_binary(config: &Path, engine: &Path) -> std::io::Result<bool> {
    if !config.is_file() {
        return Ok(false);
    }
    let raw = std::fs::read_to_string(config)?;
    let mut value: serde_json::Value = serde_json::from_str(&raw).map_err(invalid_data)?;

    let wanted = engine.to_string_lossy().to_string();
    let current = value
        .get("engine_binary")
        .and_then(serde_json::Value::as_str)
        .map(str::to_string);

    let replace = match current.as_deref() {
        None | Some("") => true,
        // A path that names this engine is left alone, even when the file
        // is not there yet, because the installer is about to put it there.
        Some(existing) => existing != wanted && !Path::new(existing).is_file(),
    };
    if !replace {
        return Ok(false);
    }

    if let Some(object) = value.as_object_mut() {
        object.insert(
            "engine_binary".to_string(),
            serde_json::Value::String(wanted),
        );
    }

    // The backup is written before the configuration is replaced.
    let backup = config.with_extension(format!("json.bak-{}", chrono_now()));
    std::fs::copy(config, &backup)?;

    let updated = serde_json::to_string_pretty(&value).map_err(invalid_data)?;
    std::fs::write(config, updated)?;
    Ok(true)
}

/// Turn a serialisation failure into an input error.
fn invalid_data(error: serde_json::Error) -> std::io::Error {
    std::io::Error::new(std::io::ErrorKind::InvalidData, error)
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

/// Refuse a manifest whose paths could delete anything the installer did
/// not place.
///
/// Payload files must be relative paths that stay inside the install
/// directory, shortcuts must be the XELOXY links the installer creates,
/// the manifest must belong to this install directory, and a profile
/// removal must name a directory that does not overlap the program.
fn validate_manifest(
    manifest: &Manifest,
    install_dir: &Path,
    remove_profile: bool,
) -> std::io::Result<()> {
    fn refuse(message: String) -> std::io::Error {
        std::io::Error::new(std::io::ErrorKind::InvalidData, message)
    }
    let canonical = |path: &Path| path.canonicalize().unwrap_or_else(|_| path.to_path_buf());

    if canonical(&manifest.install_dir) != canonical(install_dir) {
        return Err(refuse(format!(
            "the manifest belongs to {} but the uninstall was asked to remove {};              refusing to delete anything",
            manifest.install_dir.display(),
            install_dir.display()
        )));
    }

    for relative in &manifest.files {
        let path = Path::new(relative);
        let escapes = relative.is_empty()
            || path.is_absolute()
            || path.components().any(|component| {
                matches!(
                    component,
                    Component::ParentDir | Component::RootDir | Component::Prefix(_)
                )
            });
        if escapes {
            return Err(refuse(format!(
                "the manifest names a file outside the install directory: {relative}"
            )));
        }
        // A junction or symlink inside the install directory must not turn
        // a recorded file into a deletion elsewhere.
        let joined = install_dir.join(path);
        if joined.exists() && !canonical(&joined).starts_with(canonical(install_dir)) {
            return Err(refuse(format!(
                "the manifest file {relative} resolves outside the install directory"
            )));
        }
    }

    for shortcut in &manifest.shortcuts {
        if shortcut.file_name().and_then(|name| name.to_str()) != Some("XELOXY.lnk") {
            return Err(refuse(format!(
                "the manifest names a shortcut the installer did not create: {}",
                shortcut.display()
            )));
        }
    }

    if remove_profile {
        let profile = canonical(&manifest.profile_dir);
        let install = canonical(install_dir);
        if manifest.profile_dir.as_os_str().is_empty()
            || profile.parent().is_none()
            || profile == install
            || install.starts_with(&profile)
            || profile.starts_with(&install)
        {
            return Err(refuse(format!(
                "refusing to remove the profile at {}: it overlaps the program directory",
                manifest.profile_dir.display()
            )));
        }
    }
    Ok(())
}

/// Remove the program files.
///
/// The profile is left alone unless `remove_profile` is asked for. The
/// manifest is read first, so only the files that were installed are
/// removed.
pub fn uninstall(install_dir: &Path, remove_profile: bool) -> std::io::Result<UninstallReport> {
    let manifest_path = install_dir.join(MANIFEST_NAME);
    let mut removed = Vec::new();
    let mut deferred = Vec::new();
    let mut profile_removed = false;
    let mut profile_dir = None;

    if manifest_path.is_file() {
        let raw = std::fs::read_to_string(&manifest_path)?;
        let manifest: Manifest = serde_json::from_str(&raw)
            .map_err(|error| std::io::Error::new(std::io::ErrorKind::InvalidData, error))?;
        // The manifest is a file on disk: it can be corrupt, synced from
        // another machine, or crafted. Nothing it names is deleted until
        // every path it carries has been proven to be one the installer
        // itself could have written.
        validate_manifest(&manifest, install_dir, remove_profile)?;
        profile_dir = Some(manifest.profile_dir.clone());

        for relative in &manifest.files {
            let path = install_dir.join(relative);
            if !path.is_file() {
                continue;
            }
            if is_the_running_program(&path) {
                // The file is locked while this program runs, so a copy of
                // the installer is asked to remove it once this program has
                // gone.
                if remove_the_running_program_after_exit(&path, install_dir).is_ok() {
                    deferred.push(path.clone());
                }
                continue;
            }
            if std::fs::remove_file(&path).is_ok() {
                removed.push(path.clone());
                // A folder the installer made for the file goes with it,
                // but only when it is empty. A folder the person put
                // something else in is left alone.
                if let Some(parent) = path.parent() {
                    if parent != install_dir && parent.starts_with(install_dir) {
                        let _ = std::fs::remove_dir(parent);
                    }
                }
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
        deferred,
        profile_removed,
        profile_dir,
    })
}

/// What an uninstall removed.
#[derive(Debug, Clone)]
pub struct UninstallReport {
    /// The files that were removed.
    pub removed: Vec<PathBuf>,
    /// The files that will be removed once this program has closed.
    pub deferred: Vec<PathBuf>,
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
        "engine_binary": null,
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
        let profile = prepare_profile(profile_dir, None).unwrap();
        let report = install(&payload(dir), install_dir, profile_dir, version).unwrap();
        (report, profile)
    }

    fn write_manifest(install_dir: &Path, manifest: &Manifest) {
        std::fs::create_dir_all(install_dir).unwrap();
        std::fs::write(
            install_dir.join(MANIFEST_NAME),
            serde_json::to_string_pretty(manifest).unwrap(),
        )
        .unwrap();
    }

    fn manifest_for(install_dir: &Path, profile_dir: &Path) -> Manifest {
        Manifest {
            version: "0.1.0".to_string(),
            install_dir: install_dir.to_path_buf(),
            profile_dir: profile_dir.to_path_buf(),
            files: Vec::new(),
            shortcuts: Vec::new(),
            installed_at: 0,
        }
    }

    #[test]
    fn a_crafted_manifest_cannot_delete_outside_the_install() {
        let dir = tempfile::tempdir().unwrap();
        let install_dir = dir.path().join("install");
        let profile_dir = dir.path().join("profile");
        let outside = dir.path().join("important.txt");
        std::fs::write(&outside, b"keep me").unwrap();

        for files in [
            vec!["../important.txt".to_string()],
            vec![outside.to_string_lossy().to_string()],
        ] {
            let mut manifest = manifest_for(&install_dir, &profile_dir);
            manifest.files = files;
            write_manifest(&install_dir, &manifest);
            assert!(uninstall(&install_dir, false).is_err());
            assert!(outside.is_file(), "the outside file was deleted");
        }

        // A shortcut the installer never creates is refused the same way.
        let mut manifest = manifest_for(&install_dir, &profile_dir);
        manifest.shortcuts = vec![outside.clone()];
        write_manifest(&install_dir, &manifest);
        assert!(uninstall(&install_dir, false).is_err());
        assert!(outside.is_file());

        // And a manifest belonging to another install removes nothing here.
        let mut manifest = manifest_for(&dir.path().join("elsewhere"), &profile_dir);
        manifest.files = vec!["XELOXY.exe".to_string()];
        write_manifest(&install_dir, &manifest);
        std::fs::write(install_dir.join("XELOXY.exe"), b"binary").unwrap();
        assert!(uninstall(&install_dir, false).is_err());
        assert!(install_dir.join("XELOXY.exe").is_file());
    }

    #[test]
    fn profile_removal_refuses_a_directory_that_overlaps_the_program() {
        let dir = tempfile::tempdir().unwrap();
        let install_dir = dir.path().join("install");
        // The profile names the parent of the install: removing it would
        // take the program and everything beside it.
        let manifest = manifest_for(&install_dir, dir.path());
        write_manifest(&install_dir, &manifest);
        assert!(uninstall(&install_dir, true).is_err());
        assert!(install_dir.is_dir());
    }

    #[test]
    fn an_install_places_the_files_and_writes_a_manifest() {
        let dir = tempfile::tempdir().unwrap();
        let install_dir = dir.path().join("install");
        let profile_dir = dir.path().join("profile");
        let files = payload(dir.path());

        let profile = prepare_profile(&profile_dir, None).unwrap();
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

        let first = prepare_profile(&profile_dir, None).unwrap();
        assert!(first.created);
        assert!(first.config_written);

        let config = profile_dir.join("config").join("xeloxy.json");
        std::fs::write(&config, "{\"mine\":true}").unwrap();

        let second = prepare_profile(&profile_dir, None).unwrap();
        assert!(!second.created, "the profile was reported as new");
        assert!(!second.config_written, "the configuration was overwritten");
        assert_eq!(std::fs::read_to_string(&config).unwrap(), "{\"mine\":true}");
    }

    #[test]
    fn a_fresh_profile_names_the_engine_the_installer_shipped() {
        let dir = tempfile::tempdir().unwrap();
        let profile_dir = dir.path().join("profile");
        let engine = dir.path().join("app").join("engine").join("opencode2.exe");

        prepare_profile(&profile_dir, Some(&engine)).unwrap();

        let config = profile_dir.join("config").join("xeloxy.json");
        let parsed: serde_json::Value =
            serde_json::from_str(&std::fs::read_to_string(&config).unwrap()).unwrap();
        assert_eq!(parsed["engine_binary"], engine.to_string_lossy().as_ref());
    }

    #[test]
    fn an_existing_profile_keeps_its_own_settings_and_gains_the_engine() {
        let dir = tempfile::tempdir().unwrap();
        let profile_dir = dir.path().join("profile");
        let config = profile_dir.join("config").join("xeloxy.json");
        std::fs::create_dir_all(config.parent().unwrap()).unwrap();
        std::fs::write(&config, "{\"mine\":true}").unwrap();

        let engine = dir.path().join("app").join("engine").join("opencode2.exe");
        prepare_profile(&profile_dir, Some(&engine)).unwrap();

        let parsed: serde_json::Value =
            serde_json::from_str(&std::fs::read_to_string(&config).unwrap()).unwrap();
        assert_eq!(parsed["mine"], true, "the person's own setting was lost");
        assert_eq!(parsed["engine_binary"], engine.to_string_lossy().as_ref());
    }

    #[test]
    fn an_engine_path_the_person_chose_is_left_alone() {
        let dir = tempfile::tempdir().unwrap();
        let config = dir.path().join("xeloxy.json");
        let chosen = dir.path().join("my-engine.exe");
        std::fs::write(&chosen, b"engine").unwrap();
        let raw = serde_json::json!({ "engine_binary": chosen.to_string_lossy() });
        std::fs::write(&config, raw.to_string()).unwrap();

        let shipped = dir.path().join("app").join("engine").join("opencode2.exe");
        let changed = set_engine_binary(&config, &shipped).unwrap();

        assert!(!changed, "the person's own engine path was replaced");
        let parsed: serde_json::Value =
            serde_json::from_str(&std::fs::read_to_string(&config).unwrap()).unwrap();
        assert_eq!(parsed["engine_binary"], chosen.to_string_lossy().as_ref());
    }

    #[test]
    fn the_engine_path_that_is_about_to_be_installed_is_left_alone() {
        let dir = tempfile::tempdir().unwrap();
        let config = dir.path().join("xeloxy.json");
        let shipped = dir.path().join("app").join("engine").join("opencode2.exe");
        let raw = serde_json::json!({ "engine_binary": shipped.to_string_lossy() });
        std::fs::write(&config, raw.to_string()).unwrap();

        // The engine is not there yet, because the installer has not put
        // it there yet. The path is still right, so nothing is changed.
        let changed = set_engine_binary(&config, &shipped).unwrap();

        assert!(!changed, "the path that was already right was rewritten");
        let backups = std::fs::read_dir(dir.path())
            .unwrap()
            .filter_map(Result::ok)
            .filter(|entry| {
                entry
                    .file_name()
                    .to_string_lossy()
                    .starts_with("xeloxy.json.bak-")
            })
            .count();
        assert_eq!(backups, 0, "a backup was written for nothing");
    }

    #[test]
    fn an_engine_path_that_is_no_longer_there_is_replaced_and_backed_up() {
        let dir = tempfile::tempdir().unwrap();
        let config = dir.path().join("xeloxy.json");
        let gone = dir.path().join("old-engine.exe");
        let raw = serde_json::json!({ "engine_binary": gone.to_string_lossy() });
        std::fs::write(&config, raw.to_string()).unwrap();

        let shipped = dir.path().join("app").join("engine").join("opencode2.exe");
        let changed = set_engine_binary(&config, &shipped).unwrap();

        assert!(changed, "the engine path that was not there was kept");
        let parsed: serde_json::Value =
            serde_json::from_str(&std::fs::read_to_string(&config).unwrap()).unwrap();
        assert_eq!(parsed["engine_binary"], shipped.to_string_lossy().as_ref());

        // The old configuration is still on disk, so the change can be
        // undone by hand.
        let backups: Vec<_> = std::fs::read_dir(dir.path())
            .unwrap()
            .filter_map(Result::ok)
            .filter(|entry| {
                entry
                    .file_name()
                    .to_string_lossy()
                    .starts_with("xeloxy.json.bak-")
            })
            .collect();
        assert_eq!(backups.len(), 1, "the configuration was not backed up");
    }

    #[test]
    fn the_running_program_is_recognised() {
        let current = std::env::current_exe().expect("current exe");
        assert!(
            is_the_running_program(&current),
            "the program that is running now was not recognised"
        );
        let dir = tempfile::tempdir().unwrap();
        assert!(
            !is_the_running_program(&dir.path().join("something.exe")),
            "another file was taken for the running program"
        );
    }

    #[test]
    fn a_file_is_put_in_the_place_of_the_running_program() {
        let dir = tempfile::tempdir().unwrap();
        let destination = dir.path().join("xeloxy-installer.exe");
        std::fs::write(&destination, b"old").unwrap();
        let source = dir.path().join("new.exe");
        std::fs::write(&source, b"new").unwrap();

        replace_the_running_program(&source, &destination).unwrap();

        assert_eq!(
            std::fs::read(&destination).unwrap(),
            b"new",
            "the new file did not take the place of the old one"
        );
        // The old file is renamed beside the new one, because it is still
        // locked while this program runs. A second copy of the installer
        // removes it once this program has gone.
        let renamed: Vec<_> = std::fs::read_dir(dir.path())
            .unwrap()
            .filter_map(Result::ok)
            .filter(|entry| {
                entry
                    .file_name()
                    .to_string_lossy()
                    .starts_with("xeloxy-installer.exe.old-")
            })
            .map(|entry| entry.path())
            .collect();
        assert_eq!(
            renamed.len(),
            1,
            "the old file was not renamed beside the new one"
        );
        for path in renamed {
            let _ = std::fs::remove_file(path);
        }
    }

    #[test]
    fn the_old_file_comes_back_when_the_copy_fails() {
        let dir = tempfile::tempdir().unwrap();
        let destination = dir.path().join("xeloxy-installer.exe");
        std::fs::write(&destination, b"old").unwrap();
        let source = dir.path().join("missing.exe");

        let err = replace_the_running_program(&source, &destination).unwrap_err();

        assert_eq!(err.kind(), std::io::ErrorKind::NotFound);
        assert_eq!(
            std::fs::read(&destination).unwrap(),
            b"old",
            "the old file was not put back"
        );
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
    fn the_defaults_are_the_per_user_windows_folders() {
        let local = default_local_app_data();
        assert_eq!(default_install_dir(), local.join("Programs").join("XELOXY"));
        assert_eq!(default_profile_dir(), local.join("XELOXY"));
    }

    /// The defaults never point at the legacy Python installation.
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

    /// An install never writes into the release tree.
    ///
    /// `E:\XELOXY-Rust` holds the release artifacts, the shared
    /// toolchains and the secrets. It is not an install location, and a
    /// person who installs the product must never find their program
    /// files or their conversations mixed in with the release evidence.
    #[test]
    fn the_defaults_never_point_at_the_release_tree() {
        for path in [default_install_dir(), default_profile_dir()] {
            let text = path.to_string_lossy().to_lowercase();
            assert!(
                !text.starts_with(r"e:\xeloxy-rust"),
                "the default points at the release tree: {text}"
            );
        }
    }

    /// The program folder and the profile folder are different folders.
    ///
    /// Uninstalling the program must never take the person's
    /// conversations with it.
    #[test]
    fn the_profile_is_not_inside_the_program_folder() {
        assert_ne!(default_install_dir(), default_profile_dir());
        assert!(!default_profile_dir().starts_with(default_install_dir()));
    }

    #[test]
    fn the_profile_sits_beside_the_program_and_the_cache_beside_the_profile() {
        // The profile is a sibling of the program, so the cache lands
        // beside the profile under its own name and the logs inside it.
        let profile = default_profile_dir();
        let paths = xeloxy_core::paths::XeloxyPaths::new(profile.clone());
        assert_eq!(
            paths.cache_dir(),
            profile
                .parent()
                .expect("the profile has a parent")
                .join("XELOXY-cache")
        );
        assert_eq!(paths.logs_dir(), profile.join("logs"));
    }
}
