//! Pressing keys, moving the mouse and playing a virtual Xbox controller on this computer, for
//! the game in front: one input layer per system behind the same `mapping::Sink`.
//!
//! * Windows (windows.rs): SendInput with scan codes, which games that read the keyboard
//!   through DirectInput or raw input see like real key presses. Windows does not let an app
//!   press keys in a program that runs as administrator unless it runs as administrator too.
//! * The virtual controller on Windows (vigem.rs): an Xbox 360 controller made by the ViGEmBus
//!   driver, which games see like a real one (XInput, DirectInput, Windows.Gaming.Input, Steam).
//!   Windows itself offers nothing an ordinary desktop app can use for this: its gamepad
//!   injection (InputInjector) is for packaged apps with a restricted capability. ViGEmBus's
//!   author stopped working on it in 2023, but its last version (1.22.0) still works on
//!   Windows 10 and 11 and many PCs have it from other tools (DS4Windows and the like).
//!   PSP-Controller never installs it: the window says where to get it when it is missing.
//! * Linux (linux.rs): a virtual keyboard and mouse, and a virtual Xbox 360 controller,
//!   through uinput (/dev/uinput, which a udev rule has to allow: access.rs), the same for X11
//!   and Wayland; the key names map to evdev codes (KEY_W, KEY_SPACE, BTN_LEFT, BTN_A).
//! * macOS (macos.rs): CGEventCreateKeyboardEvent / CGEventPost with the keyboard's virtual key
//!   codes, which needs the app allowed under Privacy & Security, Accessibility. There is no
//!   virtual controller: one needs a driver that Apple has to approve.

use crate::mapping::{Pad, Sink};

#[cfg(target_os = "linux")]
mod linux;
#[cfg(target_os = "macos")]
mod macos;
#[cfg(windows)]
mod vigem;
#[cfg(windows)]
mod windows;

#[cfg(target_os = "linux")]
pub use linux::{uinput_access, UinputAccess};
#[cfg(target_os = "macos")]
pub use macos::{accessibility_allowed, ask_for_accessibility};

/// What the log says when a virtual controller can be made here.
#[cfg(windows)]
pub const PAD_READY: &str = "ViGEmBus is there";
#[cfg(not(windows))]
pub const PAD_READY: &str = "one can be made (uinput)";

/// The system's keyboard and mouse. Only the app's engine makes one, and only while a game is
/// being played; the tests and the demo use mapping::Recorder.
pub fn system_sink() -> Option<Box<dyn Sink + Send>> {
    #[cfg(windows)]
    {
        Some(Box::new(windows::SendInputSink))
    }
    #[cfg(target_os = "linux")]
    {
        Some(Box::new(linux::UinputSink::new()))
    }
    #[cfg(target_os = "macos")]
    {
        Some(Box::new(macos::EventSink::new()))
    }
    #[cfg(not(any(windows, target_os = "linux", target_os = "macos")))]
    {
        None
    }
}

/// A virtual controller plugged in; dropping it unplugs it.
pub trait VirtualPad: Send {
    fn update(&mut self, pad: &Pad) -> Result<(), String>;
}

/// Why there is no virtual controller.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PadProblem {
    /// The driver it needs is not installed (ViGEmBus on Windows).
    Missing,
    /// This system has none (macOS).
    Unsupported,
    /// Something else, in words.
    Failed(String),
}

impl PadProblem {
    /// What the window and the log say.
    pub fn text(&self) -> String {
        match self {
            PadProblem::Missing => "The ViGEmBus driver is not installed, so there is no virtual controller.".into(),
            PadProblem::Unsupported if cfg!(target_os = "macos") => "macOS lets no app make a virtual controller without a driver that Apple has to approve, so this profile's controller buttons and sticks do nothing on a Mac. Choose a profile that presses keys.".into(),
            PadProblem::Unsupported => "A virtual controller is not written for this system yet.".into(),
            PadProblem::Failed(e) => e.clone(),
        }
    }
}

/// Whether a virtual controller can be plugged in here (the driver is there and answers),
/// without plugging one in.
pub fn pad_check() -> Result<(), PadProblem> {
    #[cfg(windows)]
    {
        vigem::check()
    }
    #[cfg(target_os = "linux")]
    {
        linux::check()
    }
    #[cfg(not(any(windows, target_os = "linux")))]
    {
        Err(PadProblem::Unsupported)
    }
}

/// Plugs a virtual Xbox controller in, at rest. Can take a moment (Windows sets the new device
/// up): never called with the engine's lock held.
pub fn plug_in_pad() -> Result<Box<dyn VirtualPad>, PadProblem> {
    #[cfg(windows)]
    {
        vigem::plug_in().map(|p| Box::new(p) as Box<dyn VirtualPad>)
    }
    #[cfg(target_os = "linux")]
    {
        linux::plug_in().map(|p| Box::new(p) as Box<dyn VirtualPad>)
    }
    #[cfg(not(any(windows, target_os = "linux")))]
    {
        Err(PadProblem::Unsupported)
    }
}

/// Whether the program behind `pid` runs with more rights than this app (then it cannot be
/// sent keys). None when unknown.
pub fn is_elevated_above_us(pid: u32) -> Option<bool> {
    #[cfg(windows)]
    {
        windows::is_elevated_above_us(pid)
    }
    #[cfg(not(windows))]
    {
        let _ = pid;
        None
    }
}
