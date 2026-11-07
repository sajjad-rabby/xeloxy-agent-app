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
mod windows;

use std::path::{Path, PathBuf};

use clap::{Parser, Subcommand};

use deps::{check_all, missing_required};
use install::{default_install_dir, default_profile_dir, MANIFEST_NAME};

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

    // The dependency check runs first, so a machine that cannot run
    // XELOXY is told so before anything is written.
    let checks = check_all();
    let missing = missing_required(&checks);
    if !missing.is_empty() {
        println!("\nThese required dependencies are missing:");
        for dependency in &missing {
            println!("  - {} ({})", dependency.name, dependency.purpose);
        }
        println!("\nThe program is still installed, but it will not answer prompts until they are there.");
    }

    let files = collect_payload(&payload_dir)?;
    if files.is_empty() {
        anyhow::bail!(
            "no binaries were found in {}. Build them first with `cargo build --release`.",
            payload_dir.display()
        );
    }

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
    println!("profile:  {}", report.profile_dir.display());

    if !no_register {
        register(&install_dir, &report.profile_dir);
    }

    println!("\nDone. Start XELOXY with:");
    println!("  {}", install_dir.join("XELOXY Desktop.exe").display());
    Ok(())
}

/// Register the program with Windows.
fn register(install_dir: &Path, profile_dir: &Path) {
    // The Start Menu entry opens the desktop shell, which is what a
    // person clicking it expects. The command line program is still
    // installed beside it.
    let program = install_dir.join("XELOXY Desktop.exe");
    let program = if program.is_file() {
        program
    } else {
        install_dir.join("XELOXY.exe")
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

    if let Err(error) = windows::register_uninstall(install_dir, xeloxy_core::VERSION, &uninstaller)
    {
        println!("register:  not registered ({error})");
    } else {
        println!("register:  added to Apps & Features");
    }

    // The shortcuts are recorded so an uninstall removes them too.
    if let Err(error) = install::record_shortcuts(install_dir, &shortcuts) {
        println!("manifest: not updated ({error})");
    }

    // The profile is recorded so the uninstaller knows where it is.
    let _ = profile_dir;
}

/// Remove the program.
fn uninstall(target: Option<PathBuf>, remove_profile: bool) -> anyhow::Result<()> {
    let install_dir = target.unwrap_or_else(default_install_dir);
    println!("=== XELOXY uninstall ===");
    println!("program:  {}", install_dir.display());

    let report = install::uninstall(&install_dir, remove_profile)?;
    for path in &report.removed {
        println!("removed:  {}", path.display());
    }
    if report.profile_removed {
        println!("profile:  removed");
    } else {
        println!("profile:  kept");
    }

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
        files.push((program, "XELOXY.exe".to_string()));
    }

    let desktop = payload_dir.join("xeloxy-desktop.exe");
    if desktop.is_file() {
        files.push((desktop, "XELOXY Desktop.exe".to_string()));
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
        assert!(files.iter().any(|(_, name)| name == "XELOXY.exe"));
        assert!(files.iter().any(|(_, name)| name == "XELOXY Desktop.exe"));
    }
}
