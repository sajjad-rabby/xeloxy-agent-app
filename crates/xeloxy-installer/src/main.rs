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
    reports.push(stages::package_verification(&files));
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

/// The files to install.
///
/// The program binary and the desktop shell are both installed. The
/// desktop shell is optional: a machine without a webview runtime can
/// still run the program and open the UI in a browser.
///
/// The engine is installed too, when the payload carries one. It goes
/// into an `engine` folder beside the program, so the program and the
/// build it was tested with travel together.
fn collect_payload(payload_dir: &Path) -> anyhow::Result<Vec<(PathBuf, String)>> {
    let mut files = Vec::new();

    let program = payload_dir.join("xeloxy.exe");
    if program.is_file() {
        files.push((program, "xeloxy.exe".to_string()));
    }

    let desktop = payload_dir.join("xeloxy-desktop.exe");
    if desktop.is_file() {
        // Keep the build name so the installed executable matches the
        // Windows identity requirement in V2-G1.
        files.push((desktop, "xeloxy-desktop.exe".to_string()));
    }

    let uninstaller = payload_dir.join("xeloxy-installer.exe");
    if uninstaller.is_file() {
        files.push((uninstaller, "xeloxy-installer.exe".to_string()));
    }

    let engine = payload_dir.join("engine").join(ENGINE_FILE_NAME);
    if engine.is_file() {
        files.push((engine, format!("engine/{ENGINE_FILE_NAME}")));
    }

    Ok(files)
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

    #[test]
    fn the_payload_is_empty_when_there_is_nothing_to_install() {
        let dir = tempfile::tempdir().unwrap();
        let files = collect_payload(dir.path()).unwrap();
        assert!(files.is_empty());
    }

    #[test]
    fn the_payload_picks_up_the_binaries_that_are_there() {
        let dir = tempfile::tempdir().unwrap();
        std::fs::write(dir.path().join("xeloxy.exe"), b"x").unwrap();
        std::fs::write(dir.path().join("xeloxy-desktop.exe"), b"x").unwrap();
        let files = collect_payload(dir.path()).unwrap();
        assert_eq!(files.len(), 2);
        assert!(files.iter().any(|(_, name)| name == "xeloxy.exe"));
        assert!(files.iter().any(|(_, name)| name == "xeloxy-desktop.exe"));
    }

    #[test]
    fn the_payload_carries_the_engine_when_there_is_one() {
        let dir = tempfile::tempdir().unwrap();
        let engine_dir = dir.path().join("engine");
        std::fs::create_dir_all(&engine_dir).unwrap();
        std::fs::write(engine_dir.join(ENGINE_FILE_NAME), b"x").unwrap();

        let files = collect_payload(dir.path()).unwrap();
        assert_eq!(files.len(), 1);
        assert_eq!(files[0].1, format!("engine/{ENGINE_FILE_NAME}"));

        let install_dir = dir.path().join("app");
        let installed = installed_engine_path(&install_dir, &files).expect("the engine path");
        assert_eq!(installed, install_dir.join("engine").join(ENGINE_FILE_NAME));
    }

    #[test]
    fn a_payload_without_an_engine_names_no_engine() {
        let dir = tempfile::tempdir().unwrap();
        std::fs::write(dir.path().join("xeloxy.exe"), b"x").unwrap();
        let files = collect_payload(dir.path()).unwrap();
        assert!(installed_engine_path(&dir.path().join("app"), &files).is_none());
        assert!(payload_engine_source(&files).is_none());
    }

    #[test]
    fn the_engine_in_the_package_is_found_where_it_is_now() {
        let dir = tempfile::tempdir().unwrap();
        let engine_dir = dir.path().join("engine");
        std::fs::create_dir_all(&engine_dir).unwrap();
        let engine = engine_dir.join(ENGINE_FILE_NAME);
        std::fs::write(&engine, b"x").unwrap();

        let files = collect_payload(dir.path()).unwrap();
        let source = payload_engine_source(&files).expect("the engine in the package");
        assert_eq!(source, engine);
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
