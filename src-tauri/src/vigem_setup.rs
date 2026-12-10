//! Installs the ViGEmBus driver at the player's request ("Install ViGEmBus" in the window), for
//! the profiles that play a virtual Xbox controller.
//!
//! ViGEmBus (BSD-3-Clause, by Nefarius Software Solutions) is not part of PSP-Controller: the
//! button downloads its last release, 1.22.0, from its maker's GitHub page, checks that the file
//! is exactly that release (its SHA-256), and runs it as administrator without its wizard
//! (`/exenoui /qn /norestart`: Advanced Installer's switches). Windows asks the player first. The
//! engine looks for the driver every few seconds while a profile wants it, so it is found as soon
//! as the setup is done.

use std::path::{Path, PathBuf};

use sha2::{Digest, Sha256};

/// ViGEmBus 1.22.0's setup, as published by its maker.
pub const URL: &str = "https://github.com/nefarius/ViGEmBus/releases/download/v1.22.0/ViGEmBus_1.22.0_x64_x86_arm64.exe";
pub const FILE: &str = "ViGEmBus_1.22.0_x64_x86_arm64.exe";
pub const SIZE: u64 = 6_278_576;
pub const SHA256: &str = "89220a7865076b342892f98865f3499fb7c4cfd673159e89d352c360fd014c6a";

/// The setup's switches: no wizard, no restart of its own.
pub const SWITCHES: &str = "/exenoui /qn /norestart";

/// What a run of the setup came to, for the window.
#[derive(Debug, PartialEq, Eq)]
pub enum Outcome {
    Installed,
    /// Installed; Windows wants a restart before the driver works.
    Restart,
    /// The player said no to Windows' question, or cancelled the setup.
    Refused,
    Failed(String),
}

impl Outcome {
    /// The message the window shows. One that starts "ViGEmBus is installed" is good news.
    pub fn message(&self) -> String {
        match self {
            Outcome::Installed => "ViGEmBus is installed. PSP-Controller plugs in the virtual controller while you play.".into(),
            Outcome::Restart => "ViGEmBus is installed. Restart the PC before you play: Windows wants a restart first.".into(),
            Outcome::Refused => "ViGEmBus was not installed: Windows' question was answered No.".into(),
            Outcome::Failed(why) => format!("ViGEmBus could not be installed: {why}"),
        }
    }
}

/// The setup's exit code as an outcome (Windows Installer's codes; 1223 is Windows' own
/// "cancelled", when the question is answered No).
pub fn outcome(code: u32) -> Outcome {
    match code {
        0 => Outcome::Installed,
        3010 | 1641 => Outcome::Restart,
        1223 | 1602 => Outcome::Refused,
        1618 => Outcome::Failed("another setup is running. Wait for it to end, then try again.".into()),
        code => Outcome::Failed(format!("its setup ended with code {code}.")),
    }
}

/// The file's SHA-256, in lower-case hex.
pub fn sha256_hex(bytes: &[u8]) -> String {
    Sha256::digest(bytes).iter().map(|b| format!("{b:02x}")).collect()
}

/// Whether the file at `path` is ViGEmBus 1.22.0's setup, byte for byte.
pub fn is_the_setup(path: &Path) -> bool {
    match std::fs::metadata(path) {
        Ok(m) if m.len() == SIZE => std::fs::read(path).map(|b| sha256_hex(&b) == SHA256).unwrap_or(false),
        _ => false,
    }
}

/// Downloads the setup into `dir` (or finds it there from an earlier time) and checks it.
/// `get` writes the URL's content to a file.
pub fn fetch(dir: &Path, get: impl FnOnce(&str, &Path) -> Result<(), String>) -> Result<PathBuf, String> {
    let path = dir.join(FILE);
    if is_the_setup(&path) {
        return Ok(path);
    }
    std::fs::create_dir_all(dir).map_err(|e| format!("its folder could not be made ({e})."))?;
    let part = dir.join(format!("{FILE}.part"));
    let _ = std::fs::remove_file(&part);
    let got = get(URL, &part);
    let checked = got.and_then(|()| {
        if is_the_setup(&part) {
            Ok(())
        } else {
            Err("the download is not ViGEmBus 1.22.0's setup (its checksum differs), so it was not run.".into())
        }
    });
    if let Err(e) = checked {
        let _ = std::fs::remove_file(&part);
        return Err(e);
    }
    let _ = std::fs::remove_file(&path);
    std::fs::rename(&part, &path).map_err(|e| format!("the download could not be kept ({e})."))?;
    Ok(path)
}

#[cfg(windows)]
pub use self::win::{download, run};

#[cfg(windows)]
mod win {
    use std::path::Path;

    use windows::core::{HSTRING, PCWSTR};
    use windows::Win32::Foundation::{CloseHandle, GetLastError, HWND, WAIT_OBJECT_0};
    use windows::Win32::System::Com::Urlmon::URLDownloadToFileW;
    use windows::Win32::System::Com::IBindStatusCallback;
    use windows::Win32::System::Threading::{GetExitCodeProcess, WaitForSingleObject, INFINITE};
    use windows::Win32::UI::Shell::{ShellExecuteExW, SEE_MASK_NOASYNC, SEE_MASK_NOCLOSEPROCESS, SHELLEXECUTEINFOW};
    use windows::Win32::UI::WindowsAndMessaging::SW_HIDE;

    /// Writes the URL's content to `to`, through Windows' own downloader (its proxy settings).
    pub fn download(url: &str, to: &Path) -> Result<(), String> {
        // SAFETY: the strings live through the call; no caller object and no progress callback.
        unsafe {
            URLDownloadToFileW(
                None::<&windows::core::IUnknown>,
                &HSTRING::from(url),
                &HSTRING::from(to.as_os_str()),
                0,
                None::<&IBindStatusCallback>,
            )
        }
        .map_err(|e| format!("the download did not work ({}). Check the internet connection and try again.", e.message()))
    }

    /// Runs the setup as administrator (Windows asks first) and waits for it: its exit code, or
    /// Windows' error when it could not be started (1223 when the question was answered No).
    pub fn run(setup: &Path, owner: Option<isize>) -> u32 {
        let file = HSTRING::from(setup.as_os_str());
        let verb = HSTRING::from("runas");
        let args = HSTRING::from(super::SWITCHES);
        let mut sei = SHELLEXECUTEINFOW {
            cbSize: std::mem::size_of::<SHELLEXECUTEINFOW>() as u32,
            fMask: SEE_MASK_NOCLOSEPROCESS | SEE_MASK_NOASYNC,
            hwnd: owner.map(|h| HWND(h as *mut _)).unwrap_or_default(),
            lpVerb: PCWSTR(verb.as_ptr()),
            lpFile: PCWSTR(file.as_ptr()),
            lpParameters: PCWSTR(args.as_ptr()),
            nShow: SW_HIDE.0,
            ..Default::default()
        };
        // SAFETY: the strings live through the call; the process handle is closed below.
        unsafe {
            if ShellExecuteExW(&mut sei).is_err() || sei.hProcess.is_invalid() {
                return GetLastError().0;
            }
            let mut code = 1603u32;
            if WaitForSingleObject(sei.hProcess, INFINITE) == WAIT_OBJECT_0 {
                let _ = GetExitCodeProcess(sei.hProcess, &mut code);
            }
            let _ = CloseHandle(sei.hProcess);
            code
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn exit_codes_become_outcomes() {
        assert_eq!(outcome(0), Outcome::Installed);
        assert_eq!(outcome(3010), Outcome::Restart);
        assert_eq!(outcome(1641), Outcome::Restart);
        assert_eq!(outcome(1223), Outcome::Refused);
        assert_eq!(outcome(1602), Outcome::Refused);
        assert!(matches!(outcome(1603), Outcome::Failed(why) if why.contains("1603")));
        assert!(Outcome::Installed.message().starts_with("ViGEmBus is installed"));
        assert!(Outcome::Restart.message().starts_with("ViGEmBus is installed"));
        assert!(!Outcome::Refused.message().starts_with("ViGEmBus is installed"));
    }

    #[test]
    fn the_checksum_is_sha256() {
        // SHA-256 of "abc" (FIPS 180-2's example)
        assert_eq!(sha256_hex(b"abc"), "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad");
        assert_eq!(SHA256.len(), 64);
    }

    #[test]
    fn a_download_that_is_not_the_setup_is_thrown_away() {
        let dir = std::env::temp_dir().join(format!("pctl-vigem-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let mut asked = String::new();
        let got = fetch(&dir, |url, to| {
            asked = url.to_string();
            std::fs::write(to, b"not the setup").map_err(|e| e.to_string())
        });
        assert_eq!(asked, URL);
        assert!(matches!(got, Err(why) if why.contains("checksum")));
        assert!(!dir.join(FILE).exists() && !dir.join(format!("{FILE}.part")).exists());

        let failed = fetch(&dir, |_, _| Err("offline".into()));
        assert_eq!(failed, Err("offline".into()));
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// Downloads the real setup from GitHub and checks it (not run). `cargo test -- --ignored`
    #[test]
    #[ignore]
    #[cfg(windows)]
    fn the_real_setup_downloads_and_checks_out() {
        let dir = std::env::temp_dir().join(format!("pctl-vigem-real-{}", std::process::id()));
        let path = fetch(&dir, download).expect("downloaded");
        assert!(is_the_setup(&path));
        let _ = std::fs::remove_dir_all(&dir);
    }
}
