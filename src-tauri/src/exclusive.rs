//! PSP-Controller, PSP-Projector and PSP-Connect each need the PSP's USB connection to
//! themselves, so PSP-Controller does not use the PSP while either of the others runs on this
//! computer. Each of them marks itself with a named mutex while it runs
//! ("PSP-Projector.SingleInstance", "PSP-Connect.SingleInstance"), and is also found by its
//! program's name. PSP-Controller marks itself the same way ("PSP-Controller.SingleInstance"),
//! for the others to look for.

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
    #[cfg(not(windows))]
    {
        Vec::new()
    }
}

/// PSP-Controller's own mark, held while the app runs.
pub struct Mark {
    #[cfg(windows)]
    _handle: Option<win::Handle>,
}

pub fn mark() -> Mark {
    Mark {
        #[cfg(windows)]
        _handle: win::create_mutex(OUR_MUTEX),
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
