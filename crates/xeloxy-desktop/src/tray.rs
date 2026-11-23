//! The app's place in the notification area.
//!
//! The icon in the notification area is how the app is found when the
//! window is behind something else. It carries the same cube the
//! executable carries, and a click on it brings the window forward.
//!
//! The menu beside it has two entries and no more: open the window, or
//! quit the app. Closing the window ends the app as well, so the icon is
//! never a way for the app to stay running behind the person's back.

use tauri::image::Image;
use tauri::menu::{Menu, MenuItem, PredefinedMenuItem};
use tauri::tray::{MouseButton, MouseButtonState, TrayIconBuilder, TrayIconEvent};
use tauri::{AppHandle, Manager};

/// The label of the window the icon opens.
const WINDOW_LABEL: &str = "main";

/// The id of the tray icon.
const TRAY_ID: &str = "xeloxy";

/// Put the app in the notification area.
///
/// The picture is the app's own small cube, taken from the same file the
/// installer uses, so the icon in the notification area and the icon on
/// the executable are the same picture.
pub fn build(handle: &AppHandle) -> anyhow::Result<()> {
    let open = MenuItem::with_id(handle, "open", "Open XELOXY", true, None::<&str>)?;
    let quit = MenuItem::with_id(handle, "quit", "Quit XELOXY", true, None::<&str>)?;
    let separator = PredefinedMenuItem::separator(handle)?;
    let menu = Menu::with_items(handle, &[&open, &separator, &quit])?;

    let icon = Image::from_bytes(include_bytes!("../icons/32x32.png"))?;
    TrayIconBuilder::with_id(TRAY_ID)
        .icon(icon)
        .tooltip("XELOXY")
        .menu(&menu)
        /* The menu belongs to the right button. A click on the left one
        brings the window forward, which is what a click on an icon in the
        notification area is expected to do. */
        .show_menu_on_left_click(false)
        .on_menu_event(move |app, event| match event.id().as_ref() {
            "open" => show_the_window(app),
            "quit" => crate::shut_down(app),
            _ => {}
        })
        .on_tray_icon_event(|tray, event| {
            if let TrayIconEvent::Click {
                button: MouseButton::Left,
                button_state: MouseButtonState::Up,
                ..
            } = event
            {
                show_the_window(tray.app_handle());
            }
        })
        .build(handle)?;
    Ok(())
}

/// Bring the window forward.
///
/// A window that was minimized is restored first, because showing a
/// minimized window leaves it minimized.
fn show_the_window(app: &AppHandle) {
    let Some(window) = app.get_webview_window(WINDOW_LABEL) else {
        return;
    };
    if let Err(err) = window.unminimize() {
        tracing::warn!(
            target: "xeloxy::desktop",
            "the window could not be restored: {err}"
        );
    }
    if let Err(err) = window.show() {
        tracing::warn!(target: "xeloxy::desktop", "the window could not be shown: {err}");
    }
    if let Err(err) = window.set_focus() {
        tracing::warn!(target: "xeloxy::desktop", "the window could not be brought forward: {err}");
    }
}
