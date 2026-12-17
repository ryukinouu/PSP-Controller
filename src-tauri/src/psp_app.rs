//! PSP-Controller's app on the PSP's memory stick (`PSP/GAME/PSPController`: EBOOT.PBP and
//! pctlusb.prx), kept up to date from the copy built into this program. While the PSP is in USB
//! mode its memory stick is a drive: an older PSP-Controller there is replaced by itself, and one
//! that is missing can be copied there from the window. Anything else in the folder is left
//! alone. build.rs takes the files from out/psp/PSPController, where tools/build-psp.sh puts them.

use std::io;
use std::path::{Path, PathBuf};

/// The app's folder on the memory stick.
pub const APP_DIR: &str = "PSP/GAME/PSPController";

/// The files built into this program, by their names in the app's folder, the app last: a copy
/// cut short leaves the old app, which is then replaced again. Empty if the PSP parts were not
/// built first.
pub const FILES: [(&str, &[u8]); 2] = [
    ("pctlusb.prx", include_bytes!(concat!(env!("OUT_DIR"), "/pctlusb.prx"))),
    ("EBOOT.PBP", include_bytes!(concat!(env!("OUT_DIR"), "/EBOOT.PBP"))),
];

/// The version of the app built into this program (0x00MMmmpp, as the PSP says it), if it has
/// the files.
pub fn built_in() -> Option<u32> {
    let [(_, prx), (_, eboot)] = FILES;
    if prx.starts_with(b"\x7fELF") {
        version_of(eboot)
    } else {
        None
    }
}

/// The version an EBOOT.PBP of PSP-Controller shows on its screen ("Raven Suite · 0.2.0"), as
/// 0x00MMmmpp; None for any other program.
pub fn version_of(eboot: &[u8]) -> Option<u32> {
    if !eboot.starts_with(b"\0PBP") {
        return None;
    }
    const MARK: &[u8] = "Raven Suite \u{b7} ".as_bytes();
    let mut from = 0;
    while let Some(at) = eboot[from..].windows(MARK.len()).position(|w| w == MARK) {
        let start = from + at + MARK.len();
        let digits: Vec<u8> = eboot[start..].iter().take(12).take_while(|b| b.is_ascii_digit() || **b == b'.').copied().collect();
        let parts: Option<Vec<u32>> = std::str::from_utf8(&digits).ok().and_then(|t| t.split('.').map(|p| p.parse().ok()).collect());
        if let Some([major, minor, patch]) = parts.as_deref() {
            if *major < 256 && *minor < 256 && *patch < 256 {
                return Some(major << 16 | minor << 8 | patch);
            }
        }
        from = start;
    }
    None
}

/// A version for people: 0x000200 is "0.2.0".
pub fn text(version: u32) -> String {
    format!("{}.{}.{}", (version >> 16) & 0xFF, (version >> 8) & 0xFF, version & 0xFF)
}

/// What is on a memory stick in the app's folder.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum There {
    Missing,
    /// PSP-Controller, this version.
    Version(u32),
    /// Some other program, or a file that cannot be read.
    Other,
}

pub fn look(root: &Path) -> There {
    match std::fs::read(app_file(root, "EBOOT.PBP")) {
        Ok(bytes) => version_of(&bytes).map_or(There::Other, There::Version),
        Err(e) if e.kind() == io::ErrorKind::NotFound => There::Missing,
        Err(_) => There::Other,
    }
}

fn app_file(root: &Path, name: &str) -> PathBuf {
    APP_DIR.split('/').fold(root.to_path_buf(), |path, part| path.join(part)).join(name)
}

/// What the program found on the PSP's memory stick in USB mode, and what it did there.
#[derive(Debug, Clone, PartialEq)]
pub enum Seen {
    /// No memory stick (yet: Windows gives it a drive a moment after the PSP turns USB mode on).
    Nothing,
    /// The stick has no PSP-Controller.
    Missing(PathBuf),
    /// PSP-Controller of this program's version or newer, or another program in its folder.
    LeftAlone(PathBuf),
    /// An older PSP-Controller was replaced.
    Updated { root: PathBuf, from: u32, to: u32 },
    /// Copied there from the window.
    Copied { root: PathBuf, to: u32 },
    Failed { root: PathBuf, error: String },
}

/// Writes `files` into the app's folder on `root`. Each goes to a new file beside the old one
/// first and then takes its place, so a cable pulled half-way leaves the old file, not half of
/// the new one.
pub fn copy(root: &Path, files: &[(&str, &[u8])]) -> io::Result<()> {
    use std::io::Write;
    for (name, bytes) in files {
        let path = app_file(root, name);
        if let Some(dir) = path.parent() {
            std::fs::create_dir_all(dir)?;
        }
        let new = path.with_file_name(format!("{name}.new"));
        let mut file = std::fs::File::create(&new)?;
        file.write_all(bytes)?;
        file.sync_all()?;
        drop(file);
        // A read-only file cannot be replaced.
        if let Ok(meta) = std::fs::metadata(&path) {
            let mut permissions = meta.permissions();
            if permissions.readonly() {
                #[allow(clippy::permissions_set_readonly_false)]
                permissions.set_readonly(false);
                let _ = std::fs::set_permissions(&path, permissions);
            }
        }
        if let Err(e) = std::fs::rename(&new, &path) {
            let _ = std::fs::remove_file(&new);
            return Err(e);
        }
        // The new name is on the stick, not only in the system's memory, before the PSP is
        // unplugged: Linux and macOS write a folder's changes when it suits them.
        #[cfg(unix)]
        if let Some(dir) = path.parent() {
            let _ = std::fs::File::open(dir).and_then(|d| d.sync_all());
        }
    }
    Ok(())
}

/// Keeps the app on `root` up to date with `files`, of version `ours`: an older PSP-Controller
/// is replaced, anything else is left as it is.
pub fn tend(root: &Path, ours: u32, files: &[(&str, &[u8])]) -> Seen {
    let root = root.to_path_buf();
    match look(&root) {
        There::Missing => Seen::Missing(root),
        There::Version(theirs) if theirs < ours => match copy(&root, files) {
            Ok(()) => Seen::Updated { root, from: theirs, to: ours },
            Err(e) => Seen::Failed { root, error: e.to_string() },
        },
        There::Version(_) | There::Other => Seen::LeftAlone(root),
    }
}

/// The stick to use of those found: the first with PSP-Controller on it, else the first.
pub fn pick(sticks: Vec<PathBuf>) -> Option<PathBuf> {
    sticks.iter().find(|root| look(root) != There::Missing).cloned().or_else(|| sticks.into_iter().next())
}

/// A memory stick has a PSP folder at its top.
fn looks_like_one(root: &Path) -> bool {
    root.join("PSP").is_dir()
}

/// The drives that are memory sticks right now. Network and disc drives are not asked: a dead
/// network drive would hold the search up for a long time.
#[cfg(windows)]
pub fn sticks() -> Vec<PathBuf> {
    use windows::core::HSTRING;
    use windows::Win32::Storage::FileSystem::GetDriveTypeW;
    // GetDriveTypeW's kinds: 1 no such drive, 4 network, 5 disc.
    (b'D'..=b'Z')
        .map(|letter| PathBuf::from(format!("{}:\\", letter as char)))
        // SAFETY: the string lives through the call.
        .filter(|root| !matches!(unsafe { GetDriveTypeW(&HSTRING::from(root.as_os_str())) }, 1 | 4 | 5))
        .filter(|root| looks_like_one(root))
        .collect()
}

/// The volumes that are memory sticks right now: on Linux the removable drives mounted under
/// /media, /run/media or /mnt, on macOS the local volumes in /Volumes (unix.rs). Network
/// shares are not asked.
#[cfg(unix)]
pub fn sticks() -> Vec<PathBuf> {
    crate::unix::volumes().into_iter().filter(|root| looks_like_one(root)).collect()
}

/// Where a stick is, for people: `D:` for a drive, else its folder.
pub fn place(root: &Path) -> String {
    let text = root.to_string_lossy();
    text.strip_suffix('\\').filter(|t| t.len() == 2 && t.ends_with(':')).map(str::to_string).unwrap_or_else(|| text.into_owned())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn eboot(version: &str) -> Vec<u8> {
        let mut bytes = b"\0PBP\x00\x00\x01\x00 PARAM.SFO PSP-Controller ".to_vec();
        bytes.extend_from_slice(format!("Raven Suite \u{b7} {version}\0 more").as_bytes());
        bytes
    }

    fn stick(name: &str) -> PathBuf {
        let root = std::env::temp_dir().join(format!("pctl-psp-app-{}-{name}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        std::fs::create_dir_all(root.join("PSP").join("GAME")).unwrap();
        root
    }

    fn put(root: &Path, name: &str, bytes: &[u8]) {
        let path = app_file(root, name);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(path, bytes).unwrap();
    }

    #[test]
    fn versions_are_read_from_the_app() {
        assert_eq!(version_of(&eboot("0.2.0")), Some(0x000200));
        assert_eq!(version_of(&eboot("1.12.3")), Some(0x010C03));
        assert_eq!(text(0x010C03), "1.12.3");
        // Not a PBP, no version, or not one PSP-Controller writes.
        assert_eq!(version_of(b"Raven Suite \xC2\xB7 0.2.0"), None);
        assert_eq!(version_of(b"\0PBP Raven Suite \xC2\xB7 Control"), None);
        assert_eq!(version_of(&eboot("0.2")), None);
        assert_eq!(version_of(&eboot("0.300.0")), None);
        // The first mark that has a version counts.
        let mut two = b"\0PBP Raven Suite \xC2\xB7 Pro ".to_vec();
        two.extend_from_slice(&eboot("0.1.1")[4..]);
        assert_eq!(version_of(&two), Some(0x000101));
    }

    #[test]
    fn the_built_in_app_is_this_version() {
        // Without the PSP parts built first (out/psp), the program has no app to copy.
        match built_in() {
            Some(v) => assert_eq!(text(v), env!("CARGO_PKG_VERSION")),
            None => assert!(FILES.iter().all(|(_, bytes)| bytes.is_empty()), "the built-in PSP files are not PSP-Controller's"),
        }
    }

    #[test]
    fn an_older_app_is_replaced() {
        let root = stick("older");
        put(&root, "EBOOT.PBP", &eboot("0.1.0"));
        put(&root, "pctlusb.prx", b"old module");
        let new = eboot("0.2.0");
        let files: [(&str, &[u8]); 2] = [("pctlusb.prx", b"new module"), ("EBOOT.PBP", &new)];
        assert_eq!(tend(&root, 0x000200, &files), Seen::Updated { root: root.clone(), from: 0x000100, to: 0x000200 });
        assert_eq!(std::fs::read(app_file(&root, "EBOOT.PBP")).unwrap(), new);
        assert_eq!(std::fs::read(app_file(&root, "pctlusb.prx")).unwrap(), b"new module");
        assert!(!app_file(&root, "EBOOT.PBP.new").exists());
        // Now it is this version: left alone.
        assert_eq!(tend(&root, 0x000200, &files), Seen::LeftAlone(root.clone()));
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn a_read_only_app_is_replaced_too() {
        let root = stick("read-only");
        put(&root, "EBOOT.PBP", &eboot("0.1.1"));
        let path = app_file(&root, "EBOOT.PBP");
        let mut permissions = std::fs::metadata(&path).unwrap().permissions();
        permissions.set_readonly(true);
        std::fs::set_permissions(&path, permissions).unwrap();
        let new = eboot("0.2.0");
        let files: [(&str, &[u8]); 1] = [("EBOOT.PBP", &new)];
        assert!(matches!(tend(&root, 0x000200, &files), Seen::Updated { from: 0x000101, .. }));
        assert_eq!(std::fs::read(&path).unwrap(), new);
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn newer_apps_and_other_programs_are_left_alone() {
        let files: [(&str, &[u8]); 1] = [("EBOOT.PBP", b"\0PBP Raven Suite \xC2\xB7 0.2.0")];
        let root = stick("newer");
        put(&root, "EBOOT.PBP", &eboot("0.3.0"));
        assert_eq!(tend(&root, 0x000200, &files), Seen::LeftAlone(root.clone()));
        assert_eq!(std::fs::read(app_file(&root, "EBOOT.PBP")).unwrap(), eboot("0.3.0"));
        put(&root, "EBOOT.PBP", b"\0PBP someone else's game");
        assert_eq!(tend(&root, 0x000200, &files), Seen::LeftAlone(root.clone()));
        assert_eq!(std::fs::read(app_file(&root, "EBOOT.PBP")).unwrap(), b"\0PBP someone else's game");
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn a_missing_app_is_only_copied_when_asked() {
        let root = stick("missing");
        let new = eboot("0.2.0");
        let files: [(&str, &[u8]); 2] = [("pctlusb.prx", b"module"), ("EBOOT.PBP", &new)];
        assert_eq!(tend(&root, 0x000200, &files), Seen::Missing(root.clone()));
        assert!(!root.join("PSP").join("GAME").join("PSPController").exists());
        copy(&root, &files).unwrap();
        assert_eq!(look(&root), There::Version(0x000200));
        assert_eq!(std::fs::read(app_file(&root, "pctlusb.prx")).unwrap(), b"module");
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn the_stick_with_the_app_is_picked() {
        let bare = stick("pick-bare");
        let with = stick("pick-with");
        put(&with, "EBOOT.PBP", &eboot("0.1.0"));
        assert_eq!(pick(vec![bare.clone(), with.clone()]), Some(with.clone()));
        assert_eq!(pick(vec![bare.clone()]), Some(bare.clone()));
        assert_eq!(pick(Vec::new()), None);
        assert!(looks_like_one(&bare));
        for root in [bare, with] {
            let _ = std::fs::remove_dir_all(root);
        }
    }

    #[test]
    fn places_are_drive_letters() {
        assert_eq!(place(Path::new("D:\\")), "D:");
        assert_eq!(place(Path::new("C:\\Users\\me\\stick")), "C:\\Users\\me\\stick");
    }
}
