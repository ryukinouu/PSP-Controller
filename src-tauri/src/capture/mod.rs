//! The game's picture: the windows to choose from, and capturing the chosen one (or, if none
//! is chosen, the whole main screen). One part per system behind the same calls.
//!
//! * Windows (windows.rs): Windows Graphics Capture, which takes a window's picture from the
//!   desktop's compositor even while other windows cover it, at the rate the game draws, with
//!   the GPU copying only the window's inside (its client area) for the app to read.
//! * Linux, X11 (x11.rs): the window manager's list of windows, and a window's picture from
//!   the X server's own copy of it (Composite) through shared memory. In a Wayland session
//!   this still reaches the windows of X11 programs (XWayland), which most games are.
//! * Linux, Wayland (portal.rs): for anything else the person picks a window or screen in the
//!   desktop's own dialog (org.freedesktop.portal.ScreenCast), and the picture comes through
//!   PipeWire. There the app cannot list windows, tell which is in front or bring one forward.
//!   "The whole screen" is this dialog in a Wayland session.
//! * macOS (macos.rs): ScreenCaptureKit (an SCStream with an SCContentFilter for the window),
//!   which needs the Screen Recording permission.

use serde::Serialize;

#[cfg(target_os = "macos")]
mod macos;
#[cfg(target_os = "linux")]
mod portal;
#[cfg(windows)]
mod windows;
#[cfg(target_os = "linux")]
mod x11;

#[cfg(target_os = "macos")]
pub use macos::{ask_for_screen_recording, screen_recording_allowed};
#[cfg(target_os = "macos")]
pub(crate) use macos::{error_text, shareable, wait_for};

/// Whether this is a Wayland session, where only the windows of X11 programs can be listed and
/// anything else is picked in the desktop's dialog.
pub fn wayland_session() -> bool {
    cfg!(target_os = "linux") && (std::env::var_os("WAYLAND_DISPLAY").is_some_and(|v| !v.is_empty()) || std::env::var("XDG_SESSION_TYPE").is_ok_and(|v| v == "wayland"))
}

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
    #[cfg(target_os = "linux")]
    inner: Running,
    #[cfg(target_os = "macos")]
    inner: macos::Session,
}

#[cfg(target_os = "linux")]
enum Running {
    X11(x11::Session),
    Picked(portal::Session),
}

impl Capture {
    /// Why the capture stopped by itself after it started, if it did: the window went away,
    /// nothing was picked in the desktop's dialog, the system took the permission back.
    pub fn error(&self) -> Option<String> {
        #[cfg(target_os = "linux")]
        {
            match &self.inner {
                Running::X11(session) => session.error(),
                Running::Picked(session) => session.error(),
            }
        }
        #[cfg(target_os = "macos")]
        {
            self.inner.error()
        }
        #[cfg(not(any(target_os = "linux", target_os = "macos")))]
        {
            None
        }
    }
}

/// The person chose a picture source (`forget`) or pressed Start: in a Wayland session a
/// dialog of the desktop that was closed may be shown again, and with `forget` what was picked
/// there is let go, so the next start asks anew. Nothing on the other systems.
pub fn ask_again(forget: bool) {
    #[cfg(target_os = "linux")]
    portal::ask_again(forget);
    #[cfg(not(target_os = "linux"))]
    let _ = forget;
}

/// The windows on the desktop a game could be in (not this app's own).
pub fn list_windows() -> Vec<WindowInfo> {
    #[cfg(windows)]
    {
        windows::list_windows()
    }
    #[cfg(target_os = "linux")]
    {
        x11::list_windows()
    }
    #[cfg(target_os = "macos")]
    {
        macos::list_windows()
    }
}

pub fn window_exists(id: u64) -> bool {
    #[cfg(windows)]
    {
        windows::window_exists(id)
    }
    #[cfg(target_os = "linux")]
    {
        x11::window_exists(id)
    }
    #[cfg(target_os = "macos")]
    {
        macos::window_exists(id)
    }
}

/// Whether the window is the one in front (the keys go there).
pub fn is_foreground(id: u64) -> bool {
    #[cfg(windows)]
    {
        windows::foreground() == id
    }
    #[cfg(target_os = "linux")]
    {
        x11::foreground() == id
    }
    #[cfg(target_os = "macos")]
    {
        macos::is_foreground(id)
    }
}

/// Starts capturing; `on_frame` is called from another thread for each new picture, at most
/// `max_fps` times a second.
pub fn start(target: Target, max_fps: u32, on_frame: OnFrame) -> Result<Capture, String> {
    #[cfg(windows)]
    {
        windows::Session::start(target, max_fps, on_frame).map(|s| Capture { _inner: s })
    }
    #[cfg(target_os = "linux")]
    {
        // The whole screen of a Wayland session is not the X server's to give.
        if target == Target::Screen && (wayland_session() || !x11::available()) {
            return portal::start(max_fps, on_frame).map(|s| Capture { inner: Running::Picked(s) });
        }
        x11::Session::start(target, max_fps, on_frame).map(|s| Capture { inner: Running::X11(s) })
    }
    #[cfg(target_os = "macos")]
    {
        macos::Session::start(target, max_fps, on_frame).map(|s| Capture { inner: s })
    }
}

/// Brings the window to the front, so the keys go to it.
pub fn bring_to_front(id: u64) {
    #[cfg(windows)]
    windows::bring_to_front(id);
    #[cfg(target_os = "linux")]
    x11::bring_to_front(id);
    #[cfg(target_os = "macos")]
    macos::bring_to_front(id);
}

#[cfg(all(test, windows))]
#[allow(unused_imports)]
pub(crate) use self::windows::tests::TestWindow;
