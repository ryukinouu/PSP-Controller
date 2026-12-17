//! What the system has to allow before PSP-Controller can do its work there, and the one
//! action the window offers for each.
//!
//! * Windows: nothing here (the PSP's driver has its own setup, driver.rs).
//! * Linux: an ordinary user may open neither the PSP's USB device nor /dev/uinput, through
//!   which the keys are pressed. One udev rules file allows both for the person at the
//!   computer; it is shared with PSP-Projector and PSP-Connect, which write the same file. The
//!   action installs it with one password prompt (pkexec), has udev read it and apply it to
//!   the devices that are there.
//! * macOS: pressing keys needs Accessibility, the picture and the sound need Screen
//!   Recording. Both are switched on by the person in System Settings; the action opens the
//!   right pane. macOS ties them to the app's signature, which is new with each update, so
//!   they have to be given again then.

use serde::Serialize;

/// Something the system has not allowed yet: what to tell the person, and what the button
/// that asks for it says (empty: there is nothing the app can do about it).
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Need {
    pub id: &'static str,
    pub text: String,
    pub action: &'static str,
}

/// What the engine knows that decides them.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Wanted {
    /// The PSP is on the cable with PSP-Controller started, and the system refused to open it.
    pub usb_refused: bool,
    /// A window's or the screen's picture or sound is to go to the PSP.
    pub picture_or_sound: bool,
}

/// Where the rules file goes.
pub const RULES_PATH: &str = "/etc/udev/rules.d/70-raven-suite-psp.rules";

/// The rules file, the same in the three apps that use the PSP over USB. Before 73 in udev's
/// order, where the "uaccess" tag is acted on.
pub const RULES: &str = r#"# Raven Suite: lets the person at this computer use a PSP over USB (PSP-Projector, PSP-Connect,
# PSP-Controller), and lets PSP-Controller make its virtual keyboard, mouse and controller.
SUBSYSTEM=="usb", ATTR{idVendor}=="054c", ATTR{idProduct}=="01c9", TAG+="uaccess"
SUBSYSTEM=="usb", ATTR{idVendor}=="054c", ATTR{idProduct}=="c0de", TAG+="uaccess"
SUBSYSTEM=="usb", ATTR{idVendor}=="054c", ATTR{idProduct}=="c0df", TAG+="uaccess"
SUBSYSTEM=="usb", ATTR{idVendor}=="054c", ATTR{idProduct}=="c0e0", TAG+="uaccess"
SUBSYSTEM=="usb", ATTR{idVendor}=="054c", ATTR{idProduct}=="c0c1", TAG+="uaccess"
KERNEL=="uinput", SUBSYSTEM=="misc", TAG+="uaccess", OPTIONS+="static_node=uinput"
"#;

/// What is still to be allowed, looked at now.
pub fn needs(wanted: Wanted) -> Vec<Need> {
    #[cfg(target_os = "linux")]
    {
        linux::needs(wanted)
    }
    #[cfg(target_os = "macos")]
    {
        mac::needs(wanted)
    }
    #[cfg(not(any(target_os = "linux", target_os = "macos")))]
    {
        let _ = wanted;
        Vec::new()
    }
}

/// Asks for what `id` names; the sentence to show. This may wait for the person (a password
/// prompt), so it is called from a thread of its own.
pub fn allow(id: &str) -> Result<String, String> {
    #[cfg(target_os = "linux")]
    {
        linux::allow(id)
    }
    #[cfg(target_os = "macos")]
    {
        mac::allow(id)
    }
    #[cfg(not(any(target_os = "linux", target_os = "macos")))]
    {
        Err(format!("There is nothing to allow on this system ({id})."))
    }
}

#[cfg(target_os = "linux")]
mod linux {
    use super::{Need, Wanted, RULES, RULES_PATH};
    use crate::input::{uinput_access, UinputAccess};
    use crate::unix::system_command;

    pub fn needs(wanted: Wanted) -> Vec<Need> {
        let uinput = uinput_access();
        if !wanted.usb_refused && uinput == UinputAccess::Open {
            return Vec::new();
        }
        let what = match (wanted.usb_refused, uinput) {
            (true, UinputAccess::Open) => "Linux lets only the administrator talk to the PSP over USB.",
            (false, UinputAccess::Refused) => "Linux lets only the administrator make the virtual keyboard, mouse and controller that press the game's keys.",
            (false, _) => "This system's /dev/uinput, through which PSP-Controller presses the game's keys, is not there: its uinput module is not loaded.",
            (true, _) => "Linux lets only the administrator talk to the PSP over USB and make the virtual keyboard, mouse and controller that press the game's keys.",
        };
        vec![Need {
            id: "rules",
            text: format!("{what} Allow it once for the person at this computer: the system asks for the administrator's password."),
            action: "Allow it",
        }]
    }

    /// What runs as the administrator: the file is written from the text handed over as an
    /// argument (nothing is read from a place another program could change), udev reads its
    /// rules again, the uinput module is loaded so that it has a device to apply them to, and
    /// the devices that are there are gone through again.
    const SCRIPT: &str = r#"set -e
umask 022
printf '%s' "$1" > "$2"
udevadm control --reload-rules || true
modprobe uinput 2>/dev/null || true
udevadm trigger --action=change --subsystem-match=usb --attr-match=idVendor=054c || true
udevadm trigger --action=change --subsystem-match=misc --sysname-match=uinput || true
udevadm settle --timeout=5 || true
"#;

    pub fn allow(id: &str) -> Result<String, String> {
        if id != "rules" {
            return Err(format!("There is nothing to allow under that name ({id})."));
        }
        let status = system_command("pkexec").args(["/bin/sh", "-c", SCRIPT, "sh", RULES, RULES_PATH]).status().map_err(|e| {
            format!(
                "This system has no pkexec to ask for the administrator's password with ({e}). As the administrator, put the rules from PSP-Controller's README into {RULES_PATH}, then run: udevadm control --reload-rules && udevadm trigger"
            )
        })?;
        crate::log!("the udev rules: pkexec ended with {status}");
        match status.code() {
            Some(0) => {}
            // pkexec's own: 126 the prompt was closed, 127 not allowed.
            Some(126 | 127) => return Err("Nothing was changed: the password prompt was closed or refused.".into()),
            _ => return Err(format!("The rules could not be put in place ({status}). Nothing else was changed.")),
        }
        let usb = !crate::usb::refused();
        let uinput = uinput_access() == UinputAccess::Open;
        if usb && uinput {
            Ok("Allowed: PSP-Controller may use the PSP and press the game's keys from now on.".into())
        } else {
            let (what, then) = match (usb, uinput) {
                (false, true) => ("the PSP", "Unplug the PSP and plug it in again, or log out and in."),
                (true, false) => ("/dev/uinput", "Log out and in, or start the computer again."),
                _ => ("the PSP and /dev/uinput", "Unplug the PSP and plug it in again, or log out and in."),
            };
            Err(format!(
                "The rules are in place ({RULES_PATH}), but this system still refuses {what}. {then} A system without systemd-logind or elogind does not act on such a rule."
            ))
        }
    }
}

#[cfg(target_os = "macos")]
mod mac {
    use super::{Need, Wanted};

    const AGAIN: &str = "macOS asks for this again after each update of PSP-Controller.";

    pub fn needs(wanted: Wanted) -> Vec<Need> {
        let mut needs = Vec::new();
        if !crate::input::accessibility_allowed() {
            needs.push(Need {
                id: "accessibility",
                text: format!(
                    "macOS lets PSP-Controller press keys and move the mouse only once it is switched on in System Settings, under Privacy & Security, Accessibility. {AGAIN}"
                ),
                action: "Open Settings",
            });
        }
        if wanted.picture_or_sound && !crate::capture::screen_recording_allowed() {
            needs.push(Need {
                id: "screen",
                text: format!(
                    "macOS lets PSP-Controller see the game's window and hear its sound only once it is switched on in System Settings, under Privacy & Security, Screen & System Audio Recording, and PSP-Controller is started again. {AGAIN}"
                ),
                action: "Open Settings",
            });
        }
        needs
    }

    pub fn allow(id: &str) -> Result<String, String> {
        let pane = match id {
            "accessibility" => {
                crate::input::ask_for_accessibility();
                "Privacy_Accessibility"
            }
            "screen" => {
                crate::capture::ask_for_screen_recording();
                "Privacy_ScreenCapture"
            }
            _ => return Err(format!("There is nothing to allow under that name ({id}).")),
        };
        crate::unix::open_address(&format!("x-apple.systempreferences:com.apple.preference.security?{pane}"))?;
        Ok(match id {
            "screen" => "Switch PSP-Controller on in the list that opened, then quit PSP-Controller and open it again.".into(),
            _ => "Switch PSP-Controller on in the list that opened.".into(),
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::proto;

    /// The file names every USB ID the three apps' PSP sides show, this app's among them, and
    /// uinput; udev acts on the "uaccess" tag in a file that sorts before 73.
    #[test]
    fn the_rules_file_is_the_one_the_three_apps_share() {
        let lines: Vec<&str> = RULES.lines().collect();
        assert_eq!(lines.len(), 8);
        assert!(lines[..2].iter().all(|l| l.starts_with("# ")));
        let ids: Vec<u16> = [&[proto::PID_PROJECTOR][..], &proto::PID_CONNECT[..], &[proto::USB_PID]].concat();
        assert_eq!(ids, [0x01C9, 0xC0DE, 0xC0DF, 0xC0E0, 0xC0C1]);
        for (line, id) in lines[2..7].iter().zip(ids) {
            assert_eq!(*line, format!(r#"SUBSYSTEM=="usb", ATTR{{idVendor}}=="{:04x}", ATTR{{idProduct}}=="{id:04x}", TAG+="uaccess""#, proto::USB_VID));
        }
        assert_eq!(lines[7], r#"KERNEL=="uinput", SUBSYSTEM=="misc", TAG+="uaccess", OPTIONS+="static_node=uinput""#);
        assert!(RULES.ends_with("uinput\"\n") && !RULES.contains('\r'));
        assert_eq!(RULES_PATH, "/etc/udev/rules.d/70-raven-suite-psp.rules");
        assert!(needs(Wanted::default()).iter().all(|n| !n.text.is_empty()));
    }
}
