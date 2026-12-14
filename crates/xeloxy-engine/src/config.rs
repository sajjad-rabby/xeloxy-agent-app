//! Engine configuration and binary discovery.

use std::path::{Path, PathBuf};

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
    /// The sidecar reads `$XDG_CONFIG_HOME/opencode/opencode.json`, and
    /// XELOXY writes that file, so the sidecar runs under XELOXY's rules
    /// and does not inherit another application's configuration. The same
    /// path is also exported as `OPENCODE_CONFIG` for any build that reads
    /// it, so the two can never disagree.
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
    /// The sidecar's own cache directory (`XDG_CACHE_HOME`).
    ///
    /// The cache holds downloaded models and compiled artefacts. Left alone,
    /// the sidecar writes them into the person's own cache directory, where
    /// another application may also be writing them.
    pub cache_home: Option<PathBuf>,
    /// The sidecar's own state directory (`XDG_STATE_HOME`).
    ///
    /// The state holds the things the engine remembers between runs. It is
    /// given its own directory under the XELOXY profile, so the engine's
    /// memory belongs to the profile and not to the machine.
    pub state_home: Option<PathBuf>,
    /// The home directory the sidecar is given (`HOME` and `USERPROFILE`).
    ///
    /// Some paths are not XDG-scoped and are resolved from the home
    /// directory instead: the `~/.agents/skills` directory that the other
    /// agent tools share, for one. The sidecar was watching the person's
    /// own skills directory and loading those skills into XELOXY's agent.
    /// Giving it a home of its own, inside the profile, keeps the agent's
    /// skills the ones XELOXY ships.
    pub home_dir: Option<PathBuf>,
    /// Environment variables the sidecar is given, e.g. the provider keys.
    ///
    /// The keys are handed to the child process and are never written to a
    /// file: the configuration names the variable, not the secret.
    pub provider_env: Vec<(String, String)>,
    /// Non-credential runtime values the sidecar is given.
    ///
    /// These are kept separate from provider credentials so the provider
    /// surface cannot read or rewrite them. Their values are still
    /// redacted from the child's output because a runtime value can itself
    /// be a bearer credential.
    pub runtime_env: Vec<(String, String)>,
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
            cache_home: None,
            state_home: None,
            home_dir: None,
            provider_env: Vec::new(),
            runtime_env: Vec::new(),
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
    /// Resolve the OpenCode **V2** binary.
    ///
    /// XELOXY runs the V2 engine only. The V1 build is not accepted: its
    /// server API is a different contract, and the sidecar would start and
    /// then fail every call XELOXY makes.
    ///
    /// The search order is: an explicit path, then `XELOXY_OPENCODE_BIN`,
    /// then **the engine the installer shipped beside the program**, then
    /// `opencode2` on `PATH`, then a V2 sidecar a desktop application
    /// installed under its own program folder, then the V2 build such an
    /// application installed as an npm package.
    ///
    /// The last two are found by shape rather than by the name of any one
    /// application, so this source carries no other product's install
    /// layout. `XELOXY_OPENCODE_BIN` is the override for anything they do
    /// not cover.
    ///
    /// The engine beside the program comes before `PATH` on purpose. An
    /// installed copy carries the build it was tested with, and a program
    /// on the machine's `PATH` is somebody else's choice: it may be a
    /// different version, a different build, or a file that is not an
    /// engine at all. The owned build wins.
    ///
    /// On Windows a package manager also drops an extensionless shell
    /// script next to the real executable. That file cannot be run by the
    /// operating system, so it is never accepted as the engine binary.
    pub fn resolve_binary(&self) -> Option<String> {
        let env_binary = std::env::var("XELOXY_OPENCODE_BIN").ok();
        self.resolve_binary_with(program_dir().as_deref(), env_binary.as_deref())
    }

    /// Resolve the engine binary, given the folder the program runs from.
    ///
    /// The folder is a parameter so the order can be tested without
    /// changing the machine's `PATH`.
    pub fn resolve_binary_from(&self, program_dir: Option<&std::path::Path>) -> Option<String> {
        self.resolve_binary_with(program_dir, None)
    }

    /// Resolve the engine binary from the three named sources.
    fn resolve_binary_with(
        &self,
        program_dir: Option<&std::path::Path>,
        env_binary: Option<&str>,
    ) -> Option<String> {
        if let Some(binary) = &self.binary {
            if !binary.is_empty() {
                return Some(binary.clone());
            }
        }
        if let Some(explicit) = env_binary {
            if !explicit.trim().is_empty() {
                return Some(explicit.trim().to_string());
            }
        }
        if let Some(bundled) = program_dir.and_then(bundled_engine_path_in) {
            return Some(bundled.to_string_lossy().to_string());
        }
        if let Some(found) = find_on_path("opencode2.exe") {
            return Some(found);
        }
        if cfg!(windows) {
            // A `.cmd` launcher is run through the command interpreter, so
            // it is only accepted when no real executable is available.
            if let Some(found) = find_on_path("opencode2.cmd") {
                return Some(found);
            }
        } else if let Some(found) = find_on_path("opencode2") {
            return Some(found);
        }
        // A desktop application on the same machine may own the V2 build:
        // either as a sidecar under its own program folder, or as an npm
        // package under its own data folder. Both are found by shape rather
        // than by the name of any one application, so this source carries no
        // other product's install layout.
        let local_app_data = std::env::var_os("LOCALAPPDATA")
            .map(PathBuf::from)
            .filter(|path| !path.as_os_str().is_empty());
        if let Some(local_app_data) = local_app_data.as_deref() {
            if let Some(sidecar) = sidecar_engine_path_in(local_app_data) {
                return Some(sidecar.to_string_lossy().to_string());
            }
            // The application may also publish the V2 build it runs itself.
            // It is the last resort, so a machine with its own OpenCode
            // installation keeps using that one.
            if let Some(published) = published_engine_path_in(local_app_data) {
                return Some(published.to_string_lossy().to_string());
            }
        }
        None
    }

    /// Base URL of the supervised server.
    pub fn base_url(&self) -> String {
        format!("http://{}:{}", self.hostname, self.port)
    }
}

/// The folder the running program lives in.
pub fn program_dir() -> Option<PathBuf> {
    std::env::current_exe()
        .ok()
        .and_then(|exe| exe.parent().map(Path::to_path_buf))
}

/// The name of the engine executable on this platform.
pub fn engine_file_name() -> &'static str {
    if cfg!(windows) {
        "opencode2.exe"
    } else {
        "opencode2"
    }
}

/// The engine the installer shipped, in a given program folder.
///
/// The installer places the engine in an `engine` folder beside the
/// program, so the program and the engine it was tested with travel
/// together.
pub fn bundled_engine_path_in(program_dir: &std::path::Path) -> Option<PathBuf> {
    let candidate = program_dir.join("engine").join(engine_file_name());
    candidate.is_file().then_some(candidate)
}

/// The engine the installer shipped, beside the running program.
pub fn bundled_engine_path() -> Option<PathBuf> {
    bundled_engine_path_in(&program_dir()?)
}

/// The major version a binary reports, e.g. `2` for `opencode v2.0.26`.
///
/// The build prints `opencode v2.0.26`; older builds print a bare number
/// such as `1.18.30`. Both are read the same way.
pub fn major_version(reported: &str) -> Option<u32> {
    let trimmed = reported.trim();
    let digits: String = trimmed
        .chars()
        .skip_while(|c| !c.is_ascii_digit())
        .take_while(|c| c.is_ascii_digit() || *c == '.')
        .collect();
    digits.split('.').next()?.parse::<u32>().ok()
}

/// Whether a binary is the V2 engine.
///
/// The engine is asked for its version and the major number is read from
/// the answer. A binary that cannot be asked is not accepted: starting it
/// and discovering the mismatch later would leave a broken sidecar running.
pub fn is_v2_engine(binary: &str) -> bool {
    let Ok(output) = std::process::Command::new(binary).arg("--version").output() else {
        return false;
    };
    let reported = format!(
        "{}{}",
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr)
    );
    major_version(&reported).is_some_and(|major| major >= 2)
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

/// The V2 engine a desktop application installed as its own sidecar.
///
/// Some desktop applications install the engine under their own program
/// folder:
///
/// ```text
/// <local application data>\Programs\<application>\resources\sidecars\opencode2.exe
/// ```
///
/// Every application folder under `Programs` is checked, so the engine is
/// found by its shape and not by the name of any one application. The
/// candidates are sorted, so the same machine always resolves to the same
/// engine.
pub fn sidecar_engine_path_in(local_app_data: &Path) -> Option<PathBuf> {
    let mut candidates: Vec<PathBuf> = Vec::new();
    let Ok(entries) = std::fs::read_dir(local_app_data.join("Programs")) else {
        return None;
    };
    for entry in entries.flatten() {
        let application = entry.path();
        if !application.is_dir() {
            continue;
        }
        let candidate = application
            .join("resources")
            .join("sidecars")
            .join(engine_file_name());
        if candidate.is_file() {
            candidates.push(candidate);
        }
    }
    candidates.sort();
    candidates.into_iter().next()
}

/// The V2 engine a desktop application installed as an npm dependency.
///
/// Some desktop applications ship the engine as an npm package under their
/// own data folder:
///
/// ```text
/// <local application data>\<application>\node_modules\@opencode-ai\<package>\bin\opencode2.exe
/// ```
///
/// The application folder is not named in the source: every folder under the
/// local application data directory is checked, and the engine is found by
/// the package it belongs to. The candidates are sorted, so the same machine
/// always resolves to the same engine.
pub fn published_engine_path_in(local_app_data: &Path) -> Option<PathBuf> {
    let mut candidates: Vec<PathBuf> = Vec::new();
    let Ok(entries) = std::fs::read_dir(local_app_data) else {
        return None;
    };
    for entry in entries.flatten() {
        let application = entry.path();
        if !application.is_dir() {
            continue;
        }
        let packages = application.join("node_modules").join("@opencode-ai");
        let Ok(package_entries) = std::fs::read_dir(&packages) else {
            continue;
        };
        for package in package_entries.flatten() {
            let package = package.path();
            if !package.is_dir() {
                continue;
            }
            let is_the_engine_package = package
                .file_name()
                .and_then(|name| name.to_str())
                .is_some_and(|name| name.starts_with("cli-"));
            if !is_the_engine_package {
                continue;
            }
            let candidate = package.join("bin").join(engine_file_name());
            if candidate.is_file() {
                candidates.push(candidate);
            }
        }
    }
    candidates.sort();
    candidates.into_iter().next()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_major_version_is_read_from_what_the_build_prints() {
        assert_eq!(major_version("opencode v2.0.26"), Some(2));
        assert_eq!(major_version("2.0.26"), Some(2));
        assert_eq!(major_version("1.18.30"), Some(1));
        assert_eq!(major_version("opencode v10.1.0"), Some(10));
    }

    #[test]
    fn a_build_that_says_nothing_has_no_version() {
        assert_eq!(major_version(""), None);
        assert_eq!(major_version("unknown"), None);
    }

    #[test]
    fn a_binary_that_cannot_be_asked_is_not_the_v2_engine() {
        assert!(!is_v2_engine("this-binary-does-not-exist"));
    }

    #[test]
    fn the_engine_is_resolved_to_the_v2_build() {
        let config = EngineConfig {
            binary: Some("C:/somewhere/opencode2.exe".into()),
            ..Default::default()
        };
        assert_eq!(
            config.resolve_binary().as_deref(),
            Some("C:/somewhere/opencode2.exe")
        );
    }

    #[test]
    fn the_engine_beside_the_program_is_found_before_the_path() {
        // The installer puts the engine it shipped in an `engine` folder
        // beside the program. That build is the one the program was tested
        // with, so it wins over anything the machine happens to have on
        // its path.
        let dir = tempfile::tempdir().unwrap();
        let engine_dir = dir.path().join("engine");
        std::fs::create_dir_all(&engine_dir).unwrap();
        let engine = engine_dir.join(engine_file_name());
        std::fs::write(&engine, b"engine").unwrap();

        let config = EngineConfig::default();
        assert_eq!(
            config.resolve_binary_from(Some(dir.path())).as_deref(),
            Some(engine.to_string_lossy().as_ref())
        );
    }

    #[test]
    fn a_program_folder_without_an_engine_does_not_invent_one() {
        let dir = tempfile::tempdir().unwrap();
        let config = EngineConfig::default();
        // The folder holds no engine, so the bundled path is not offered.
        assert!(bundled_engine_path_in(dir.path()).is_none());
        // The rest of the search may still find something on the machine,
        // but the bundled path is never invented.
        let found = config.resolve_binary_from(Some(dir.path()));
        if let Some(found) = found {
            assert!(!found.starts_with(&dir.path().to_string_lossy().to_string()));
        }
    }

    #[test]
    fn an_explicit_path_still_wins_over_the_bundled_engine() {
        let dir = tempfile::tempdir().unwrap();
        let engine_dir = dir.path().join("engine");
        std::fs::create_dir_all(&engine_dir).unwrap();
        std::fs::write(engine_dir.join(engine_file_name()), b"engine").unwrap();

        let config = EngineConfig {
            binary: Some("C:/chosen/opencode2.exe".into()),
            ..Default::default()
        };
        assert_eq!(
            config.resolve_binary_from(Some(dir.path())).as_deref(),
            Some("C:/chosen/opencode2.exe")
        );
    }

    #[test]
    fn the_environment_override_still_wins_over_the_bundled_engine() {
        let dir = tempfile::tempdir().unwrap();
        let engine_dir = dir.path().join("engine");
        std::fs::create_dir_all(&engine_dir).unwrap();
        std::fs::write(engine_dir.join(engine_file_name()), b"engine").unwrap();

        let config = EngineConfig::default();
        assert_eq!(
            config
                .resolve_binary_with(Some(dir.path()), Some("C:/env/opencode2.exe"))
                .as_deref(),
            Some("C:/env/opencode2.exe")
        );
    }

    #[test]
    fn a_sidecar_under_any_program_folder_is_found() {
        // The application that owns the sidecar is not named in the source.
        // The engine is found by the shape of its folder.
        let root = tempfile::tempdir().unwrap();
        let sidecar = root
            .path()
            .join("Programs")
            .join("some-desktop-application")
            .join("resources")
            .join("sidecars");
        std::fs::create_dir_all(&sidecar).unwrap();
        let engine = sidecar.join(engine_file_name());
        std::fs::write(&engine, b"engine").unwrap();

        assert_eq!(
            sidecar_engine_path_in(root.path()).as_deref(),
            Some(engine.as_path())
        );
    }

    #[test]
    fn a_machine_without_a_sidecar_has_none() {
        let root = tempfile::tempdir().unwrap();
        assert_eq!(sidecar_engine_path_in(root.path()), None);
    }

    #[test]
    fn an_engine_installed_as_an_npm_package_is_found() {
        // The application folder that holds the package is not named in the
        // source either: the engine is found by the package it belongs to.
        let root = tempfile::tempdir().unwrap();
        let package = root
            .path()
            .join("some-desktop-application")
            .join("node_modules")
            .join("@opencode-ai")
            .join("cli-windows-x64-baseline")
            .join("bin");
        std::fs::create_dir_all(&package).unwrap();
        let engine = package.join(engine_file_name());
        std::fs::write(&engine, b"engine").unwrap();

        assert_eq!(
            published_engine_path_in(root.path()).as_deref(),
            Some(engine.as_path())
        );
    }

    #[test]
    fn a_package_that_is_not_the_engine_is_not_offered() {
        let root = tempfile::tempdir().unwrap();
        let package = root
            .path()
            .join("some-desktop-application")
            .join("node_modules")
            .join("@opencode-ai")
            .join("some-other-package")
            .join("bin");
        std::fs::create_dir_all(&package).unwrap();
        std::fs::write(package.join(engine_file_name()), b"engine").unwrap();

        assert_eq!(published_engine_path_in(root.path()), None);
    }

    #[test]
    fn a_machine_without_an_installed_package_has_none() {
        let root = tempfile::tempdir().unwrap();
        assert_eq!(published_engine_path_in(root.path()), None);
    }
}
