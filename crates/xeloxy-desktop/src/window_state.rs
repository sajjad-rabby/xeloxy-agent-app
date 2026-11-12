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

/// Where Windows puts a window that is minimized.
///
/// A minimized window has no place and no size, and the system says so
/// with this edge and with a size of zero. Writing either of them down
/// would open the next window nowhere, at no size at all.
pub const MINIMIZED_EDGE: i32 = -32000;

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

    /// Whether this state describes a window that was minimized.
    ///
    /// Such a state is not a place to go back to, so it is ignored when
    /// the window opens.
    pub fn is_minimized(&self) -> bool {
        is_minimized_size(self.width, self.height)
            || self
                .x
                .zip(self.y)
                .is_some_and(|(x, y)| is_minimized_position(x, y))
    }
}

/// Whether a size is the one a minimized window reports.
pub fn is_minimized_size(width: u32, height: u32) -> bool {
    width == 0 || height == 0
}

/// Whether a place is the one a minimized window reports.
pub fn is_minimized_position(x: i32, y: i32) -> bool {
    x <= MINIMIZED_EDGE || y <= MINIMIZED_EDGE
}

/// Note where the window is now, leaving out what a minimized window says.
///
/// A minimized window reports no size and a place far off the screen.
/// Keeping that would open the next window at no size and nowhere, so
/// the last place and size the window really had are kept instead.
pub fn observe(state: &mut WindowState, position: Option<(i32, i32)>, size: Option<(u32, u32)>) {
    if let Some((x, y)) = position {
        if !is_minimized_position(x, y) {
            state.x = Some(x);
            state.y = Some(y);
        }
    }
    if let Some((width, height)) = size {
        if !is_minimized_size(width, height) {
            state.width = width;
            state.height = height;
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

    /// A minimized window has no size and no place.
    #[test]
    fn a_minimized_window_has_no_size_and_no_place() {
        assert!(is_minimized_size(0, 0));
        assert!(is_minimized_size(1280, 0));
        assert!(!is_minimized_size(1280, 749));

        assert!(is_minimized_position(MINIMIZED_EDGE, MINIMIZED_EDGE));
        assert!(!is_minimized_position(26, 0));
        assert!(!is_minimized_position(0, 26));
    }

    /// A state that was written while the window was minimized is not a
    /// place to go back to.
    #[test]
    fn a_state_written_while_the_window_was_minimized_is_not_used() {
        let minimized = WindowState {
            width: 0,
            height: 0,
            x: Some(MINIMIZED_EDGE),
            y: Some(MINIMIZED_EDGE),
        };
        assert!(minimized.is_minimized());

        let ordinary = WindowState {
            width: 1280,
            height: 749,
            x: Some(26),
            y: Some(0),
        };
        assert!(!ordinary.is_minimized());
    }

    /// A minimized window does not change what is remembered.
    #[test]
    fn a_minimized_window_does_not_change_what_is_remembered() {
        let mut state = WindowState {
            width: 1280,
            height: 749,
            x: Some(26),
            y: Some(0),
        };
        observe(
            &mut state,
            Some((MINIMIZED_EDGE, MINIMIZED_EDGE)),
            Some((0, 0)),
        );
        assert_eq!(state.width, 1280);
        assert_eq!(state.height, 749);
        assert_eq!(state.x, Some(26));
        assert_eq!(state.y, Some(0));
    }

    /// A window that really moved or changed size is remembered.
    #[test]
    fn a_window_that_moved_is_remembered() {
        let mut state = WindowState::default();
        observe(&mut state, Some((104, 40)), Some((1440, 900)));
        assert_eq!(state.width, 1440);
        assert_eq!(state.height, 900);
        assert_eq!(state.x, Some(104));
        assert_eq!(state.y, Some(40));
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
