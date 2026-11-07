//! Registering XELOXY with Windows.
//!
//! Two things are registered: a Start Menu shortcut, so the program can
//! be launched like any other application, and an uninstall entry, so
//! Windows can list XELOXY in Apps & Features and remove it.
//!
//! Both live under `HKEY_CURRENT_USER`. Nothing is written to
//! `HKEY_LOCAL_MACHINE`, so the installer never needs elevation and
//! never touches a machine-wide setting.

use std::path::{Path, PathBuf};

/// The key Windows reads uninstall entries from.
pub const UNINSTALL_KEY: &str = r"Software\Microsoft\Windows\CurrentVersion\Uninstall\XELOXY";

/// Where the Start Menu shortcut goes.
pub fn start_menu_dir() -> Option<PathBuf> {
    dirs::data_dir().map(|dir| {
        dir.join("Microsoft")
            .join("Windows")
            .join("Start Menu")
            .join("Programs")
    })
}

/// Where the desktop shortcut goes.
pub fn desktop_dir() -> Option<PathBuf> {
    dirs::desktop_dir()
}

/// The path of the Start Menu shortcut.
pub fn start_menu_shortcut() -> Option<PathBuf> {
    start_menu_dir().map(|dir| dir.join("XELOXY.lnk"))
}

/// The path of the desktop shortcut.
pub fn desktop_shortcut() -> Option<PathBuf> {
    desktop_dir().map(|dir| dir.join("XELOXY.lnk"))
}

/// Write the uninstall entry.
///
/// The entry names the program, the version, the publisher and the
/// uninstall command, which is what Windows shows in Apps & Features.
pub fn register_uninstall(
    install_dir: &Path,
    version: &str,
    uninstaller: &Path,
) -> std::io::Result<()> {
    let key = format!(r"HKEY_CURRENT_USER\{UNINSTALL_KEY}");
    let program = install_dir.join("XELOXY.exe");

    let commands = [
        vec!["add".to_string(), key.clone()],
        vec![
            "/v".to_string(),
            "DisplayName".to_string(),
            "/t".to_string(),
            "REG_SZ".to_string(),
            "/d".to_string(),
            "XELOXY".to_string(),
            "/f".to_string(),
        ],
        vec![
            "/v".to_string(),
            "DisplayVersion".to_string(),
            "/t".to_string(),
            "REG_SZ".to_string(),
            "/d".to_string(),
            version.to_string(),
            "/f".to_string(),
        ],
        vec![
            "/v".to_string(),
            "Publisher".to_string(),
            "/t".to_string(),
            "REG_SZ".to_string(),
            "/d".to_string(),
            "XELOXY".to_string(),
            "/f".to_string(),
        ],
        vec![
            "/v".to_string(),
            "DisplayIcon".to_string(),
            "/t".to_string(),
            "REG_SZ".to_string(),
            "/d".to_string(),
            program.display().to_string(),
            "/f".to_string(),
        ],
        vec![
            "/v".to_string(),
            "InstallLocation".to_string(),
            "/t".to_string(),
            "REG_SZ".to_string(),
            "/d".to_string(),
            install_dir.display().to_string(),
            "/f".to_string(),
        ],
        vec![
            "/v".to_string(),
            "UninstallString".to_string(),
            "/t".to_string(),
            "REG_SZ".to_string(),
            "/d".to_string(),
            format!("\"{}\" uninstall", uninstaller.display()),
            "/f".to_string(),
        ],
        vec![
            "/v".to_string(),
            "NoModify".to_string(),
            "/t".to_string(),
            "REG_DWORD".to_string(),
            "/d".to_string(),
            "1".to_string(),
            "/f".to_string(),
        ],
        vec![
            "/v".to_string(),
            "NoRepair".to_string(),
            "/t".to_string(),
            "REG_DWORD".to_string(),
            "/d".to_string(),
            "1".to_string(),
            "/f".to_string(),
        ],
    ];

    for arguments in commands {
        let status = std::process::Command::new("reg")
            .args(&arguments)
            .stdout(std::process::Stdio::null())
            .stderr(std::process::Stdio::null())
            .status()?;
        if !status.success() {
            return Err(std::io::Error::other(format!(
                "could not write the uninstall entry: {arguments:?}"
            )));
        }
    }
    Ok(())
}

/// Remove the uninstall entry.
pub fn unregister_uninstall() -> std::io::Result<()> {
    let key = format!(r"HKEY_CURRENT_USER\{UNINSTALL_KEY}");
    let _ = std::process::Command::new("reg")
        .args(["delete", &key, "/f"])
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null())
        .status();
    Ok(())
}

/// Create a shortcut.
///
/// A `.lnk` file is a binary format. Rather than write it by hand, the
/// Windows Script Host is used, which is present on every Windows
/// machine and needs no extra tooling.
pub fn create_shortcut(
    shortcut: &Path,
    target: &Path,
    arguments: &str,
    working_dir: &Path,
    description: &str,
) -> std::io::Result<()> {
    if let Some(parent) = shortcut.parent() {
        std::fs::create_dir_all(parent)?;
    }

    let script = format!(
        "$s = (New-Object -ComObject WScript.Shell).CreateShortcut('{}'); \
         $s.TargetPath = '{}'; \
         $s.Arguments = '{}'; \
         $s.WorkingDirectory = '{}'; \
         $s.Description = '{}'; \
         $s.Save()",
        shortcut.display(),
        target.display(),
        arguments,
        working_dir.display(),
        description,
    );

    let status = std::process::Command::new("powershell")
        .args([
            "-NoProfile",
            "-NonInteractive",
            "-ExecutionPolicy",
            "Bypass",
            "-Command",
            &script,
        ])
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null())
        .status()?;

    if !status.success() {
        return Err(std::io::Error::other(format!(
            "could not create the shortcut at {}",
            shortcut.display()
        )));
    }
    Ok(())
}

/// Remove a shortcut, ignoring one that is not there.
pub fn remove_shortcut(shortcut: &Path) {
    let _ = std::fs::remove_file(shortcut);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_uninstall_key_is_under_the_current_user() {
        assert!(UNINSTALL_KEY.starts_with(r"Software\Microsoft\Windows\CurrentVersion\Uninstall"));
        // The installer never writes to the machine-wide hive.
        assert!(!UNINSTALL_KEY.contains("HKEY_LOCAL_MACHINE"));
    }

    #[test]
    fn the_shortcut_paths_end_in_the_program_name() {
        if let Some(path) = start_menu_shortcut() {
            assert!(path.ends_with("XELOXY.lnk"));
        }
        if let Some(path) = desktop_shortcut() {
            assert!(path.ends_with("XELOXY.lnk"));
        }
    }
}
