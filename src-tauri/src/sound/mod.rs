//! The game's sound, and only the game's: what one program (and the programs it started)
//! plays, as 16-bit stereo at 44.1 kHz, the PSP's own rate. One part per system.
//!
//! * Windows (windows.rs): WASAPI process loopback (Windows 10 2004 / 11 and later), with
//!   Windows converting the game's sound to 44.1 kHz 16-bit stereo itself.
//! * Linux (linux.rs): the sound server's PulseAudio side, which PipeWire has too: each stream
//!   the game's program plays is recorded by itself. Where the game's streams cannot be told
//!   apart, and for the whole screen or a picture picked in the desktop's dialog, it is what
//!   the computer plays, and the window says so.
//! * macOS (macos.rs): ScreenCaptureKit, which gives the sound of the program whose window is
//!   captured (macOS 13 and later), under the same Screen Recording permission as the picture.
//!   It comes at 48 kHz and is brought to 44.1 kHz here (resample.rs).

#[cfg(target_os = "linux")]
mod linux;
#[cfg(target_os = "macos")]
mod macos;
#[cfg_attr(not(any(target_os = "macos", test)), allow(dead_code))]
mod resample;
#[cfg(windows)]
mod windows;

/// Receives the sound: interleaved left, right samples.
pub type OnSamples = Box<dyn FnMut(&[i16]) + Send>;

/// Whether the sound can also be taken without a program to go by: everything the computer
/// plays, for the whole screen (and on Linux a picture picked in the desktop's dialog).
/// Windows takes one program's sound only.
pub const WHOLE_COMPUTER: bool = cfg!(any(target_os = "linux", target_os = "macos"));

/// What the window says where the sound sent is not the game's own alone.
#[cfg_attr(windows, allow(dead_code))]
pub const EVERYTHING: &str = "The PSP plays everything this computer plays";

/// Sound capture running; dropping it stops it.
pub struct SoundCapture {
    #[cfg(windows)]
    _inner: windows::Loopback,
    #[cfg(target_os = "linux")]
    inner: linux::Loopback,
    #[cfg(target_os = "macos")]
    _inner: macos::Loopback,
    /// Asked for everything the computer plays.
    #[cfg(target_os = "macos")]
    everything: bool,
}

impl SoundCapture {
    /// What to tell the person about the sound being sent, where it is not the game's own
    /// alone: that it is everything the computer plays (asked for, or on Linux because the
    /// game's own could not be told apart). Empty otherwise.
    pub fn note(&self) -> String {
        #[cfg(target_os = "linux")]
        {
            self.inner.note()
        }
        #[cfg(target_os = "macos")]
        {
            if self.everything { EVERYTHING.to_string() } else { String::new() }
        }
        #[cfg(not(any(target_os = "linux", target_os = "macos")))]
        {
            String::new()
        }
    }
}

/// Starts taking the sound of program `pid` and the programs it started. Where
/// `WHOLE_COMPUTER` holds, 0 stands for everything the computer plays.
pub fn start(pid: u32, on_samples: OnSamples) -> Result<SoundCapture, String> {
    #[cfg(windows)]
    {
        windows::Loopback::start(pid, on_samples).map(|l| SoundCapture { _inner: l })
    }
    #[cfg(target_os = "linux")]
    {
        linux::Loopback::start(pid, on_samples).map(|l| SoundCapture { inner: l })
    }
    #[cfg(target_os = "macos")]
    {
        macos::Loopback::start(pid, on_samples).map(|l| SoundCapture { _inner: l, everything: pid == 0 })
    }
}
