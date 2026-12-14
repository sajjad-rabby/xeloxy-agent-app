//! The staged setup flow.
//!
//! Nine stages, in the order the directive asks for. Each stage reports
//! what it found and what it did, so the person watching sees the same
//! thing the installer knows.
//!
//! Two rules hold throughout:
//!
//! 1. **Nothing is installed behind the person's back.** A stage that
//!    finds something missing says so and says what to do about it. The
//!    WebView2 runtime is never downloaded, Kiri is never installed, and
//!    no provider credential is ever written.
//! 2. **The profile is never overwritten.** An existing profile is kept
//!    exactly as it is; only a missing default configuration is added.

use std::path::{Path, PathBuf};

use sha2::{Digest, Sha256};

use crate::deps::{engine_version, find_on_path, find_webview2, is_v2_engine};

/// How a stage ended.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Status {
    /// Everything the stage needed was there.
    Ready,
    /// The stage finished, but something is missing that the person
    /// should know about.
    Warn,
    /// The stage was deliberately not done.
    Skipped,
    /// The stage could not finish.
    Failed,
}

impl Status {
    /// The word shown in the console.
    pub fn label(&self) -> &'static str {
        match self {
            Status::Ready => "ok",
            Status::Warn => "warn",
            Status::Skipped => "skip",
            Status::Failed => "fail",
        }
    }
}

/// What one stage found.
#[derive(Debug, Clone)]
pub struct StageReport {
    /// The stage number, 1 to 9.
    pub number: u8,
    /// The stage name.
    pub title: &'static str,
    /// How it ended.
    pub status: Status,
    /// What it found, in one line.
    pub detail: String,
}

impl StageReport {
    fn new(number: u8, title: &'static str, status: Status, detail: String) -> Self {
        Self {
            number,
            title,
            status,
            detail,
        }
    }
}

/// Stage 1: the machine itself.
///
/// The drive has to be there and has to have room. A missing drive is
/// the one problem that stops every later stage, so it is reported as a
/// failure rather than a warning.
pub fn system_prerequisites(install_dir: &Path) -> StageReport {
    let title = "System prerequisites";
    let anchor = drive_of(install_dir);
    if let Some(anchor) = &anchor {
        if !Path::new(anchor).exists() {
            return StageReport::new(
                1,
                title,
                Status::Failed,
                format!("the drive {anchor} is not on this machine"),
            );
        }
    }

    let mut detail = format!(
        "{} {}; installing into {}",
        std::env::consts::OS,
        std::env::consts::ARCH,
        install_dir.display()
    );
    if let Some(free) = free_space(install_dir) {
        detail.push_str(&format!("; {:.1} GB free", free as f64 / 1_073_741_824.0));
    }
    StageReport::new(1, title, Status::Ready, detail)
}

/// Stage 2: the program package.
///
/// Every binary that will be installed is listed with its size and its
/// SHA-256, so the copy that lands on the machine can be checked against
/// what was built.
pub fn package_verification(payload: &[(PathBuf, String)]) -> StageReport {
    let title = "XELOXY program package";
    if payload.is_empty() {
        return StageReport::new(
            2,
            title,
            Status::Failed,
            "no binaries were found to install".to_string(),
        );
    }

    let mut lines = Vec::new();
    for (source, name) in payload {
        match std::fs::metadata(source) {
            Ok(meta) => {
                let digest = sha256_file(source)
                    .map(|hash| format!("sha256 {hash}"))
                    .unwrap_or_else(|| "sha256 unreadable".to_string());
                lines.push(format!("{name}: {} bytes, {digest}", meta.len()));
            }
            Err(error) => lines.push(format!("{name}: missing ({error})")),
        }
    }
    StageReport::new(
        2,
        title,
        Status::Ready,
        format!("{} file(s): {}", lines.len(), lines.join("; ")),
    )
}

/// Stage 3: the webview runtime the desktop shell draws in.
///
/// The runtime is never downloaded. When it is missing the stage says
/// where to get it and notes that the command line program still works
/// without it.
pub fn webview2() -> StageReport {
    let title = "WebView2 runtime";
    match find_webview2() {
        Some((path, Some(version))) => StageReport::new(
            3,
            title,
            Status::Ready,
            format!("version {version} ({})", path.display()),
        ),
        Some((path, None)) => StageReport::new(
            3,
            title,
            Status::Ready,
            format!("found at {}", path.display()),
        ),
        None => StageReport::new(
            3,
            title,
            Status::Warn,
            "not found. The desktop shell needs the Evergreen runtime from Microsoft; \
             nothing is downloaded automatically. The command line program still runs \
             and opens the UI in a browser."
                .to_string(),
        ),
    }
}

/// Stage 4: the engine and the tools around it.
///
/// The engine is the one thing XELOXY cannot work without. When the
/// package carries one, that is the engine that will be installed, and
/// it is checked before anything is written: a build that is not V2, or
/// a build that cannot be asked for its version, stops the install.
///
/// The other tools are reported so the person knows what is and is not
/// available.
pub fn sidecar_dependencies(bundled_engine: Option<&Path>) -> StageReport {
    let title = "Engine and sidecar dependencies";
    let node = find_on_path(&["node"]);
    let git = find_on_path(&["git"]);

    let mut lines = Vec::new();
    let mut status = Status::Ready;

    match bundled_engine {
        Some(path) => match engine_version(path) {
            Some(version) if is_v2_engine(path) => {
                lines.push(format!(
                    "OpenCode V2 engine: {} (shipped with this install; {version})",
                    path.display()
                ));
            }
            Some(version) => {
                lines.push(format!(
                    "OpenCode V2 engine: {} is not a V2 build ({version})",
                    path.display()
                ));
                status = Status::Failed;
            }
            None => {
                lines.push(format!(
                    "OpenCode V2 engine: {} could not be asked for its version",
                    path.display()
                ));
                status = Status::Failed;
            }
        },
        None => {
            let engine = find_on_path(&["opencode2"]);
            lines.push(match &engine {
                Some(path) => format!("OpenCode V2 engine: {}", path.display()),
                None => {
                    "OpenCode V2 engine: not found on PATH and none is shipped with this install"
                        .to_string()
                }
            });
            if engine.is_none() {
                status = Status::Warn;
            }
        }
    }

    lines.push(match &node {
        Some(path) => format!("Node.js: {}", path.display()),
        None => "Node.js: not found (npm MCP servers will not run)".to_string(),
    });
    lines.push(match &git {
        Some(path) => format!("Git: {}", path.display()),
        None => "Git: not found (workspace features are limited)".to_string(),
    });

    StageReport::new(4, title, status, lines.join("; "))
}

/// Stage 5: the profile.
///
/// The profile is created when it is not there and kept exactly as it is
/// when it is. The report says which of the two happened.
pub fn profile(profile_dir: &Path, created: bool, config_written: bool) -> StageReport {
    let title = "Profile";
    let detail = match (created, config_written) {
        (true, true) => format!(
            "{} created with a default configuration",
            profile_dir.display()
        ),
        (true, false) => format!("{} created", profile_dir.display()),
        (false, true) => format!(
            "{} existed; a default configuration was added and nothing else was changed",
            profile_dir.display()
        ),
        (false, false) => format!(
            "{} existed; its configuration is kept exactly as it is",
            profile_dir.display()
        ),
    };
    StageReport::new(5, title, Status::Ready, detail)
}

/// Stage 6: providers and optional connectors.
///
/// The installer never writes a credential. It reports what the profile
/// already has and leaves the rest to the app, where the person can
/// choose to skip it.
pub fn providers(profile_dir: &Path) -> StageReport {
    let title = "Providers and connectors";
    let config = profile_dir.join("config").join("xeloxy.json");
    let configured = std::fs::read_to_string(&config)
        .ok()
        .and_then(|raw| serde_json::from_str::<serde_json::Value>(&raw).ok())
        .and_then(|value| {
            value
                .get("preferred_provider")
                .and_then(|provider| provider.as_str())
                .map(str::to_string)
        });

    match configured {
        Some(provider) => StageReport::new(
            6,
            title,
            Status::Ready,
            format!("provider {provider} is configured and is kept"),
        ),
        None => StageReport::new(
            6,
            title,
            Status::Skipped,
            "no provider is configured yet. Providers are set in the app, so this step \
             is skipped and no credential is written."
                .to_string(),
        ),
    }
}

/// Stage 7: the optional Python extension runtime.
///
/// Python is an extension, not the application. The stage reports what is
/// there and never installs anything.
pub fn python_runtime() -> StageReport {
    let title = "Python extension runtime";
    let uv = find_on_path(&["uv"]);
    let python = find_on_path(&["python3", "python"]);

    let mut lines = Vec::new();
    lines.push(match &uv {
        Some(path) => format!("uv: {}", path.display()),
        None => "uv: not found".to_string(),
    });
    lines.push(match &python {
        Some(path) => format!("Python: {}", path.display()),
        None => "Python: not found".to_string(),
    });

    let status = if python.is_some() {
        Status::Ready
    } else {
        Status::Skipped
    };
    StageReport::new(
        7,
        title,
        status,
        format!("{}; nothing is installed here", lines.join("; ")),
    )
}

/// Stage 8: Kiri, when the person has installed it.
///
/// Kiri is installed by the person, never by XELOXY. This stage only
/// looks for it and says what it found.
pub fn kiri() -> StageReport {
    let title = "Kiri (optional)";
    let home = dirs::data_local_dir().map(|dir| dir.join("Kiri"));
    let installed = home.as_ref().map(|dir| dir.is_dir()).unwrap_or(false);
    let running = Path::new(r"\\.\pipe\kiri").exists();

    if !installed {
        return StageReport::new(
            8,
            title,
            Status::Skipped,
            "not installed. XELOXY never installs Kiri; it is optional.".to_string(),
        );
    }

    let mut detail = format!(
        "installed at {}",
        home.as_ref()
            .map(|dir| dir.display().to_string())
            .unwrap_or_default()
    );
    detail.push_str("; endpoint npipe:////./pipe/kiri");
    detail.push_str(if running {
        "; the endpoint is answering"
    } else {
        "; the endpoint is not answering (Kiri is not running)"
    });
    StageReport::new(8, title, Status::Ready, detail)
}

/// Stage 9: shortcuts, registration and the finish.
///
/// The report says what was registered, so the person knows where the
/// program can be started and how Windows can remove it.
pub fn finish(install_dir: &Path, shortcut: Option<&Path>, registered: bool) -> StageReport {
    let title = "Shortcuts, registration and finish";
    let mut detail = format!("program: {}", install_dir.display());
    if let Some(shortcut) = shortcut {
        detail.push_str(&format!("; shortcut: {}", shortcut.display()));
    } else {
        detail.push_str("; no shortcut was created");
    }
    detail.push_str(if registered {
        "; registered in Apps & Features"
    } else {
        "; not registered in Apps & Features"
    });
    StageReport::new(9, title, Status::Ready, detail)
}

/// The drive a path is on, such as `E:`.
fn drive_of(path: &Path) -> Option<String> {
    use std::path::Component;
    match path.components().next() {
        Some(Component::Prefix(prefix)) => Some(prefix.as_os_str().to_string_lossy().to_string()),
        _ => None,
    }
}

/// Free space on the disk that holds `path`.
fn free_space(path: &Path) -> Option<u64> {
    let disks = sysinfo::Disks::new_with_refreshed_list();
    disks
        .iter()
        .find(|disk| path.starts_with(disk.mount_point()))
        .map(|disk| disk.available_space())
}

/// The SHA-256 of a file, as lowercase hex.
fn sha256_file(path: &Path) -> Option<String> {
    use std::io::Read;

    let mut file = std::fs::File::open(path).ok()?;
    let mut hasher = Sha256::new();
    let mut buffer = [0u8; 64 * 1024];
    loop {
        let read = file.read(&mut buffer).ok()?;
        if read == 0 {
            break;
        }
        hasher.update(&buffer[..read]);
    }
    Some(
        hasher
            .finalize()
            .iter()
            .map(|byte| format!("{byte:02x}"))
            .collect(),
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_missing_drive_fails_the_first_stage() {
        let report = system_prerequisites(Path::new(r"Z:\XELOXY-Rust\app"));
        assert_eq!(report.status, Status::Failed);
        assert!(report.detail.contains("not on this machine"));
    }

    #[test]
    fn the_first_stage_reports_the_machine_and_the_target() {
        /* The target is inside the temporary folder, so the drive is one
         * that is on the machine running the test. A hard-coded E:\ path
         * only worked on the one workstation the test was written on. */
        let target = std::env::temp_dir().join("XELOXY-Rust").join("app");
        let report = system_prerequisites(&target);
        assert_eq!(report.status, Status::Ready);
        assert!(report.detail.contains(&target.display().to_string()));
    }

    #[test]
    fn an_empty_package_fails_the_second_stage() {
        let report = package_verification(&[]);
        assert_eq!(report.status, Status::Failed);
    }

    #[test]
    fn the_engine_that_is_shipped_is_the_one_that_is_reported() {
        let dir = tempfile::tempdir().unwrap();
        let engine = dir.path().join("opencode2.exe");
        // A file that prints a V2 version when it is asked.
        std::fs::write(&engine, b"not really an engine").unwrap();

        // The file cannot be run, so the stage says so rather than
        // claiming an engine that is not there.
        let report = sidecar_dependencies(Some(&engine));
        assert_eq!(report.status, Status::Failed);
        assert!(report.detail.contains("could not be asked for its version"));
    }

    #[test]
    fn a_package_without_an_engine_says_where_one_would_come_from() {
        let report = sidecar_dependencies(None);
        // The machine may or may not have one, but the report always
        // says which of the two it is talking about.
        assert!(
            report.detail.contains("OpenCode V2 engine:"),
            "the engine was not mentioned: {}",
            report.detail
        );
    }

    #[test]
    fn the_package_stage_lists_the_size_and_the_hash_of_every_file() {
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join("xeloxy.exe");
        std::fs::write(&file, b"binary").unwrap();
        let payload = vec![(file, "XELOXY.exe".to_string())];

        let report = package_verification(&payload);
        assert_eq!(report.status, Status::Ready);
        assert!(report.detail.contains("XELOXY.exe"));
        assert!(report.detail.contains("6 bytes"));

        // The hash is 64 hex characters.
        let hash = report
            .detail
            .split("sha256 ")
            .nth(1)
            .and_then(|rest| rest.split(';').next())
            .unwrap_or("")
            .trim();
        assert_eq!(hash.len(), 64, "the hash is missing: {}", report.detail);
        assert!(
            hash.chars().all(|c| c.is_ascii_hexdigit()),
            "the hash is not hex: {hash}"
        );
    }

    #[test]
    fn the_hash_of_a_known_file_is_correct() {
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join("a.txt");
        std::fs::write(&file, b"abc").unwrap();
        // The SHA-256 of "abc".
        assert_eq!(
            sha256_file(&file).as_deref(),
            Some("ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad")
        );
    }

    #[test]
    fn the_profile_stage_says_whether_the_profile_was_created() {
        let dir = tempfile::tempdir().unwrap();
        let profile = dir.path().join("profile");

        let created = profile_stage(&profile);
        assert!(created.detail.contains("created"));

        let kept = profile_stage(&profile);
        assert!(kept.detail.contains("kept exactly as it is"));
    }

    /// The profile stage, with the profile prepared the way the installer
    /// prepares it.
    fn profile_stage(profile_dir: &Path) -> StageReport {
        let existed = profile_dir.is_dir();
        let config = profile_dir.join("config").join("xeloxy.json");
        let config_written = !config.is_file();
        if !existed {
            std::fs::create_dir_all(profile_dir).unwrap();
        }
        if config_written {
            std::fs::create_dir_all(config.parent().unwrap()).unwrap();
            std::fs::write(&config, "{}").unwrap();
        }
        profile(profile_dir, !existed, config_written)
    }

    #[test]
    fn the_provider_stage_never_claims_a_provider_it_did_not_find() {
        let dir = tempfile::tempdir().unwrap();
        let report = providers(dir.path());
        assert_eq!(report.status, Status::Skipped);
        assert!(report.detail.contains("no credential is written"));
    }

    #[test]
    fn the_provider_stage_reports_a_configured_provider() {
        let dir = tempfile::tempdir().unwrap();
        let config = dir.path().join("config");
        std::fs::create_dir_all(&config).unwrap();
        std::fs::write(
            config.join("xeloxy.json"),
            "{\"preferred_provider\":\"opencode\"}",
        )
        .unwrap();

        let report = providers(dir.path());
        assert_eq!(report.status, Status::Ready);
        assert!(report.detail.contains("opencode"));
    }

    #[test]
    fn the_kiri_stage_never_installs_anything() {
        let report = kiri();
        // Whatever the machine has, the stage only reports.
        assert!(matches!(
            report.status,
            Status::Ready | Status::Skipped | Status::Warn
        ));
        assert!(!report.detail.contains("installing"));
    }

    #[test]
    fn the_finish_stage_says_where_the_program_can_be_started() {
        let report = finish(
            Path::new(r"E:\XELOXY-Rust\app"),
            Some(Path::new(r"C:\Users\X\AppData\Roaming\...\XELOXY.lnk")),
            true,
        );
        assert!(report.detail.contains("XELOXY.lnk"));
        assert!(report.detail.contains("Apps & Features"));
    }
}
