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
    command: Command,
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
}

fn main() -> anyhow::Result<()> {
    let cli = Cli::parse();
    match cli.command {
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
    }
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

    println!("=== XELOXY install ===");
    println!("program:  {}", install_dir.display());
    println!("profile:  {}", profile_dir.display());

    let files = collect_payload(&payload_dir)?;
    if files.is_empty() {
        anyhow::bail!(
            "no binaries were found in {}. Build them first with `cargo build --release`.",
            payload_dir.display()
        );
    }

    // Stage 1: the machine.
    let mut reports = vec![stages::system_prerequisites(&install_dir)];
    print_stage(&reports[0]);
    if reports[0].status == Status::Failed {
        anyhow::bail!("the machine is not ready for this install");
    }

    // Stage 2: the package that will be installed.
    reports.push(stages::package_verification(&files));
    print_stage(&reports[1]);
    if reports[1].status == Status::Failed {
        anyhow::bail!("the program package could not be verified");
    }

    // Stage 3: the webview runtime.
    reports.push(stages::webview2());
    print_stage(&reports[2]);

    // Stage 4: the engine and the tools around it.
    reports.push(stages::sidecar_dependencies());
    print_stage(&reports[3]);

    // Stage 5: the profile. It is prepared here, before the provider
    // stage reads it, and an existing profile is left exactly as it is.
    let profile_report = install::prepare_profile(&profile_dir)?;
    reports.push(stages::profile(
        &profile_report.profile_dir,
        profile_report.created,
        profile_report.config_written,
    ));
    print_stage(&reports[4]);

    // Stage 6: providers and connectors.
    reports.push(stages::providers(&profile_dir));
    print_stage(&reports[5]);

    // Stage 7: the optional Python extension runtime.
    reports.push(stages::python_runtime());
    print_stage(&reports[6]);

    // Stage 8: Kiri, when the person has installed it.
    reports.push(stages::kiri());
    print_stage(&reports[7]);

    // The program files go in, then the shortcuts and the registration.
    let report = install::install(&files, &install_dir, &profile_dir, xeloxy_core::VERSION)?;
    println!(
        "\n{} {} files into {}",
        if report.upgraded {
            "Upgraded"
        } else {
            "Installed"
        },
        report.files.len(),
        report.install_dir.display()
    );

    // Stage 9: shortcuts, registration and the finish.
    let (shortcut, registered) = if no_register {
        (None, false)
    } else {
        register(&install_dir, &report.profile_dir)
    };
    reports.push(stages::finish(
        &install_dir,
        shortcut.as_deref(),
        registered,
    ));
    print_stage(&reports[8]);

    println!("\nDone. Start XELOXY with:");
    println!("  {}", install_dir.join("xeloxy-desktop.exe").display());
    Ok(())
}

/// Print one stage.
fn print_stage(report: &StageReport) {
    println!(
        "[{}] stage {}/9  {}\n         {}",
        report.status.label(),
        report.number,
        report.title,
        report.detail
    );
}

/// Register the program with Windows.
///
/// Returns the shortcut that was created and whether the uninstall entry
/// was written, so the last stage can say what was registered.
fn register(install_dir: &Path, profile_dir: &Path) -> (Option<PathBuf>, bool) {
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
                println!("shortcut:  {}", shortcut.display());
                shortcuts.push(shortcut);
            }
            Err(error) => println!("shortcut:  not created ({error})"),
        }
    }

    let registered =
        match windows::register_uninstall(install_dir, xeloxy_core::VERSION, &uninstaller) {
            Ok(()) => {
                println!("register:  added to Apps & Features");
                true
            }
            Err(error) => {
                println!("register:  not registered ({error})");
                false
            }
        };

    // The shortcuts are recorded so an uninstall removes them too.
    if let Err(error) = install::record_shortcuts(install_dir, &shortcuts) {
        println!("manifest: not updated ({error})");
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
    if report.removed.is_empty() {
        println!("  (nothing was there)");
    }
    for path in &report.removed {
        println!("  removed  {}", path.display());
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
fn default_payload_dir() -> PathBuf {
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

    Ok(files)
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
}
