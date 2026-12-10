//! The game's sound, and only the game's: what one program (and the programs it started)
//! plays, as 16-bit stereo at 44.1 kHz, the PSP's own rate. One part per system.
//!
//! * Windows (windows.rs): WASAPI process loopback (Windows 10 2004 / 11 and later), with
//!   Windows converting the game's sound to 44.1 kHz 16-bit stereo itself.
//! * Linux (not written yet): PipeWire: a capture stream linked to the game's own output node
//!   (or, on PulseAudio, a monitor of a sink-input moved to a null sink).
//! * macOS (not written yet): Core Audio process taps (macOS 14.2 and later,
//!   AudioHardwareCreateProcessTap), which needs the audio-capture permission.

#[cfg(windows)]
mod windows;

/// Receives the sound: interleaved left, right samples.
pub type OnSamples = Box<dyn FnMut(&[i16]) + Send>;

/// Sound capture running; dropping it stops it.
pub struct SoundCapture {
    #[cfg(windows)]
    _inner: windows::Loopback,
}

/// Starts taking the sound of program `pid` and the programs it started.
pub fn start(pid: u32, on_samples: OnSamples) -> Result<SoundCapture, String> {
    #[cfg(windows)]
    {
        windows::Loopback::start(pid, on_samples).map(|l| SoundCapture { _inner: l })
    }
    #[cfg(not(windows))]
    {
        let _ = (pid, on_samples);
        Err("Taking the game's sound is not written for this system yet.".into())
    }
}
