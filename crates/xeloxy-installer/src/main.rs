//! The XELOXY installer.
//!
//! A dependency-aware installer: it checks what the machine has, says
//! plainly what is missing, and then installs the program without
//! touching the person's profile.
//!
//! ```text
//! xeloxy-installer check                 what is on the machine
//! xeloxy-installer install               install or upgrade
//! xeloxy-installer uninstall             remove the program
//! xeloxy-installer paths                 where everything lives
//! ```

mod deps;
mod install;
mod stages;
mod windows;

#[cfg(windows)]
mod gui;

use std::path::{Path, PathBuf};

use clap::{Parser, Subcommand};

use deps::{check_all, missing_required};
use install::{default_install_dir, default_profile_dir, MANIFEST_NAME};
use stages::{StageReport, Status};

#[derive(Debug, Parser)]
#[command(
    name = "xeloxy-installer",
    version,
    about = "Install XELOXY on this machine"
)]
struct Cli {
    #[command(subcommand)]
    command: Option<Command>,
}

#[derive(Debug, Subcommand)]
enum Command {
    /// Report what XELOXY needs and whether it is there.
    Check,
    /// Install or upgrade XELOXY.
    Install {
        /// Where the program files go.
        #[arg(long)]
        target: Option<PathBuf>,
        /// Where the profile goes.
        #[arg(long)]
        profile: Option<PathBuf>,
        /// The folder holding the built binaries.
        #[arg(long)]
        payload: Option<PathBuf>,
        /// Do not create shortcuts or register the program.
        #[arg(long)]
        no_register: bool,
    },
    /// Remove XELOXY. The profile is kept unless asked otherwise.
    Uninstall {
        /// Where the program files are.
        #[arg(long)]
        target: Option<PathBuf>,
        /// Also remove the profile.
        #[arg(long)]
        remove_profile: bool,
    },
    /// Show where XELOXY keeps its files.
    Paths,
    /// Remove a file that was left behind while the installer was running.
    ///
    /// The installer cannot delete its own file while it is running, so it
    /// leaves this step to a second copy of itself, which waits for the
    /// first to go.
    #[command(name = "cleanup", hide = true)]
    Cleanup {
        /// The file to remove.
        #[arg(long)]
        remove: PathBuf,
        /// Remove this copy of the installer as well.
        #[arg(long)]
        remove_self: bool,
        /// A folder to remove when it is empty.
        #[arg(long)]
        remove_dir: Option<PathBuf>,
    },
}

fn main() -> anyhow::Result<()> {
    let cli = Cli::parse();
    let Some(command) = cli.command else {
        // No command means the person double-clicked the file. The
        // window is the right thing to show then.
        #[cfg(windows)]
        {
            return gui::run();
        }
        #[cfg(not(windows))]
        {
            println!("The installer window is only available on Windows.");
            println!("Run `xeloxy-installer --help` for the command line.");
            return Ok(());
        }
    };
    match command {
        Command::Check => check(),
        Command::Install {
            target,
            profile,
            payload,
            no_register,
        } => install(target, profile, payload, no_register),
        Command::Uninstall {
            target,
            remove_profile,
        } => uninstall(target, remove_profile),
        Command::Paths => paths(),
        Command::Cleanup {
            remove,
            remove_self,
            remove_dir,
        } => cleanup(remove, remove_self, remove_dir),
    }
}

/// Remove a file that was left behind while the installer was running.
///
/// The file is locked while the installer that left it behind is running.
/// Trying again and again is enough: the lock goes when that process goes.
fn cleanup(remove: PathBuf, remove_self: bool, remove_dir: Option<PathBuf>) -> anyhow::Result<()> {
    let mut removed = false;
    for _ in 0..600 {
        match std::fs::remove_file(&remove) {
            Ok(()) => {
                removed = true;
                break;
            }
            Err(err) if err.kind() == std::io::ErrorKind::PermissionDenied => {
                std::thread::sleep(std::time::Duration::from_millis(200));
            }
            Err(err) => return Err(err.into()),
        }
    }
    if !removed {
        return Err(anyhow::anyhow!(
            "the file {} was still locked after two minutes",
            remove.display()
        ));
    }
    if let Some(dir) = remove_dir {
        // The folder only goes when it is empty, so nothing else is lost.
        // It may still be emptying when the helper gets here, so the
        // attempt is made again for a short while.
        for _ in 0..50 {
            match std::fs::remove_dir(&dir) {
                Ok(()) => break,
                Err(err) if err.kind() == std::io::ErrorKind::NotFound => break,
                Err(_) => std::thread::sleep(std::time::Duration::from_millis(100)),
            }
        }
    }
    if remove_self {
        remove_itself(&std::env::current_exe()?);
    }
    Ok(())
}

/// Remove this copy of the installer once it has stopped running.
///
/// A running program cannot delete itself, so the work is handed to the
/// command processor, which waits a moment and then removes the file.
fn remove_itself(path: &Path) {
    let comspec = std::env::var("COMSPEC").unwrap_or_else(|_| "cmd.exe".to_string());
    let mut command = std::process::Command::new(comspec);
    let line = format!(
        "/C ping 127.0.0.1 -n 3 >NUL & del /F /Q \"{}\"",
        path.display()
    );
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        // The command is given as it is. The command processor has its own
        // rules for quotes, and the path may hold spaces.
        command.raw_arg(line);
        // The helper is not a window the person should see.
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        command.creation_flags(CREATE_NO_WINDOW);
    }
    #[cfg(not(windows))]
    {
        command.arg(line);
    }
    let _ = command.spawn();
}

/// Report the dependencies.
fn check() -> anyhow::Result<()> {
    let checks = check_all();
    println!("=== XELOXY dependency check ===");
    for dependency in &checks {
        let mark = if dependency.is_present() {
            "ok  "
        } else {
            "MISS"
        };
        let needed = if dependency.required {
            "required"
        } else {
            "optional"
        };
        println!("[{mark}] {needed:8} {}", dependency.summary());
        if !dependency.is_present() {
            println!("         needed for: {}", dependency.purpose);
        }
    }

    let missing = missing_required(&checks);
    if missing.is_empty() {
        println!("\nEverything XELOXY requires is present.");
        Ok(())
    } else {
        println!(
            "\n{} required dependency/dependencies are missing: {}",
            missing.len(),
            missing
                .iter()
                .map(|dependency| dependency.name)
                .collect::<Vec<_>>()
                .join(", ")
        );
        // The exit code says the machine is not ready, so a script can
        // act on it without reading the output.
        std::process::exit(2);
    }
}

/// Install or upgrade.
///
/// The nine stages run in order and each one says what it found, so the
/// person watching sees the same thing the installer knows.
fn install(
    target: Option<PathBuf>,
    profile: Option<PathBuf>,
    payload: Option<PathBuf>,
    no_register: bool,
) -> anyhow::Result<()> {
    let install_dir = target.unwrap_or_else(default_install_dir);
    let profile_dir = profile.unwrap_or_else(default_profile_dir);
    let payload_dir = payload.unwrap_or_else(default_payload_dir);

    let outcome = run_install(
        install_dir,
        profile_dir,
        payload_dir,
        no_register,
        &mut |line| println!("{line}"),
    )?;

    println!("\nDone. Start XELOXY with:");
    println!(
        "  {}",
        outcome.install_dir.join("xeloxy-desktop.exe").display()
    );
    Ok(())
}

/// What an install did.
pub struct InstallOutcome {
    /// Where the program files went.
    pub install_dir: PathBuf,
    /// Where the profile lives.
    pub profile_dir: PathBuf,
    /// How many files were written.
    pub files: usize,
    /// Whether an earlier installation was replaced.
    pub upgraded: bool,
    /// Whether the program was added to Apps & Features.
    pub registered: bool,
}

/// The install itself.
///
/// The command line and the window run the same code, so what a person
/// sees in the window is what a script gets on the console. Every line
/// the installer produces is handed to `log` as it happens.
pub fn run_install(
    install_dir: PathBuf,
    profile_dir: PathBuf,
    payload_dir: PathBuf,
    no_register: bool,
    log: &mut dyn FnMut(&str),
) -> anyhow::Result<InstallOutcome> {
    log("=== XELOXY install ===");
    log(&format!("program:  {}", install_dir.display()));
    log(&format!("profile:  {}", profile_dir.display()));

    let files = collect_payload(&payload_dir)?;
    if files.is_empty() {
        anyhow::bail!(
            "no binaries were found in {}. Build them first with `cargo build --release`.",
            payload_dir.display()
        );
    }

    // The engine the installer ships is placed in an `engine` folder
    // beside the program, and the profile is told where it is. The
    // program then runs the build it was tested with rather than
    // whatever the machine happens to have on its path.
    let engine_binary = installed_engine_path(&install_dir, &files);
    // The engine is checked where it is now, before it is copied. The
    // copy has not happened yet at this point.
    let engine_source = payload_engine_source(&files);

    // Stage 1: the machine.
    let mut reports = vec![stages::system_prerequisites(&install_dir)];
    print_stage(&reports[0], log);
    if reports[0].status == Status::Failed {
        anyhow::bail!("the machine is not ready for this install");
    }

    // Stage 2: the package that will be installed.
    reports.push(package_verification(&files));
    print_stage(&reports[1], log);
    if reports[1].status == Status::Failed {
        anyhow::bail!("the program package could not be verified");
    }

    // Stage 3: the webview runtime.
    reports.push(stages::webview2());
    print_stage(&reports[2], log);

    // Stage 4: the engine and the tools around it. When the package
    // carries an engine, that is the engine that will be installed, and
    // it has to be a V2 build. A package with the wrong engine in it is
    // not installed at all.
    reports.push(stages::sidecar_dependencies(engine_source.as_deref()));
    print_stage(&reports[3], log);
    if reports[3].status == Status::Failed {
        anyhow::bail!("the engine in this package is not an OpenCode V2 build");
    }

    // Stage 5: the profile. It is prepared here, before the provider
    // stage reads it, and an existing profile is left exactly as it is.
    let profile_report = install::prepare_profile(&profile_dir, engine_binary.as_deref())?;
    reports.push(stages::profile(
        &profile_report.profile_dir,
        profile_report.created,
        profile_report.config_written,
    ));
    print_stage(&reports[4], log);

    // Stage 6: providers and connectors.
    reports.push(stages::providers(&profile_dir));
    print_stage(&reports[5], log);

    // Stage 7: the optional Python extension runtime.
    reports.push(stages::python_runtime());
    print_stage(&reports[6], log);

    // Stage 8: Kiri, when the person has installed it.
    reports.push(stages::kiri());
    print_stage(&reports[7], log);

    // The program files go in, then the shortcuts and the registration.
    let report = install::install(&files, &install_dir, &profile_dir, xeloxy_core::VERSION)?;
    log(&format!(
        "\n{} {} files into {}",
        if report.upgraded {
            "Upgraded"
        } else {
            "Installed"
        },
        report.files.len(),
        report.install_dir.display()
    ));

    // Stage 9: shortcuts, registration and the finish.
    let (shortcut, registered) = if no_register {
        (None, false)
    } else {
        register(&install_dir, &report.profile_dir, log)
    };
    reports.push(stages::finish(
        &install_dir,
        shortcut.as_deref(),
        registered,
    ));
    print_stage(&reports[8], log);

    Ok(InstallOutcome {
        install_dir: report.install_dir,
        profile_dir: report.profile_dir,
        files: report.files.len(),
        upgraded: report.upgraded,
        registered,
    })
}

/// Print one stage.
fn print_stage(report: &StageReport, log: &mut dyn FnMut(&str)) {
    log(&format!(
        "[{}] stage {}/9  {}\n         {}",
        report.status.label(),
        report.number,
        report.title,
        report.detail
    ));
}

/// Register the program with Windows.
///
/// Returns the shortcut that was created and whether the uninstall entry
/// was written, so the last stage can say what was registered.
fn register(
    install_dir: &Path,
    profile_dir: &Path,
    log: &mut dyn FnMut(&str),
) -> (Option<PathBuf>, bool) {
    // The Start Menu entry opens the desktop shell, which is what a
    // person clicking it expects. The command line program is still
    // installed beside it.
    let program = install_dir.join("xeloxy-desktop.exe");
    let program = if program.is_file() {
        program
    } else {
        install_dir.join("xeloxy.exe")
    };
    let uninstaller = install_dir.join("xeloxy-installer.exe");
    let mut shortcuts = Vec::new();

    if let Some(shortcut) = windows::start_menu_shortcut() {
        match windows::create_shortcut(
            &shortcut,
            &program,
            "",
            install_dir,
            "XELOXY — Dream. Plan. Execute.",
        ) {
            Ok(()) => {
                log(&format!("shortcut:  {}", shortcut.display()));
                shortcuts.push(shortcut);
            }
            Err(error) => log(&format!("shortcut:  not created ({error})")),
        }
    }

    let registered =
        match windows::register_uninstall(install_dir, xeloxy_core::VERSION, &uninstaller) {
            Ok(()) => {
                log("register:  added to Apps & Features");
                true
            }
            Err(error) => {
                log(&format!("register:  not registered ({error})"));
                false
            }
        };

    // The shortcuts are recorded so an uninstall removes them too.
    if let Err(error) = install::record_shortcuts(install_dir, &shortcuts) {
        log(&format!("manifest: not updated ({error})"));
    }

    // The profile is recorded so the uninstaller knows where it is.
    let _ = profile_dir;

    (shortcuts.into_iter().next(), registered)
}

/// Remove the program.
///
/// The four kinds of thing are reported separately, because they are not
/// the same kind of thing: the program files, the person's own data, the
/// logs and cache, and the runtimes that live outside XELOXY entirely.
fn uninstall(target: Option<PathBuf>, remove_profile: bool) -> anyhow::Result<()> {
    let install_dir = target.unwrap_or_else(default_install_dir);
    println!("=== XELOXY uninstall ===");
    println!("program:  {}", install_dir.display());

    let report = install::uninstall(&install_dir, remove_profile)?;

    println!("\nprogram files:");
    if report.removed.is_empty() && report.deferred.is_empty() {
        println!("  (nothing was there)");
    }
    for path in &report.removed {
        println!("  removed  {}", path.display());
    }
    for path in &report.deferred {
        println!("  removing {} when this window closes", path.display());
    }

    println!("\nprofile and user data:");
    match (&report.profile_dir, report.profile_removed) {
        (Some(profile), true) => println!("  removed  {}", profile.display()),
        (Some(profile), false) => println!(
            "  kept     {} (pass --remove-profile to remove it)",
            profile.display()
        ),
        (None, _) => println!("  (the manifest did not name a profile)"),
    }

    println!("\nlogs and cache:");
    println!("  kept     they live inside the profile and beside it");

    println!("\nexternal runtimes:");
    println!("  kept     OpenCode, Python, Node and Kiri are never touched");

    windows::unregister_uninstall()?;
    if let Some(shortcut) = windows::start_menu_shortcut() {
        windows::remove_shortcut(&shortcut);
    }
    if let Some(shortcut) = windows::desktop_shortcut() {
        windows::remove_shortcut(&shortcut);
    }

    println!("\nDone.");
    Ok(())
}

/// Show where things live.
fn paths() -> anyhow::Result<()> {
    println!("=== XELOXY paths ===");
    println!("program:  {}", default_install_dir().display());
    println!("profile:  {}", default_profile_dir().display());
    println!(
        "manifest: {}",
        default_install_dir().join(MANIFEST_NAME).display()
    );
    Ok(())
}

/// Where the built binaries are.
pub fn default_payload_dir() -> PathBuf {
    // The installer lives next to the binaries it installs, so a release
    // build can be staged and installed without naming a path.
    let mut dir = std::env::current_exe().unwrap_or_else(|_| PathBuf::from("."));
    dir.pop();
    dir
}

/// The files every install package must carry.
const REQUIRED_PAYLOAD_FILES: &[&str] = &[
    "xeloxy.exe",
    "xeloxy-desktop.exe",
    "xeloxy-installer.exe",
    "xeloxy-computer.exe",
];

/// The directories every install package must carry.
const REQUIRED_PAYLOAD_DIRECTORIES: &[&str] = &["plugins/xeloxy-computer"];

/// The files to install.
///
/// The application programs, native computer helper and OpenCode computer
/// plugin are required. The helper is installed beside the application
/// binaries because that is where the production adapter looks for it. Every
/// file in the plugin directory is installed recursively.
///
/// The engine is installed too, when the payload carries one. It goes
/// into an `engine` folder beside the program, so the program and the
/// build it was tested with travel together.
fn collect_payload(payload_dir: &Path) -> anyhow::Result<Vec<(PathBuf, String)>> {
    let mut files = Vec::new();

    for relative in REQUIRED_PAYLOAD_FILES {
        let source = payload_dir.join(relative);
        if !source.is_file() {
            anyhow::bail!("required release file is missing: {}", source.display());
        }
        files.push((source, (*relative).to_string()));
    }

    for relative in REQUIRED_PAYLOAD_DIRECTORIES {
        let source = payload_dir.join(relative);
        if !source.is_dir() {
            anyhow::bail!(
                "required release directory is missing: {}",
                source.display()
            );
        }
        let before = files.len();
        collect_payload_directory(&source, relative, &mut files)?;
        if files.len() == before {
            anyhow::bail!(
                "required release directory has no files: {}",
                source.display()
            );
        }
    }

    let engine = payload_dir.join("engine").join(ENGINE_FILE_NAME);
    if engine.is_file() {
        files.push((engine, format!("engine/{ENGINE_FILE_NAME}")));
    }

    Ok(files)
}

/// Add every file below a required directory to the install payload.
fn collect_payload_directory(
    source_dir: &Path,
    relative_dir: &str,
    files: &mut Vec<(PathBuf, String)>,
) -> anyhow::Result<()> {
    let mut entries = std::fs::read_dir(source_dir)?.collect::<std::result::Result<Vec<_>, _>>()?;
    entries.sort_by_key(|entry| entry.file_name());

    for entry in entries {
        let source = entry.path();
        let file_name = entry.file_name();
        let Some(file_name) = file_name.to_str() else {
            anyhow::bail!(
                "release payload file name is not UTF-8: {}",
                source.display()
            );
        };
        let relative = format!("{relative_dir}/{file_name}");
        if source.is_dir() {
            collect_payload_directory(&source, &relative, files)?;
        } else if source.is_file() {
            files.push((source, relative));
        } else {
            anyhow::bail!(
                "release payload item is not a regular file: {}",
                source.display()
            );
        }
    }

    Ok(())
}

/// Check that a collected payload still carries every required item.
fn package_verification(payload: &[(PathBuf, String)]) -> StageReport {
    let mut missing = Vec::new();

    for required in REQUIRED_PAYLOAD_FILES {
        let present = payload
            .iter()
            .any(|(source, name)| name == required && source.is_file());
        if !present {
            missing.push((*required).to_string());
        }
    }

    for required in REQUIRED_PAYLOAD_DIRECTORIES {
        let prefix = format!("{required}/");
        let present = payload
            .iter()
            .any(|(source, name)| name.starts_with(&prefix) && source.is_file());
        if !present {
            missing.push((*required).to_string());
        }
    }

    for (source, name) in payload {
        if !source.is_file() && !missing.iter().any(|missing_name| missing_name == name) {
            missing.push(name.clone());
        }
    }

    if !missing.is_empty() {
        return StageReport {
            number: 2,
            title: "XELOXY program package",
            status: Status::Failed,
            detail: format!(
                "required release payload is missing: {}",
                missing.join(", ")
            ),
        };
    }

    stages::package_verification(payload)
}

/// The name of the engine executable.
pub const ENGINE_FILE_NAME: &str = "opencode2.exe";

/// Where the engine will sit once it is installed.
///
/// This is `None` when the payload carries no engine, so the profile is
/// not told about a file that will not be there.
fn installed_engine_path(install_dir: &Path, files: &[(PathBuf, String)]) -> Option<PathBuf> {
    let relative = format!("engine/{ENGINE_FILE_NAME}");
    files
        .iter()
        .any(|(_, name)| name == &relative)
        .then(|| install_dir.join("engine").join(ENGINE_FILE_NAME))
}

/// The engine in the package, where it is before it is copied.
///
/// The engine is checked here, because the copy has not happened yet
/// when the check is made.
fn payload_engine_source(files: &[(PathBuf, String)]) -> Option<PathBuf> {
    let relative = format!("engine/{ENGINE_FILE_NAME}");
    files
        .iter()
        .find(|(_, name)| name == &relative)
        .map(|(source, _)| source.clone())
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Write a payload that has every required item.
    fn required_payload(dir: &Path) {
        for relative in REQUIRED_PAYLOAD_FILES {
            std::fs::write(dir.join(relative), b"x").unwrap();
        }
        let plugin = dir.join("plugins").join("xeloxy-computer");
        std::fs::create_dir_all(plugin.join("src")).unwrap();
        std::fs::write(plugin.join("package.json"), b"{}").unwrap();
        std::fs::write(plugin.join("src").join("index.ts"), b"export {};").unwrap();
    }

    #[test]
    fn the_payload_fails_when_a_required_file_is_missing() {
        let dir = tempfile::tempdir().unwrap();
        let error = collect_payload(dir.path()).expect_err("an empty payload is refused");
        assert!(error
            .to_string()
            .contains("required release file is missing"));
    }

    #[test]
    fn the_payload_picks_up_the_required_files_and_plugin() {
        let dir = tempfile::tempdir().unwrap();
        required_payload(dir.path());

        let files = collect_payload(dir.path()).unwrap();
        assert_eq!(files.len(), REQUIRED_PAYLOAD_FILES.len() + 2);
        for required in REQUIRED_PAYLOAD_FILES {
            assert!(files.iter().any(|(_, name)| name == required));
        }
        assert!(files
            .iter()
            .any(|(_, name)| { name.starts_with("plugins/xeloxy-computer/src/") }));
    }

    #[test]
    fn the_payload_fails_without_the_native_helper() {
        let dir = tempfile::tempdir().unwrap();
        required_payload(dir.path());
        std::fs::remove_file(dir.path().join("xeloxy-computer.exe")).unwrap();

        let error = collect_payload(dir.path()).expect_err("the helper is required");
        assert!(error.to_string().contains("xeloxy-computer.exe"));
    }

    #[test]
    fn the_payload_fails_without_the_opencode_plugin() {
        let dir = tempfile::tempdir().unwrap();
        required_payload(dir.path());
        std::fs::remove_dir_all(dir.path().join("plugins").join("xeloxy-computer")).unwrap();

        let error = collect_payload(dir.path()).expect_err("the plugin is required");
        assert!(error.to_string().contains("plugins/xeloxy-computer"));
    }

    #[test]
    fn the_payload_carries_the_engine_when_there_is_one() {
        let dir = tempfile::tempdir().unwrap();
        required_payload(dir.path());
        let engine_dir = dir.path().join("engine");
        std::fs::create_dir_all(&engine_dir).unwrap();
        std::fs::write(engine_dir.join(ENGINE_FILE_NAME), b"x").unwrap();

        let files = collect_payload(dir.path()).unwrap();
        let expected = format!("engine/{ENGINE_FILE_NAME}");
        assert!(files.iter().any(|(_, name)| name == &expected));

        let install_dir = dir.path().join("app");
        let installed = installed_engine_path(&install_dir, &files).expect("the engine path");
        assert_eq!(installed, install_dir.join("engine").join(ENGINE_FILE_NAME));
    }

    #[test]
    fn a_payload_without_an_engine_names_no_engine() {
        let dir = tempfile::tempdir().unwrap();
        required_payload(dir.path());
        let files = collect_payload(dir.path()).unwrap();
        assert!(installed_engine_path(&dir.path().join("app"), &files).is_none());
        assert!(payload_engine_source(&files).is_none());
    }

    #[test]
    fn the_engine_in_the_package_is_found_where_it_is_now() {
        let dir = tempfile::tempdir().unwrap();
        required_payload(dir.path());
        let engine_dir = dir.path().join("engine");
        std::fs::create_dir_all(&engine_dir).unwrap();
        let engine = engine_dir.join(ENGINE_FILE_NAME);
        std::fs::write(&engine, b"x").unwrap();

        let files = collect_payload(dir.path()).unwrap();
        let source = payload_engine_source(&files).expect("the engine in the package");
        assert_eq!(source, engine);
    }

    #[test]
    fn package_verification_fails_without_the_native_helper() {
        let dir = tempfile::tempdir().unwrap();
        required_payload(dir.path());
        let mut files = collect_payload(dir.path()).unwrap();
        files.retain(|(_, name)| name.as_str() != "xeloxy-computer.exe");

        let report = package_verification(&files);
        assert_eq!(report.status, Status::Failed);
        assert!(report.detail.contains("xeloxy-computer.exe"));
    }

    #[test]
    fn package_verification_fails_without_the_opencode_plugin() {
        let dir = tempfile::tempdir().unwrap();
        required_payload(dir.path());
        let mut files = collect_payload(dir.path()).unwrap();
        files.retain(|(_, name)| !name.starts_with("plugins/xeloxy-computer/"));

        let report = package_verification(&files);
        assert_eq!(report.status, Status::Failed);
        assert!(report.detail.contains("plugins/xeloxy-computer"));
    }

    #[test]
    fn package_verification_accepts_a_complete_payload() {
        let dir = tempfile::tempdir().unwrap();
        required_payload(dir.path());
        let files = collect_payload(dir.path()).unwrap();

        let report = package_verification(&files);
        assert_eq!(report.status, Status::Ready);
    }

    #[test]
    fn the_cleanup_removes_the_file_and_the_empty_folder() {
        let dir = tempfile::tempdir().unwrap();
        let folder = dir.path().join("app");
        std::fs::create_dir_all(&folder).unwrap();
        let file = folder.join("xeloxy-installer.exe");
        std::fs::write(&file, b"x").unwrap();

        cleanup(file.clone(), false, Some(folder.clone())).unwrap();

        assert!(!file.exists(), "the file was not removed");
        assert!(!folder.exists(), "the empty folder was not removed");
    }

    #[test]
    fn the_cleanup_keeps_a_folder_that_still_has_something_in_it() {
        let dir = tempfile::tempdir().unwrap();
        let folder = dir.path().join("app");
        std::fs::create_dir_all(&folder).unwrap();
        let file = folder.join("xeloxy-installer.exe");
        std::fs::write(&file, b"x").unwrap();
        std::fs::write(folder.join("keep.txt"), b"x").unwrap();

        cleanup(file.clone(), false, Some(folder.clone())).unwrap();

        assert!(!file.exists(), "the file was not removed");
        assert!(folder.exists(), "a folder with something in it was removed");
    }
}
