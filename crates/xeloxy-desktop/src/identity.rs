//! The app's Windows identity.
//!
//! Windows does not guess who a program is. A program that wants its own
//! name in the task bar, in the notification area and on a toast has to
//! say which identity it is, and the shell has to be able to turn that
//! identity into a name and a picture.
//!
//! Two things are needed for that. The process is told its identity with
//! `SetCurrentProcessExplicitAppUserModelID`, and the same identity is
//! written down under the user's own registry, where the shell looks it
//! up. Without the first, a toast is attributed to whatever program
//! happened to start the app. Without the second, the toast carries a
//! bare string where the name and the picture should be.

/// The identity the app is known by.
///
/// It is the same string as the `identifier` in `tauri.conf.json`, so the
/// window, the toast and the Start Menu entry all carry one name.
pub const APP_USER_MODEL_ID: &str = "com.xeloxy.desktop";

/// The name Windows shows for the app.
pub const DISPLAY_NAME: &str = "XELOXY";

/// Tell Windows which identity this process has.
///
/// This has to happen before the first window is made, because the shell
/// reads the identity when it groups the window and when it shows a
/// toast. A failure is logged and nothing more: the app still runs, it
/// only loses its own name in the places Windows names things.
#[cfg(windows)]
pub fn set_process_identity() {
    use windows::core::HSTRING;
    use windows::Win32::UI::Shell::SetCurrentProcessExplicitAppUserModelID;

    let id = HSTRING::from(APP_USER_MODEL_ID);
    if let Err(err) = unsafe { SetCurrentProcessExplicitAppUserModelID(&id) } {
        tracing::warn!(
            target: "xeloxy::desktop",
            "the app identity could not be set: {err}"
        );
    }
}

/// The same on the other systems, where there is no such identity to set.
#[cfg(not(windows))]
pub fn set_process_identity() {}

/// Write the identity down where the shell can find it.
///
/// The shell reads the name and the picture from the user's own registry,
/// under the identity the app says it has. The picture is the app's own
/// executable, so the toast and the task bar show the same cube the Start
/// Menu entry shows.
#[cfg(windows)]
pub fn register_with_the_shell() {
    use winreg::enums::HKEY_CURRENT_USER;
    use winreg::RegKey;

    let user = RegKey::predef(HKEY_CURRENT_USER);
    let path = format!(r"Software\Classes\AppUserModelId\{APP_USER_MODEL_ID}");
    let Ok((key, _)) = user.create_subkey(&path) else {
        tracing::warn!(
            target: "xeloxy::desktop",
            "the app identity could not be written down, so Windows has no name for the app"
        );
        return;
    };
    if let Err(err) = key.set_value("DisplayName", &DISPLAY_NAME) {
        tracing::warn!(
            target: "xeloxy::desktop",
            "the app name could not be written down: {err}"
        );
    }
    match std::env::current_exe() {
        Ok(exe) => {
            if let Err(err) = key.set_value("IconUri", &exe.to_string_lossy().to_string()) {
                tracing::warn!(
                    target: "xeloxy::desktop",
                    "the app picture could not be written down: {err}"
                );
            }
        }
        Err(err) => tracing::warn!(
            target: "xeloxy::desktop",
            "the app picture could not be found: {err}"
        ),
    }
}

/// The same on the other systems, where there is no shell to tell.
#[cfg(not(windows))]
pub fn register_with_the_shell() {}
