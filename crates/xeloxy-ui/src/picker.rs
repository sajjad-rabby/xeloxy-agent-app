//! The native folder picker.
//!
//! A workspace is a folder on this machine, and the person should not have
//! to type its path. The picker opens the folder browser the operating
//! system already has, so every drive and every folder on it is reachable
//! the way the person expects.
//!
//! The dialog belongs to the app's own window when there is one. A dialog
//! with no owner can open behind the window that asked for it, which looks
//! broken, so the desktop shell hands its window handle over and the picker
//! uses it as the parent.

use std::path::PathBuf;
use std::sync::Arc;

use raw_window_handle::{
    DisplayHandle, HandleError, HasDisplayHandle, HasWindowHandle, RawDisplayHandle,
    RawWindowHandle, WindowHandle,
};

/// A way to ask the person for a folder.
///
/// The native picker is the one that is used. A test puts its own here, so
/// the route can be exercised without a person and without a native window
/// opening on the machine the tests run on.
pub type FolderPicker = Arc<dyn Fn() -> Option<PathBuf> + Send + Sync>;

/// The window the picker belongs to.
///
/// The handle is kept as a number rather than as the windowing library's
/// own type. That type holds a raw pointer in some of its variants, and
/// the state has to be safe to share between the server's threads. The
/// number is the window handle the operating system gave out, and it stays
/// valid for as long as the window is open.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ParentWindow {
    /// The window handle, as a number.
    window: isize,
}

impl ParentWindow {
    /// Hold on to the handle of a window.
    pub fn new(window: isize) -> Self {
        Self { window }
    }

    /// The window handle, as a number.
    pub fn handle(&self) -> isize {
        self.window
    }
}

impl HasWindowHandle for ParentWindow {
    fn window_handle(&self) -> Result<WindowHandle<'_>, HandleError> {
        let raw = raw_window_handle(self.window)?;
        // SAFETY: the handle was taken from a live window and is held for
        // as long as that window is open.
        Ok(unsafe { WindowHandle::borrow_raw(raw) })
    }
}

impl HasDisplayHandle for ParentWindow {
    fn display_handle(&self) -> Result<DisplayHandle<'_>, HandleError> {
        let raw = raw_display_handle()?;
        // SAFETY: the handle is the empty Windows display handle, which
        // borrows nothing.
        Ok(unsafe { DisplayHandle::borrow_raw(raw) })
    }
}

/// The window handle in the shape the windowing library expects.
#[cfg(target_os = "windows")]
fn raw_window_handle(window: isize) -> Result<RawWindowHandle, HandleError> {
    use raw_window_handle::Win32WindowHandle;
    let hwnd = std::num::NonZeroIsize::new(window).ok_or(HandleError::NotSupported)?;
    Ok(RawWindowHandle::Win32(Win32WindowHandle::new(hwnd)))
}

/// The window handle in the shape the windowing library expects.
#[cfg(not(target_os = "windows"))]
fn raw_window_handle(_window: isize) -> Result<RawWindowHandle, HandleError> {
    Err(HandleError::Unsupported)
}

/// The display handle in the shape the windowing library expects.
#[cfg(target_os = "windows")]
fn raw_display_handle() -> Result<RawDisplayHandle, HandleError> {
    use raw_window_handle::WindowsDisplayHandle;
    Ok(RawDisplayHandle::Windows(WindowsDisplayHandle::new()))
}

/// The display handle in the shape the windowing library expects.
#[cfg(not(target_os = "windows"))]
fn raw_display_handle() -> Result<RawDisplayHandle, HandleError> {
    Err(HandleError::Unsupported)
}

/// Open the folder browser and wait for the person to choose a folder.
///
/// `None` means the person closed the dialog without choosing anything.
/// That is not an error: it is the ordinary way to say no.
pub async fn pick_folder(parent: Option<&ParentWindow>) -> Option<PathBuf> {
    let mut dialog = rfd::AsyncFileDialog::new();
    dialog = dialog.set_title("Choose a folder");
    if let Some(parent) = parent {
        dialog = dialog.set_parent(parent);
    }
    dialog
        .pick_folder()
        .await
        .map(|handle| handle.path().to_path_buf())
}

#[cfg(test)]
mod tests {
    use super::ParentWindow;

    #[test]
    fn a_parent_window_keeps_the_handle_it_was_given() {
        let parent = ParentWindow::new(1234);
        assert_eq!(parent.handle(), 1234);
    }

    #[test]
    fn a_parent_window_can_be_held_by_two_threads() {
        fn needs_send_sync<T: Send + Sync>(_: &T) {}
        let parent = ParentWindow::new(1234);
        needs_send_sync(&parent);
    }
}
