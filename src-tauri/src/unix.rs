//! The few calls PSP-Controller makes itself on Linux and macOS that are not about keys, the
//! picture or the sound: the volumes that are mounted, starting a program of the system, and
//! the web view's settings.

use std::ffi::OsString;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

use crate::mounts;

/// The mounted volumes that may be memory sticks, from the mount table (the folders for them
/// looked into where there is none). Nothing here is asked anything yet.
#[cfg(not(target_os = "macos"))]
pub fn volumes() -> Vec<PathBuf> {
    let root = Path::new("/");
    match std::fs::read_to_string("/proc/self/mounts") {
        Ok(table) if !table.trim().is_empty() => mounts::from_table(root, &table),
        _ => {
            let user = std::env::var("USER").or_else(|_| std::env::var("LOGNAME")).ok();
            mounts::listed(root, user.as_deref())
        }
    }
}

/// The volumes in /Volumes that are on this Mac or plugged into it: network shares, which are
/// mounted there too, are left out, as is the start-up disk.
#[cfg(target_os = "macos")]
pub fn volumes() -> Vec<PathBuf> {
    let mut list: *mut libc::statfs = std::ptr::null_mut();
    // SAFETY: getmntinfo points `list` at an array of `count` statfs that the system owns; with
    // MNT_NOWAIT it answers from what it knows and asks no volume, so a share that is gone
    // cannot hold it up.
    let count = unsafe { libc::getmntinfo(&mut list, libc::MNT_NOWAIT) };
    if count <= 0 || list.is_null() {
        return mounts::volumes(Path::new("/"));
    }
    // SAFETY: as above; the array is read before anything else could change it.
    let all = unsafe { std::slice::from_raw_parts(list, count as usize) };
    let mut found: Vec<PathBuf> = all
        .iter()
        .filter(|stat| stat.f_flags & libc::MNT_LOCAL as u32 != 0)
        .filter_map(|stat| {
            let bytes: Vec<u8> = stat.f_mntonname.iter().take_while(|&&c| c != 0).map(|&c| c as u8).collect();
            let place = String::from_utf8_lossy(&bytes).into_owned();
            mounts::in_volumes(&place).then(|| PathBuf::from(place))
        })
        .collect();
    found.sort();
    found.dedup();
    found
}

/// A command for a program of the system, without what an AppImage sets for its own programs:
/// when the app runs from one, `APPDIR` is where it is unpacked, and paths into it are put
/// before the system's in `LD_LIBRARY_PATH`, `XDG_DATA_DIRS`, `GTK_PATH` and the like, which
/// the browser, the password prompt and udev's tools must not take over.
pub fn system_command(program: &str) -> Command {
    let mut command = Command::new(program);
    if let Some(appdir) = std::env::var("APPDIR").ok().filter(|dir| dir.len() > 1 && dir.starts_with('/')) {
        for (key, value) in outside_appdir(&appdir, std::env::vars_os()) {
            match value {
                Some(value) => command.env(key, value),
                None => command.env_remove(key),
            };
        }
    }
    command.stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null());
    command
}

/// The variables of `vars` that hold paths into `appdir`, each with what is left without them
/// (`None` where nothing is).
fn outside_appdir(appdir: &str, vars: impl Iterator<Item = (OsString, OsString)>) -> Vec<(OsString, Option<String>)> {
    vars.filter(|(key, value)| key != "APPDIR" && value.to_string_lossy().contains(appdir))
        .map(|(key, value)| {
            let value = value.to_string_lossy();
            let kept: Vec<&str> = value.split(':').filter(|part| !part.is_empty() && !part.starts_with(appdir)).collect();
            (key, (!kept.is_empty()).then(|| kept.join(":")))
        })
        .collect()
}

/// Opens an address with what the system opens it with: a page in the browser, a pane of
/// System Settings.
pub fn open_address(url: &str) -> Result<(), String> {
    let program = if cfg!(target_os = "macos") { "open" } else { "xdg-open" };
    system_command(program).arg(url).spawn().map(drop).map_err(|e| format!("Nothing could open {url} ({program}: {e})."))
}

/// Before the window is made: settings for the web view of Linux (WebKitGTK) that keep its
/// window from staying blank. Each is set only where it is not set already, so any can be
/// turned back on (`WEBKIT_DISABLE_DMABUF_RENDERER=0`).
///
/// - WebKitGTK draws through DMA-BUF buffers since 2.42. With NVIDIA's driver, in many virtual
///   machines and on some Wayland desktops that leaves the window blank or ends the app ("Error
///   71 (Protocol error) dispatching to Wayland display"). Drawing without them works on every
///   system and is plenty fast for this window, so it is off everywhere.
/// - With NVIDIA's own driver (it has /proc/driver/nvidia) the web view's compositing has also
///   been seen to leave the window blank, so that is off there too.
///
/// Nothing here picks X11 or Wayland: GTK takes the session's own (`GDK_BACKEND` chooses).
#[cfg(not(target_os = "macos"))]
pub fn prepare_web_view() {
    let nvidia = Path::new("/proc/driver/nvidia/version").exists();
    for (name, value, wanted) in [("WEBKIT_DISABLE_DMABUF_RENDERER", "1", true), ("WEBKIT_DISABLE_COMPOSITING_MODE", "1", nvidia)] {
        if wanted && std::env::var_os(name).is_none() {
            // Called first thing in main, before any other thread exists.
            std::env::set_var(name, value);
        }
    }
}

#[cfg(target_os = "macos")]
pub fn prepare_web_view() {}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn system_programs_do_not_get_the_appimages_paths() {
        let appdir = "/tmp/.mount_PSP-CoXy12";
        let vars = [
            ("APPDIR", appdir.to_string()),
            ("HOME", "/home/me".into()),
            ("LD_LIBRARY_PATH", format!("{appdir}/usr/lib:{appdir}/usr/lib/x86_64-linux-gnu")),
            ("XDG_DATA_DIRS", format!("{appdir}/usr/share:/usr/local/share:/usr/share")),
            ("GTK_PATH", format!("{appdir}/usr/lib/gtk-3.0")),
            ("PATH", format!("{appdir}/usr/bin:/usr/bin:/bin")),
        ];
        let changes = outside_appdir(appdir, vars.into_iter().map(|(key, value)| (OsString::from(key), OsString::from(value))));
        let changes: Vec<(&str, Option<&str>)> = changes.iter().map(|(key, value)| (key.to_str().unwrap(), value.as_deref())).collect();
        assert_eq!(
            changes,
            [("LD_LIBRARY_PATH", None), ("XDG_DATA_DIRS", Some("/usr/local/share:/usr/share")), ("GTK_PATH", None), ("PATH", Some("/usr/bin:/bin"))]
        );
    }
}
