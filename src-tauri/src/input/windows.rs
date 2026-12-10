//! Key presses, mouse moves and the wheel on Windows, with SendInput. Keys go as scan codes (what the
//! keyboard itself sends), which games that read the keyboard through DirectInput or raw input
//! take like real presses; the arrow keys and the like are marked "extended" as a keyboard
//! marks them.

use windows::Win32::Foundation::{CloseHandle, HANDLE};
use windows::Win32::Security::{GetTokenInformation, TokenElevation, TOKEN_ELEVATION, TOKEN_QUERY};
use windows::Win32::System::Threading::{GetCurrentProcess, OpenProcess, OpenProcessToken, PROCESS_QUERY_LIMITED_INFORMATION};
use windows::Win32::UI::Input::KeyboardAndMouse::{
    SendInput, INPUT, INPUT_0, INPUT_KEYBOARD, INPUT_MOUSE, KEYBDINPUT, KEYBD_EVENT_FLAGS, KEYEVENTF_EXTENDEDKEY, KEYEVENTF_KEYUP,
    KEYEVENTF_SCANCODE, MOUSEEVENTF_LEFTDOWN, MOUSEEVENTF_LEFTUP, MOUSEEVENTF_MIDDLEDOWN, MOUSEEVENTF_MIDDLEUP, MOUSEEVENTF_MOVE,
    MOUSEEVENTF_RIGHTDOWN, MOUSEEVENTF_RIGHTUP, MOUSEEVENTF_WHEEL, MOUSEINPUT, MOUSE_EVENT_FLAGS, VIRTUAL_KEY,
};

use crate::keys;
use crate::mapping::{Pad, Sink};

/// Marks the events as PSP-Controller's ("PCTL").
const EXTRA: usize = 0x5043_544C;

pub struct SendInputSink;

fn send(input: INPUT) {
    // SAFETY: one INPUT, its size as stated.
    unsafe {
        SendInput(&[input], std::mem::size_of::<INPUT>() as i32);
    }
}

fn mouse(flags: MOUSE_EVENT_FLAGS, dx: i32, dy: i32, data: i32) {
    send(INPUT {
        r#type: INPUT_MOUSE,
        Anonymous: INPUT_0 { mi: MOUSEINPUT { dx, dy, mouseData: data as _, dwFlags: flags, time: 0, dwExtraInfo: EXTRA } },
    });
}

impl Sink for SendInputSink {
    fn key(&mut self, code: &str, down: bool) {
        let flags = match code {
            "MouseLeft" => Some(if down { MOUSEEVENTF_LEFTDOWN } else { MOUSEEVENTF_LEFTUP }),
            "MouseRight" => Some(if down { MOUSEEVENTF_RIGHTDOWN } else { MOUSEEVENTF_RIGHTUP }),
            "MouseMiddle" => Some(if down { MOUSEEVENTF_MIDDLEDOWN } else { MOUSEEVENTF_MIDDLEUP }),
            _ => None,
        };
        if let Some(flags) = flags {
            mouse(flags, 0, 0, 0);
            return;
        }
        let Some(key) = keys::find(code) else { return };
        let mut flags = KEYEVENTF_SCANCODE;
        if key.extended {
            flags |= KEYEVENTF_EXTENDEDKEY;
        }
        if !down {
            flags |= KEYEVENTF_KEYUP;
        }
        send(INPUT {
            r#type: INPUT_KEYBOARD,
            Anonymous: INPUT_0 {
                ki: KEYBDINPUT { wVk: VIRTUAL_KEY(key.vk), wScan: key.scan, dwFlags: KEYBD_EVENT_FLAGS(flags.0), time: 0, dwExtraInfo: EXTRA },
            },
        });
    }

    fn mouse_move(&mut self, dx: i32, dy: i32) {
        mouse(MOUSEEVENTF_MOVE, dx, dy, 0);
    }

    fn wheel(&mut self, notches: i32) {
        // A notch is WHEEL_DELTA (120).
        mouse(MOUSEEVENTF_WHEEL, 0, 0, notches * 120);
    }

    /// The virtual controller is not this sink's (the engine gives it to input::VirtualPad).
    fn pad(&mut self, _pad: &Pad) {}
}

fn token_elevated(process: HANDLE) -> Option<bool> {
    let mut token = HANDLE::default();
    // SAFETY: the token handle is closed below; the elevation struct is as long as stated.
    unsafe {
        OpenProcessToken(process, TOKEN_QUERY, &mut token).ok()?;
        let mut e = TOKEN_ELEVATION::default();
        let mut len = 0u32;
        let ok = GetTokenInformation(token, TokenElevation, Some((&raw mut e).cast()), std::mem::size_of::<TOKEN_ELEVATION>() as u32, &mut len);
        let _ = CloseHandle(token);
        ok.ok()?;
        Some(e.TokenIsElevated != 0)
    }
}

/// Whether the program `pid` runs as administrator while this app does not: then Windows
/// drops the keys this app sends it.
pub fn is_elevated_above_us(pid: u32) -> Option<bool> {
    // SAFETY: the current process's pseudo handle needs no closing.
    let us = token_elevated(unsafe { GetCurrentProcess() })?;
    if us {
        return Some(false);
    }
    // SAFETY: the handle is closed below.
    let process = match unsafe { OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid) } {
        Ok(h) => h,
        // An elevated process cannot be looked into without elevation (access denied).
        Err(_) => return Some(true),
    };
    let them = token_elevated(process).or(Some(true)); // its token is closed to us: it runs as administrator
    // SAFETY: opened above.
    unsafe {
        let _ = CloseHandle(process);
    }
    them
}
