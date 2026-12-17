//! A short log of what the app did, so a problem can be read afterwards rather than guessed:
//! the PSP coming and going, the other apps, the profile, the game's window, the picture, the
//! sound, where the keys go, errors and a summary of the rates once a minute.
//!
//! %LOCALAPPDATA%\PSP-Controller\log.txt on Windows, ~/.local/share/PSP-Controller/log.txt on
//! Linux (in $XDG_DATA_HOME if that is set) and ~/Library/Application Support/PSP-Controller/
//! log.txt on macOS: the folder Raven Suite opens for "Open log folder" on each system.
//! PSP_CONTROLLER_LOG names another file.
//! When it passes 1 MB it becomes log.1.txt (the one before is dropped) and a new one starts.
//! It holds nothing personal beyond the title of the game's own window: never the other
//! windows on the desktop, never key presses.
//!
//! Lines are written by a thread of their own, so a call never waits for the disk, and a part
//! of the app that hangs does not keep the rest from being written down.

use std::fs::{File, OpenOptions};
use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::mpsc::{self, Sender};
use std::sync::OnceLock;

const MAX_BYTES: u64 = 1024 * 1024;

static LOG: OnceLock<Sender<String>> = OnceLock::new();

/// Where the log goes: PSP_CONTROLLER_LOG, else the system's local app data folder.
pub fn default_path() -> Option<PathBuf> {
    if let Some(p) = std::env::var_os("PSP_CONTROLLER_LOG") {
        return Some(PathBuf::from(p));
    }
    #[cfg(windows)]
    let base = std::env::var_os("LOCALAPPDATA").map(PathBuf::from);
    #[cfg(target_os = "macos")]
    let base = std::env::var_os("HOME").map(|h| PathBuf::from(h).join("Library/Application Support"));
    // An XDG variable counts only when it is an absolute path, as the specification has it.
    #[cfg(all(unix, not(target_os = "macos")))]
    let base = std::env::var_os("XDG_DATA_HOME")
        .map(PathBuf::from)
        .filter(|p| p.is_absolute())
        .or_else(|| std::env::var_os("HOME").map(|h| PathBuf::from(h).join(".local/share")));
    base.map(|b| b.join("PSP-Controller").join("log.txt"))
}

/// Starts writing to `path`. Lines logged before this, or without it, go nowhere.
pub fn start(path: PathBuf) {
    if let Some(dir) = path.parent() {
        let _ = std::fs::create_dir_all(dir);
    }
    let (tx, rx) = mpsc::channel::<String>();
    if LOG.set(tx).is_err() {
        return;
    }
    let panic_path = path.clone();
    std::thread::Builder::new()
        .name("log".into())
        .spawn(move || {
            let mut w = Writer::new(path);
            for line in rx {
                w.write(&line);
            }
        })
        .ok();
    let previous = std::panic::take_hook();
    std::panic::set_hook(Box::new(move |info| {
        // Written at once: with panic = "abort" the app ends right after this.
        let thread = std::thread::current().name().unwrap_or("?").to_string();
        let text = format_line(&format!("error: the app failed on its \"{thread}\" thread: {info}"));
        if let Ok(mut f) = OpenOptions::new().create(true).append(true).open(&panic_path) {
            let _ = f.write_all(text.as_bytes());
        }
        previous(info);
    }));
}

/// Writes one line, with the time in front.
pub fn line(text: impl AsRef<str>) {
    if let Some(tx) = LOG.get() {
        let _ = tx.send(format_line(text.as_ref()));
    }
}

/// Writes one line, formatted: `log!("profile: {}", name)`.
#[macro_export]
macro_rules! log {
    ($($arg:tt)*) => {
        $crate::logfile::line(format!($($arg)*))
    };
}

fn format_line(text: &str) -> String {
    format!("{} {}\n", stamp(), text.replace(['\r', '\n'], " "))
}

/// The file, moved aside when it grows past MAX_BYTES.
struct Writer {
    path: PathBuf,
    file: Option<File>,
}

impl Writer {
    fn new(path: PathBuf) -> Writer {
        let file = open(&path);
        Writer { path, file }
    }

    fn write(&mut self, line: &str) {
        if self.file.as_ref().and_then(|f| f.metadata().ok()).is_some_and(|m| m.len() > MAX_BYTES) {
            self.file = None;
            let old = self.path.with_file_name(rotated_name(&self.path));
            let _ = std::fs::remove_file(&old);
            let _ = std::fs::rename(&self.path, &old);
            self.file = open(&self.path);
        }
        if self.file.is_none() {
            self.file = open(&self.path);
        }
        if let Some(f) = self.file.as_mut() {
            let _ = f.write_all(line.as_bytes());
        }
    }
}

fn rotated_name(path: &Path) -> String {
    let stem = path.file_stem().and_then(|s| s.to_str()).unwrap_or("log");
    let ext = path.extension().and_then(|s| s.to_str()).unwrap_or("txt");
    format!("{stem}.1.{ext}")
}

fn open(path: &Path) -> Option<File> {
    OpenOptions::new().create(true).append(true).open(path).ok()
}

/// The local time, to the millisecond.
fn stamp() -> String {
    #[cfg(windows)]
    {
        // SAFETY: fills in the structure it returns.
        let t = unsafe { windows::Win32::System::SystemInformation::GetLocalTime() };
        format!("{:04}-{:02}-{:02} {:02}:{:02}:{:02}.{:03}", t.wYear, t.wMonth, t.wDay, t.wHour, t.wMinute, t.wSecond, t.wMilliseconds)
    }
    #[cfg(not(windows))]
    {
        let d = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap_or_default();
        let (s, ms) = (d.as_secs(), d.subsec_millis());
        let (days, rest) = (s / 86400, s % 86400);
        // The date from the days since 1970-01-01 (Howard Hinnant's civil_from_days).
        let z = days as i64 + 719_468;
        let era = z.div_euclid(146_097);
        let doe = z - era * 146_097;
        let yoe = (doe - doe / 1460 + doe / 36524 - doe / 146_096) / 365;
        let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
        let mp = (5 * doy + 2) / 153;
        let day = doy - (153 * mp + 2) / 5 + 1;
        let month = if mp < 10 { mp + 3 } else { mp - 9 };
        let year = yoe + era * 400 + i64::from(month <= 2);
        format!("{year:04}-{month:02}-{day:02} {:02}:{:02}:{:02}.{ms:03} UTC", rest / 3600, rest / 60 % 60, rest % 60)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn lines_carry_the_time_and_the_file_is_moved_aside_when_full() {
        let l = format_line("profile: Keyboard:\narrow keys");
        // 2026-12-09 14:03:12.345 profile: Keyboard: arrow keys
        let s = l.as_bytes();
        assert!(s[4] == b'-' && s[7] == b'-' && s[10] == b' ' && s[13] == b':' && s[19] == b'.', "{l}");
        assert!(l.ends_with(" profile: Keyboard: arrow keys\n"), "one line each: {l:?}");

        let dir = std::env::temp_dir().join(format!("pctl-log-test-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("log.txt");
        let mut w = Writer::new(path.clone());
        w.write("first\n");
        let big = "x".repeat(999) + "\n";
        for _ in 0..1100 {
            w.write(&big);
        }
        w.write("after\n");
        let old = dir.join("log.1.txt");
        let old_text = std::fs::read_to_string(&old).unwrap();
        assert!(old_text.starts_with("first\n") && old_text.len() as u64 > MAX_BYTES);
        let new_text = std::fs::read_to_string(&path).unwrap();
        assert!(new_text.ends_with("after\n") && (new_text.len() as u64) < MAX_BYTES);
        // Filled again: the oldest goes.
        for _ in 0..1100 {
            w.write(&big);
        }
        w.write("last\n");
        assert!(!std::fs::read_to_string(&old).unwrap().starts_with("first"));
        assert_eq!(rotated_name(Path::new("C:/x/log.txt")), "log.1.txt");
        drop(w);
        let _ = std::fs::remove_dir_all(&dir);
    }
}
