//! Starting helper processes without disturbing the person using the app.
//!
//! On Windows, a console program started by a windowed program opens a
//! console window of its own. A desktop application that starts an agent,
//! a model server or a tool would then flash a black box every time it
//! launched one. The flag used here asks Windows for a child that has no
//! console at all.
//!
//! On other platforms there is nothing to do, so the helpers are no-ops.

/// The Windows flag that starts a child without a console window.
#[cfg(windows)]
pub const CREATE_NO_WINDOW: u32 = 0x0800_0000;

/// A command that can be told not to open a console window.
pub trait HideConsole {
    /// Apply the platform rule and return the command for chaining.
    fn hide_console(&mut self) -> &mut Self;
}

#[cfg(windows)]
impl HideConsole for std::process::Command {
    fn hide_console(&mut self) -> &mut Self {
        use std::os::windows::process::CommandExt;
        self.creation_flags(CREATE_NO_WINDOW)
    }
}

#[cfg(windows)]
impl HideConsole for tokio::process::Command {
    fn hide_console(&mut self) -> &mut Self {
        self.creation_flags(CREATE_NO_WINDOW)
    }
}

#[cfg(not(windows))]
impl HideConsole for std::process::Command {
    fn hide_console(&mut self) -> &mut Self {
        self
    }
}

#[cfg(not(windows))]
impl HideConsole for tokio::process::Command {
    fn hide_console(&mut self) -> &mut Self {
        self
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_helper_returns_the_same_command() {
        let mut command = std::process::Command::new("echo");
        let returned = command.hide_console();
        // The helper chains, so it must hand back the command it changed.
        assert!(std::ptr::eq(returned, &command));
    }

    #[cfg(windows)]
    #[test]
    fn the_windows_flag_is_the_documented_one() {
        // CREATE_NO_WINDOW is 0x08000000. A different value would let a
        // console window through.
        assert_eq!(CREATE_NO_WINDOW, 0x0800_0000);
    }
}
