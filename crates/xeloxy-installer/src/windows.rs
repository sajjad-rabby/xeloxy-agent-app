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

/// The command Windows runs to uninstall.
///
/// The install directory is named explicitly. Without `--target` the
/// uninstaller falls back to the default location, so an install placed
/// in a custom folder (say `E:\\Apps\\XELOXY`) would unregister itself
/// while leaving its files behind — or remove a different copy entirely.
fn uninstall_command(uninstaller: &Path, install_dir: &Path) -> String {
    format!(
        "\"{}\" uninstall --target \"{}\"",
        uninstaller.display(),
        install_dir.display()
    )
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
    register_uninstall_at(UNINSTALL_KEY, install_dir, version, uninstaller)
}

/// Write an uninstall entry under a given key.
///
/// The key is a parameter so a test can write to its own key and clean
/// up after itself, instead of touching the real entry.
fn register_uninstall_at(
    uninstall_key: &str,
    install_dir: &Path,
    version: &str,
    uninstaller: &Path,
) -> std::io::Result<()> {
    let key = format!(r"HKEY_CURRENT_USER\{uninstall_key}");
    // The icon is the desktop shell when it is there, because that is
    // what the person launches.
    let program = install_dir.join("xeloxy-desktop.exe");
    let program = if program.is_file() {
        program
    } else {
        install_dir.join("xeloxy.exe")
    };

    let values: [(&str, &str, String); 8] = [
        ("DisplayName", "REG_SZ", "XELOXY".to_string()),
        ("DisplayVersion", "REG_SZ", version.to_string()),
        ("Publisher", "REG_SZ", "Symcora".to_string()),
        ("DisplayIcon", "REG_SZ", program.display().to_string()),
        (
            "InstallLocation",
            "REG_SZ",
            install_dir.display().to_string(),
        ),
        (
            "UninstallString",
            "REG_SZ",
            uninstall_command(uninstaller, install_dir),
        ),
        ("NoModify", "REG_DWORD", "1".to_string()),
        ("NoRepair", "REG_DWORD", "1".to_string()),
    ];

    for (name, kind, value) in values {
        // `/f` matters: without it `reg` asks whether to overwrite an
        // existing value and waits for an answer that never comes.
        let arguments = [
            "add".to_string(),
            key.clone(),
            "/v".to_string(),
            name.to_string(),
            "/t".to_string(),
            kind.to_string(),
            "/d".to_string(),
            value,
            "/f".to_string(),
        ];
        let output = std::process::Command::new("reg")
            .args(&arguments)
            .output()?;
        if !output.status.success() {
            return Err(std::io::Error::other(format!(
                "could not write {name}: {}",
                String::from_utf8_lossy(&output.stderr).trim()
            )));
        }
    }
    Ok(())
}

/// Remove the uninstall entry.
pub fn unregister_uninstall() -> std::io::Result<()> {
    unregister_uninstall_at(UNINSTALL_KEY)
}

/// Remove an uninstall entry under a given key.
fn unregister_uninstall_at(uninstall_key: &str) -> std::io::Result<()> {
    let key = format!(r"HKEY_CURRENT_USER\{uninstall_key}");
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
    fn the_uninstall_command_names_the_install_directory() {
        let command = uninstall_command(
            Path::new(r"E:\Apps\XELOXY\xeloxy-installer.exe"),
            Path::new(r"E:\Apps\XELOXY"),
        );
        assert_eq!(
            command,
            r#""E:\Apps\XELOXY\xeloxy-installer.exe" uninstall --target "E:\Apps\XELOXY""#
        );
        // A directory with spaces stays one argument.
        let command = uninstall_command(
            Path::new(r"C:\Program Files\XELOXY\xeloxy-installer.exe"),
            Path::new(r"C:\Program Files\XELOXY"),
        );
        assert!(command.contains(r#"--target "C:\Program Files\XELOXY""#));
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

    #[test]
    fn the_uninstall_entry_is_written_with_every_value() {
        // The test writes to its own key and removes it afterwards, so
        // the real entry is never touched.
        let key = r"Software\Microsoft\Windows\CurrentVersion\Uninstall\XELOXY-Test";
        let dir = tempfile::tempdir().unwrap();
        let uninstaller = dir.path().join("xeloxy-installer.exe");
        std::fs::write(&uninstaller, b"x").unwrap();

        register_uninstall_at(key, dir.path(), "9.9.9", &uninstaller)
            .expect("the uninstall entry is written");

        let output = std::process::Command::new("reg")
            .args(["query", &format!(r"HKEY_CURRENT_USER\{key}")])
            .output()
            .expect("reg query");
        let text = String::from_utf8_lossy(&output.stdout);
        for value in [
            "DisplayName",
            "DisplayVersion",
            "Publisher",
            "DisplayIcon",
            "InstallLocation",
            "UninstallString",
            "NoModify",
            "NoRepair",
        ] {
            assert!(text.contains(value), "{value} was not written: {text}");
        }
        assert!(
            text.contains("9.9.9"),
            "the version was not written: {text}"
        );

        unregister_uninstall_at(key).unwrap();
        let output = std::process::Command::new("reg")
            .args(["query", &format!(r"HKEY_CURRENT_USER\{key}")])
            .output()
            .expect("reg query");
        assert!(!output.status.success(), "the test key was left behind");
    }

    #[test]
    fn writing_the_uninstall_entry_twice_does_not_hang() {
        // Without `/f`, `reg` asks whether to overwrite and waits for an
        // answer that never comes.
        let key = r"Software\Microsoft\Windows\CurrentVersion\Uninstall\XELOXY-Test-Twice";
        let dir = tempfile::tempdir().unwrap();
        let uninstaller = dir.path().join("xeloxy-installer.exe");
        std::fs::write(&uninstaller, b"x").unwrap();

        register_uninstall_at(key, dir.path(), "1.0.0", &uninstaller).unwrap();
        register_uninstall_at(key, dir.path(), "1.0.1", &uninstaller)
            .expect("the second write must not wait for an answer");

        unregister_uninstall_at(key).unwrap();
    }
}
