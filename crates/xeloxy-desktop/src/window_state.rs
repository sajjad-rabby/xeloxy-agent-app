//! Where the window was, so it opens where the person left it.
//!
//! The size and the place are kept in the profile directory, next to the
//! settings, because they belong to this machine and travel with it.
//!
//! A place that no longer exists — a monitor that was unplugged since the
//! last run — is dropped rather than obeyed. The size is kept either way,
//! because a window that is the right size in the wrong place is still
//! wrong, but a window that is the wrong size in the right place is only
//! a little wrong.

use std::path::PathBuf;

use serde::{Deserialize, Serialize};
use xeloxy_core::XeloxyPaths;

/// The size the window opens at the first time.
pub const DEFAULT_WIDTH: u32 = 1280;
/// The height the window opens at the first time.
pub const DEFAULT_HEIGHT: u32 = 820;
/// The smallest the window is allowed to be.
pub const MIN_WIDTH: u32 = 640;
/// The smallest the window is allowed to be.
pub const MIN_HEIGHT: u32 = 480;

/// The window's size and place, in physical pixels.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct WindowState {
    /// The width of the client area.
    #[serde(default = "default_width")]
    pub width: u32,
    /// The height of the client area.
    #[serde(default = "default_height")]
    pub height: u32,
    /// The left edge, when it is known.
    #[serde(default)]
    pub x: Option<i32>,
    /// The top edge, when it is known.
    #[serde(default)]
    pub y: Option<i32>,
}

fn default_width() -> u32 {
    DEFAULT_WIDTH
}

fn default_height() -> u32 {
    DEFAULT_HEIGHT
}

impl Default for WindowState {
    fn default() -> Self {
        Self {
            width: DEFAULT_WIDTH,
            height: DEFAULT_HEIGHT,
            x: None,
            y: None,
        }
    }
}

impl WindowState {
    /// The size to open at, never below what the window is allowed to be.
    pub fn size(&self) -> (f64, f64) {
        (
            self.width.max(MIN_WIDTH) as f64,
            self.height.max(MIN_HEIGHT) as f64,
        )
    }

    /// The place to open at, when both edges are known.
    pub fn place(&self) -> Option<(f64, f64)> {
        match (self.x, self.y) {
            (Some(x), Some(y)) => Some((x as f64, y as f64)),
            _ => None,
        }
    }
}

/// A screen the window could sit on.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Screen {
    /// The left edge of the screen.
    pub x: i32,
    /// The top edge of the screen.
    pub y: i32,
    /// The width of the screen.
    pub width: u32,
    /// The height of the screen.
    pub height: u32,
}

impl Screen {
    /// Whether the top-left corner of a window at this place would be on
    /// this screen.
    pub fn holds(&self, x: i32, y: i32) -> bool {
        x >= self.x
            && y >= self.y
            && x < self.x + self.width as i32
            && y < self.y + self.height as i32
    }
}

/// Whether the saved place is still on a screen that exists.
///
/// A window that opens off-screen looks like an app that did not start,
/// so a place nobody can see is treated as no place at all.
pub fn place_is_visible(screens: &[Screen], x: i32, y: i32) -> bool {
    screens.iter().any(|screen| screen.holds(x, y))
}

/// Where the window state is kept.
pub fn state_path(paths: &XeloxyPaths) -> PathBuf {
    paths.config_dir().join("window.json")
}

/// Read the saved state, when there is one that can be read.
pub fn load(paths: &XeloxyPaths) -> Option<WindowState> {
    let raw = std::fs::read_to_string(state_path(paths)).ok()?;
    serde_json::from_str(&raw).ok()
}

/// Write the state to the profile directory.
pub fn save(paths: &XeloxyPaths, state: &WindowState) -> std::io::Result<()> {
    let path = state_path(paths);
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent)?;
    }
    let raw = serde_json::to_string_pretty(state)
        .map_err(|err| std::io::Error::new(std::io::ErrorKind::InvalidData, err))?;
    std::fs::write(path, raw)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The state survives a trip through the file.
    #[test]
    fn the_state_survives_a_trip_through_the_file() {
        let dir = std::env::temp_dir().join(format!("xeloxy-window-state-{}", uuid_like()));
        let paths = XeloxyPaths::new(&dir);
        paths.ensure().expect("the profile directory is made");

        let state = WindowState {
            width: 1440,
            height: 900,
            x: Some(120),
            y: Some(64),
        };
        save(&paths, &state).expect("the state is written");
        let read = load(&paths).expect("the state is read back");

        assert_eq!(read, state);
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// A profile with no saved state opens at the default size.
    #[test]
    fn a_profile_with_no_saved_state_opens_at_the_default_size() {
        let dir = std::env::temp_dir().join(format!("xeloxy-window-state-{}", uuid_like()));
        let paths = XeloxyPaths::new(&dir);
        paths.ensure().expect("the profile directory is made");

        assert!(load(&paths).is_none());
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// A file written before the place was known still loads.
    #[test]
    fn an_older_file_without_a_place_still_loads() {
        let older = r#"{"width":1440,"height":900}"#;
        let state: WindowState = serde_json::from_str(older).expect("the old file parses");
        assert_eq!(state.width, 1440);
        assert_eq!(state.height, 900);
        assert!(state.place().is_none());
    }

    /// A place on a screen that is still there is kept.
    #[test]
    fn a_place_on_a_screen_that_is_still_there_is_kept() {
        let screens = [Screen {
            x: 0,
            y: 0,
            width: 1920,
            height: 1080,
        }];
        assert!(place_is_visible(&screens, 100, 100));
    }

    /// A place on a monitor that was unplugged is dropped.
    #[test]
    fn a_place_on_a_monitor_that_was_unplugged_is_dropped() {
        let screens = [Screen {
            x: 0,
            y: 0,
            width: 1920,
            height: 1080,
        }];
        assert!(!place_is_visible(&screens, 2400, 300));
        assert!(!place_is_visible(&screens, -200, 100));
    }

    /// A window is never opened below the size it is allowed to be.
    #[test]
    fn a_window_is_never_opened_below_the_size_it_is_allowed_to_be() {
        let tiny = WindowState {
            width: 10,
            height: 10,
            x: None,
            y: None,
        };
        assert_eq!(tiny.size(), (MIN_WIDTH as f64, MIN_HEIGHT as f64));
    }

    /// A name for the temporary directory, without pulling in a dependency.
    fn uuid_like() -> String {
        use std::time::{SystemTime, UNIX_EPOCH};
        let nanos = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map(|d| d.as_nanos())
            .unwrap_or(0);
        format!("{nanos}")
    }
}
