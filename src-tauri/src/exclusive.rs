//! PSP-Controller, PSP-Projector and PSP-Connect each need the PSP's USB connection to
//! themselves, so PSP-Controller does not use the PSP while either of the others runs on this
//! computer. Each of them marks itself with a named mutex while it runs
//! ("PSP-Projector.SingleInstance", "PSP-Connect.SingleInstance"), and is also found by its
//! program's name. PSP-Controller marks itself the same way ("PSP-Controller.SingleInstance"),
//! for the others to look for.
//!
//! On Linux and macOS the mark is a lock file: each app holds an exclusive lock (flock) on
//! `PSP-Projector.lock`, `PSP-Connect.lock` or `PSP-Controller.lock` while it runs, in
//! `$XDG_RUNTIME_DIR/raven-suite/` on Linux and `$TMPDIR/raven-suite/` on macOS
//! (`/tmp/raven-suite-<uid>/` where neither is set). The lock goes when its program ends,
//! however it ends; the file may stay.

/// The other apps: the name shown, their mutex, their programs (lower case).
pub const OTHERS: &[(&str, &str, &[&str])] = &[
    ("PSP-Projector", "PSP-Projector.SingleInstance", &["psp-projector.exe"]),
    ("PSP-Connect", "PSP-Connect.SingleInstance", &["psp-connect.exe", "pspconnect.exe", "pspconnect-usbtest.exe"]),
];

pub const OUR_MUTEX: &str = "PSP-Controller.SingleInstance";

/// Which of the other apps run, from the programs running (`programs`, any case) and whether
/// each one's mutex exists (`marked`, in the order of OTHERS).
pub fn others_running(programs: &[String], marked: &[bool]) -> Vec<&'static str> {
    OTHERS
        .iter()
        .enumerate()
        .filter(|(i, (_, _, exes))| marked.get(*i).copied().unwrap_or(false) || programs.iter().any(|p| exes.contains(&p.to_lowercase().as_str())))
        .map(|(_, (name, _, _))| *name)
        .collect()
}

/// The sentence the window and the PSP show.
pub fn refusal(others: &[&str]) -> String {
    match others {
        [] => String::new(),
        [one] => format!("{one} is running. PSP-Controller cannot use the PSP at the same time: close {one} to go on."),
        _ => "PSP-Projector and PSP-Connect are running. PSP-Controller cannot use the PSP at the same time: close them to go on.".into(),
    }
}

/// Looks now (Windows: the mutexes and the process list).
pub fn check() -> Vec<&'static str> {
    #[cfg(windows)]
    {
        let marked: Vec<bool> = OTHERS.iter().map(|(_, mutex, _)| win::mutex_exists(mutex)).collect();
        others_running(&win::programs(), &marked)
    }
    #[cfg(unix)]
    {
        let dir = unix::folder();
        let marked: Vec<bool> = OTHERS.iter().map(|(name, _, _)| unix::held(&dir.join(format!("{name}.lock")))).collect();
        others_running(&[], &marked)
    }
}

/// PSP-Controller's own mark, held while the app runs.
pub struct Mark {
    #[cfg(windows)]
    _handle: Option<win::Handle>,
    #[cfg(unix)]
    _file: Option<std::fs::File>,
}

pub fn mark() -> Mark {
    Mark {
        #[cfg(windows)]
        _handle: win::create_mutex(OUR_MUTEX),
        #[cfg(unix)]
        _file: unix::hold(&unix::folder().join(unix::OUR_FILE)),
    }
}

#[cfg(unix)]
mod unix {
    use std::fs::File;
    use std::os::fd::AsRawFd;
    use std::os::unix::fs::{DirBuilderExt, OpenOptionsExt};
    use std::path::{Path, PathBuf};

    pub const OUR_FILE: &str = "PSP-Controller.lock";

    /// Where the lock files are, from what the system sets (`runtime`: XDG_RUNTIME_DIR on
    /// Linux, TMPDIR on macOS), else in /tmp by the account's number (its uid).
    pub fn folder_from(runtime: Option<PathBuf>, uid: u32) -> PathBuf {
        match runtime.filter(|dir| dir.is_absolute()) {
            Some(dir) => dir.join("raven-suite"),
            None => PathBuf::from(format!("/tmp/raven-suite-{uid}")),
        }
    }

    pub fn folder() -> PathBuf {
        let name = if cfg!(target_os = "macos") { "TMPDIR" } else { "XDG_RUNTIME_DIR" };
        // SAFETY: getuid only returns the account's number.
        folder_from(std::env::var_os(name).map(PathBuf::from), unsafe { libc::getuid() })
    }

    fn lock(file: &File, how: libc::c_int) -> bool {
        // SAFETY: a lock on a file this function's caller holds open; nothing waits (LOCK_NB).
        unsafe { libc::flock(file.as_raw_fd(), how | libc::LOCK_NB) == 0 }
    }

    /// Takes the lock on `path` and keeps it while the file is held. The other apps look at it
    /// for a moment now and then, so a refusal is tried again a few times; None if another
    /// program really holds it, or the file cannot be made.
    pub fn hold(path: &Path) -> Option<File> {
        if let Some(dir) = path.parent() {
            // The folder is this account's own.
            let _ = std::fs::DirBuilder::new().recursive(true).mode(0o700).create(dir);
        }
        let file = std::fs::OpenOptions::new().read(true).write(true).create(true).truncate(false).mode(0o600).open(path).ok()?;
        for _ in 0..10 {
            if lock(&file, libc::LOCK_EX) {
                return Some(file);
            }
            std::thread::sleep(std::time::Duration::from_millis(20));
        }
        None
    }

    /// Whether a program holds the lock on `path` right now. A shared lock is asked for and
    /// let go at once: it is refused exactly while another program holds the exclusive one.
    pub fn held(path: &Path) -> bool {
        let Ok(file) = File::open(path) else { return false };
        if lock(&file, libc::LOCK_SH) {
            // SAFETY: lets go of the lock just taken on the file held here.
            unsafe { libc::flock(file.as_raw_fd(), libc::LOCK_UN) };
            return false;
        }
        std::io::Error::last_os_error().raw_os_error() == Some(libc::EWOULDBLOCK)
    }

    #[cfg(test)]
    mod tests {
        use super::*;

        #[test]
        fn the_lock_files_are_where_the_three_apps_look() {
            assert_eq!(folder_from(Some("/run/user/1000".into()), 1000), Path::new("/run/user/1000/raven-suite"));
            assert_eq!(folder_from(Some("/var/folders/ab/T/".into()), 501), Path::new("/var/folders/ab/T/raven-suite"));
            assert_eq!(folder_from(None, 1000), Path::new("/tmp/raven-suite-1000"));
            assert_eq!(folder_from(Some("relative".into()), 7), Path::new("/tmp/raven-suite-7"));
            assert_eq!(OUR_FILE, "PSP-Controller.lock");
            assert!(folder().is_absolute());
        }

        #[test]
        fn a_lock_is_seen_while_it_is_held_and_gone_with_its_holder() {
            let dir = std::env::temp_dir().join(format!("pctl-locks-{}", std::process::id()));
            let _ = std::fs::remove_dir_all(&dir);
            let path = dir.join("PSP-Projector.lock");
            assert!(!held(&path), "no file, no lock");
            let ours = hold(&path).expect("the lock is free");
            assert!(held(&path));
            assert!(hold(&path).is_none(), "a second holder is refused");
            drop(ours);
            assert!(!held(&path), "the file stays, the lock is gone");
            assert!(path.exists());
            let again = hold(&path).expect("free again");
            drop(again);
            std::fs::remove_dir_all(dir).unwrap();
        }
    }
}

#[cfg(windows)]
mod win {
    use windows::core::HSTRING;
    use windows::Win32::Foundation::{CloseHandle, HANDLE};
    use windows::Win32::System::Diagnostics::ToolHelp::{CreateToolhelp32Snapshot, Process32FirstW, Process32NextW, PROCESSENTRY32W, TH32CS_SNAPPROCESS};
    use windows::Win32::System::Threading::{CreateMutexW, OpenMutexW, SYNCHRONIZATION_SYNCHRONIZE};

    pub struct Handle(HANDLE);

    impl Drop for Handle {
        fn drop(&mut self) {
            // SAFETY: a handle this module opened.
            unsafe {
                let _ = CloseHandle(self.0);
            }
        }
    }

    pub fn mutex_exists(name: &str) -> bool {
        // SAFETY: the name is a valid string for the call; the handle is closed at once.
        match unsafe { OpenMutexW(SYNCHRONIZATION_SYNCHRONIZE, false, &HSTRING::from(name)) } {
            Ok(h) => {
                drop(Handle(h));
                true
            }
            // Access denied still means it exists (made by a program running as administrator).
            Err(e) => e.code().0 as u32 == 0x8007_0005,
        }
    }

    pub fn create_mutex(name: &str) -> Option<Handle> {
        // SAFETY: as above; the handle is kept open while the app runs.
        unsafe { CreateMutexW(None, false, &HSTRING::from(name)) }.ok().map(Handle)
    }

    /// The names of the programs running.
    pub fn programs() -> Vec<String> {
        let mut out = Vec::new();
        // SAFETY: the snapshot is closed below; the entry's size is set as the calls require.
        unsafe {
            let Ok(snap) = CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0) else { return out };
            let snap = Handle(snap);
            let mut e = PROCESSENTRY32W { dwSize: std::mem::size_of::<PROCESSENTRY32W>() as u32, ..Default::default() };
            let mut ok = Process32FirstW(snap.0, &mut e).is_ok();
            while ok {
                let end = e.szExeFile.iter().position(|&c| c == 0).unwrap_or(e.szExeFile.len());
                out.push(String::from_utf16_lossy(&e.szExeFile[..end]));
                ok = Process32NextW(snap.0, &mut e).is_ok();
            }
        }
        out
    }

    #[cfg(test)]
    mod tests {
        #[test]
        fn our_own_process_is_listed_and_a_new_mutex_is_found() {
            let me = std::env::current_exe().unwrap();
            let name = me.file_name().unwrap().to_string_lossy().to_string();
            assert!(super::programs().iter().any(|p| p.eq_ignore_ascii_case(&name)));
            let unique = format!("PSP-Controller.Test.{}", std::process::id());
            assert!(!super::mutex_exists(&unique));
            let held = super::create_mutex(&unique).unwrap();
            assert!(super::mutex_exists(&unique));
            drop(held);
            assert!(!super::mutex_exists(&unique));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_other_apps_are_found_by_program_or_mark() {
        let none: Vec<String> = vec!["explorer.exe".into(), "Game.exe".into()];
        assert!(others_running(&none, &[false, false]).is_empty());
        let projector: Vec<String> = vec!["PSP-Projector.exe".into()];
        assert_eq!(others_running(&projector, &[false, false]), ["PSP-Projector"]);
        assert_eq!(others_running(&none, &[false, true]), ["PSP-Connect"]);
        let both: Vec<String> = vec!["pspconnect.exe".into(), "psp-projector.EXE".into()];
        assert_eq!(others_running(&both, &[false, false]), ["PSP-Projector", "PSP-Connect"]);
        assert!(refusal(&["PSP-Connect"]).contains("close PSP-Connect"));
        assert!(refusal(&[]).is_empty());
    }
}
