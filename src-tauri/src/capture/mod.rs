//! The game's picture: the windows to choose from, and capturing the chosen one (or, if none
//! is chosen, the whole main screen). One part per system behind the same calls.
//!
//! * Windows (windows.rs): Windows Graphics Capture, which takes a window's picture from the
//!   desktop's compositor even while other windows cover it, at the rate the game draws, with
//!   the GPU copying only the window's inside (its client area) for the app to read.
//! * Linux (not written yet): on X11, XComposite + XShm on the window; on Wayland a window can
//!   only be shared through the desktop portal (org.freedesktop.portal.ScreenCast + PipeWire),
//!   which asks the player to pick it in the desktop's own dialog.
//! * macOS (not written yet): ScreenCaptureKit (SCStream with an SCContentFilter for the
//!   window), which needs the Screen Recording permission.

use serde::Serialize;

#[cfg(windows)]
mod windows;

/// A window that could be the game's.
#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct WindowInfo {
    /// The system's handle for it, as a number.
    pub id: u64,
    pub title: String,
    /// Its program's file name ("Game.exe").
    pub program: String,
    /// The name of the folder the program is in: tells apart games whose programs share a name
    /// (every RPG Maker game's is Game.exe).
    pub folder: String,
    pub pid: u32,
    /// The inside of the window, in pixels.
    pub width: u32,
    pub height: u32,
    pub minimized: bool,
}

/// What to capture.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Target {
    Window(u64),
    /// The main screen, when no window is chosen.
    Screen,
}

/// Receives each picture: pixels as 0x00RRGGBB, width, height, pixels per row.
pub type OnFrame = Box<dyn FnMut(&[u32], usize, usize, usize) + Send>;

/// A capture running; dropping it stops it.
pub struct Capture {
    #[cfg(windows)]
    _inner: windows::Session,
}

/// The windows on the desktop a game could be in (not this app's own).
pub fn list_windows() -> Vec<WindowInfo> {
    #[cfg(windows)]
    {
        windows::list_windows()
    }
    #[cfg(not(windows))]
    {
        Vec::new()
    }
}

pub fn window_exists(id: u64) -> bool {
    #[cfg(windows)]
    {
        windows::window_exists(id)
    }
    #[cfg(not(windows))]
    {
        let _ = id;
        false
    }
}

/// Whether the window is the one in front (the keys go there).
pub fn is_foreground(id: u64) -> bool {
    #[cfg(windows)]
    {
        windows::foreground() == id
    }
    #[cfg(not(windows))]
    {
        let _ = id;
        false
    }
}

/// Starts capturing; `on_frame` is called from another thread for each new picture, at most
/// `max_fps` times a second.
pub fn start(target: Target, max_fps: u32, on_frame: OnFrame) -> Result<Capture, String> {
    #[cfg(windows)]
    {
        windows::Session::start(target, max_fps, on_frame).map(|s| Capture { _inner: s })
    }
    #[cfg(not(windows))]
    {
        let _ = (target, max_fps, on_frame);
        Err("Capturing the game's picture is not written for this system yet.".into())
    }
}

/// Brings the window to the front, so the keys go to it.
pub fn bring_to_front(id: u64) {
    #[cfg(windows)]
    windows::bring_to_front(id);
    #[cfg(not(windows))]
    let _ = id;
}

#[cfg(all(test, windows))]
#[allow(unused_imports)]
pub(crate) use self::windows::tests::TestWindow;
