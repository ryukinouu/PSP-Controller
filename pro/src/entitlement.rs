// Part of PSP-Controller Pro. Copyright (C) 2026 Mahir Hassan. Licensed under GPL-3.0-or-later (see LICENSE).

//! Raven Suite Pro, as PSP-Controller sees it: whether this PC's entitlement unlocks Downscaling.
//!
//! The hub (Raven Suite) keeps the entitlement, a note signed by Raven Suite's licence service,
//! in `%APPDATA%\Raven Suite\entitlement.json`; this module reads that file and checks it as
//! raven-suite's `docs/entitlement.md` says. PSP-Controller never goes online for it and never
//! writes the file. Anything wrong with it, of any kind, leaves Downscaling locked, silently:
//! the window says what Pro is and where it is switched on.
//!
//! This file is a part of `src-tauri/src/edition.rs` (its module `entitlement`): the engine
//! asks `Lookout` once a second, and tells the window what it answers.

use std::path::PathBuf;
use std::time::{Instant, SystemTime, UNIX_EPOCH};

use base64::engine::general_purpose::URL_SAFE_NO_PAD;
use base64::Engine as _;
use ed25519_dalek::{Signature, VerifyingKey};
use serde_json::Value;
use sha2::{Digest, Sha256};

use super::ProStatus;

/// The licence service's public key (Ed25519, the raw 32 bytes). Built in on purpose: whoever
/// could change it could sign their own entitlement.
pub const PUBLIC_KEY: [u8; 32] = [
    0x51, 0x98, 0x72, 0x08, 0xfe, 0x22, 0x04, 0xcf, 0x9e, 0x38, 0xab, 0x04, 0xa2, 0xed, 0xda, 0x24,
    0xd7, 0xe1, 0xdf, 0x63, 0xea, 0x1e, 0x1c, 0x25, 0x4e, 0x83, 0x72, 0x7a, 0x27, 0x28, 0xef, 0xfe,
];

/// PSP-Controller's Pro feature: Downscaling (downscaling.rs, `Filter::Downscaling`).
pub const DOWNSCALING: &str = "control.downscaling";

const DAY: u64 = 24 * 60 * 60;

/// How Pro stands on this PC, for the window's words.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Standing {
    /// No entitlement: Pro was never switched on here (or was taken off).
    #[default]
    None,
    /// A good entitlement.
    On,
    /// It was good, but the hub has not renewed it for 30 days.
    Expired,
    /// There is one, but it does not count here: made for another PC, not signed by the
    /// service, a format this version does not read, or the PC's clock is far behind.
    Unconfirmed,
}

/// What the entitlement allows now.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Pro {
    pub standing: Standing,
    /// The features it unlocks (empty unless `standing` is `On`).
    pub features: Vec<String>,
}

impl Pro {
    pub fn unlocks(&self, feature: &str) -> bool {
        self.standing == Standing::On && self.features.iter().any(|f| f == feature)
    }

    /// What the window is told (its `ProStanding` names the standings the same way).
    pub fn status(&self) -> ProStatus {
        let standing = match self.standing {
            Standing::None => "none",
            Standing::On => "on",
            Standing::Expired => "expired",
            Standing::Unconfirmed => "unconfirmed",
        };
        ProStatus { build: true, standing, downscaling: self.unlocks(DOWNSCALING) }
    }
}

/// The engine's look at Raven Suite Pro: the entitlement's `Watch`, and a line in the log
/// whenever Pro was switched on or off, renewed without or with Downscaling, or has expired.
#[derive(Default)]
pub struct Lookout {
    watch: Watch,
    last: Pro,
}

impl Lookout {
    pub fn new() -> Lookout {
        Lookout::default()
    }

    pub fn look(&mut self) -> ProStatus {
        let pro = self.watch.get().clone();
        if pro != self.last {
            let sharp = pro.unlocks(DOWNSCALING);
            match pro.standing {
                Standing::On => crate::log!("Raven Suite Pro: on{}", if sharp { ", with Downscaling" } else { ", without Downscaling (the hub has not renewed it since Downscaling came)" }),
                Standing::None => crate::log!("Raven Suite Pro: not on this PC"),
                Standing::Expired => crate::log!("Raven Suite Pro: paused (not renewed for 30 days)"),
                Standing::Unconfirmed => crate::log!("Raven Suite Pro: the entitlement does not count on this PC"),
            }
            self.last = pro;
        }
        self.last.status()
    }
}

/// The checks of docs/entitlement.md, in its order, on the file's text. `device` is this PC's
/// device ID (`None`: the system did not give one, so nothing can be for this PC).
pub fn check(text: &str, key: &[u8; 32], device: Option<&str>, now: u64) -> Pro {
    let unconfirmed = Pro { standing: Standing::Unconfirmed, features: Vec::new() };
    let Ok(file) = serde_json::from_str::<Value>(text) else { return unconfirmed };
    let (Some(payload), Some(signature)) = (file["payload"].as_str(), file["signature"].as_str()) else { return unconfirmed };
    let (Ok(payload), Ok(signature)) = (URL_SAFE_NO_PAD.decode(payload), URL_SAFE_NO_PAD.decode(signature)) else { return unconfirmed };
    let Ok(signature) = Signature::from_slice(&signature) else { return unconfirmed };
    let Ok(key) = VerifyingKey::from_bytes(key) else { return unconfirmed };
    if key.verify_strict(&payload, &signature).is_err() {
        return unconfirmed;
    }
    let Ok(p) = serde_json::from_slice::<Value>(&payload) else { return unconfirmed };
    if p["v"].as_u64() != Some(1) {
        return unconfirmed;
    }
    let (Some(for_device), Some(issued), Some(expires)) = (p["device"].as_str(), p["issued"].as_u64(), p["expires"].as_u64()) else {
        return unconfirmed;
    };
    if device != Some(for_device) {
        return unconfirmed;
    }
    if expires <= now {
        return Pro { standing: Standing::Expired, features: Vec::new() };
    }
    if issued > now + DAY {
        return unconfirmed;
    }
    let features = p["features"].as_array().map(|a| a.iter().filter_map(|f| f.as_str().map(String::from)).collect()).unwrap_or_default();
    Pro { standing: Standing::On, features }
}

/// The device ID for a machine ID (on Windows the machine GUID): the first 16 bytes, as
/// lowercase hex, of SHA-256 over `raven-suite-device:` and the machine ID in lowercase,
/// without surrounding whitespace.
pub fn device_from_machine_id(machine_id: &str) -> String {
    let mut hasher = Sha256::new();
    hasher.update(b"raven-suite-device:");
    hasher.update(machine_id.trim().to_ascii_lowercase().as_bytes());
    hasher.finalize()[..16].iter().map(|b| format!("{b:02x}")).collect()
}

/// This PC's device ID, from the machine GUID in the registry's 64-bit view.
pub fn device_id() -> Option<String> {
    machine_guid().map(|id| device_from_machine_id(&id))
}

#[cfg(windows)]
fn machine_guid() -> Option<String> {
    use windows::core::w;
    use windows::Win32::System::Registry::{RegGetValueW, HKEY_LOCAL_MACHINE, RRF_RT_REG_SZ, RRF_SUBKEY_WOW6464KEY};
    let mut buf = [0u16; 128];
    let mut size = std::mem::size_of_val(&buf) as u32;
    // SAFETY: NUL-terminated wide strings; `buf` is writable for `size` bytes, and RegGetValueW
    // NUL-terminates the REG_SZ data it puts there.
    let status = unsafe {
        RegGetValueW(
            HKEY_LOCAL_MACHINE,
            w!(r"SOFTWARE\Microsoft\Cryptography"),
            w!("MachineGuid"),
            RRF_RT_REG_SZ | RRF_SUBKEY_WOW6464KEY,
            None,
            Some(buf.as_mut_ptr().cast()),
            Some(&mut size),
        )
    };
    let end = buf.iter().position(|&c| c == 0).unwrap_or(buf.len());
    let guid = String::from_utf16_lossy(&buf[..end]);
    (status.is_ok() && !guid.trim().is_empty()).then_some(guid)
}

/// A Mac's platform UUID from what `ioreg -rd1 -c IOPlatformExpertDevice` prints: the line
/// `"IOPlatformUUID" = "A5F4C9B2-…"`. The hub reads it the same way.
#[cfg_attr(not(any(target_os = "macos", test)), allow(dead_code))]
fn platform_uuid_from_ioreg(output: &str) -> Option<String> {
    output.lines().find_map(|line| {
        let rest = line.trim().strip_prefix("\"IOPlatformUUID\"")?.trim_start().strip_prefix('=')?;
        let value = rest.trim().strip_prefix('"')?.strip_suffix('"')?.trim();
        (!value.is_empty()).then(|| value.to_string())
    })
}

#[cfg(target_os = "macos")]
fn machine_guid() -> Option<String> {
    let output = std::process::Command::new("/usr/sbin/ioreg").args(["-rd1", "-c", "IOPlatformExpertDevice"]).output().ok()?;
    platform_uuid_from_ioreg(&String::from_utf8_lossy(&output.stdout))
}

/// Linux's machine ID: /etc/machine-id, or /var/lib/dbus/machine-id when the first is missing
/// or empty.
#[cfg(all(unix, not(target_os = "macos")))]
fn machine_guid() -> Option<String> {
    let read = |path: &str| std::fs::read_to_string(path).ok().map(|t| t.trim().to_string()).filter(|t| !t.is_empty());
    read("/etc/machine-id").or_else(|| read("/var/lib/dbus/machine-id"))
}

/// Where the hub keeps the entitlement: `Raven Suite\entitlement.json` in the roaming
/// application data folder.
pub fn entitlement_path() -> Option<PathBuf> {
    #[cfg(windows)]
    let base = std::env::var_os("APPDATA").map(PathBuf::from);
    #[cfg(target_os = "macos")]
    let base = std::env::var_os("HOME").map(|h| PathBuf::from(h).join("Library/Application Support"));
    #[cfg(all(unix, not(target_os = "macos")))]
    let base = std::env::var_os("XDG_CONFIG_HOME")
        .map(PathBuf::from)
        .filter(|p| p.is_absolute())
        .or_else(|| std::env::var_os("HOME").map(|h| PathBuf::from(h).join(".config")));
    base.map(|b| b.join("Raven Suite").join("entitlement.json"))
}

pub fn unix_now() -> u64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map(|d| d.as_secs()).unwrap_or(0)
}

/// Keeps an eye on the entitlement: reads the file again when it changes (the hub replaces it
/// at each renewal, and Pro can be switched on or off while PSP-Controller runs), and checks
/// the dates again now and then. A read that fails for a moment (the hub renaming the new file
/// over the old) keeps what the last good read said.
pub struct Watch {
    path: Option<PathBuf>,
    device: Option<String>,
    key: [u8; 32],
    /// The file's modified time and length at the last good read (None: no file).
    stamp: Option<Option<(SystemTime, u64)>>,
    text: Option<String>,
    pro: Pro,
    checked: Option<Instant>,
}

/// The dates are checked again at least this often even when the file stays as it is.
const RECHECK: std::time::Duration = std::time::Duration::from_secs(60);

impl Watch {
    pub fn new() -> Watch {
        Watch::with(entitlement_path(), device_id(), PUBLIC_KEY)
    }

    pub fn with(path: Option<PathBuf>, device: Option<String>, key: [u8; 32]) -> Watch {
        Watch { path, device, key, stamp: None, text: None, pro: Pro::default(), checked: None }
    }

    /// How Pro stands now. Costs a look at the file's modified time; the file is read (opened,
    /// read and closed at once) only when that changed.
    pub fn get(&mut self) -> &Pro {
        let now = unix_now();
        self.get_at(now)
    }

    pub fn get_at(&mut self, now: u64) -> &Pro {
        let Some(path) = &self.path else {
            self.pro = Pro::default();
            return &self.pro;
        };
        let stamp = match std::fs::metadata(path) {
            Ok(m) => Some((m.modified().unwrap_or(UNIX_EPOCH), m.len())),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => None,
            // Not readable for a moment: keep what was known.
            Err(_) => return &self.pro,
        };
        let changed = self.stamp != Some(stamp);
        if changed {
            match stamp {
                None => {
                    self.text = None;
                    self.stamp = Some(None);
                }
                Some(_) => match std::fs::read_to_string(path) {
                    Ok(text) => {
                        self.text = Some(text);
                        self.stamp = Some(stamp);
                    }
                    // Being replaced: try again next time, and keep the last good answer.
                    Err(_) => return &self.pro,
                },
            }
        }
        if changed || self.checked.is_none_or(|t| t.elapsed() >= RECHECK) {
            self.checked = Some(Instant::now());
            self.pro = match &self.text {
                None => Pro::default(),
                Some(text) => check(text, &self.key, self.device.as_deref(), now),
            };
        }
        &self.pro
    }
}

impl Default for Watch {
    fn default() -> Self {
        Watch::new()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use ed25519_dalek::{Signer, SigningKey};

    const NOW: u64 = 1_796_817_600;
    const DEVICE: &str = "0123456789abcdef0123456789abcdef";

    fn signing_key() -> SigningKey {
        SigningKey::from_bytes(&[7; 32])
    }

    #[test]
    fn a_macs_platform_uuid_is_read_from_what_ioreg_prints() {
        let output = r#"+-o J314sAP  <class IOPlatformExpertDevice, id 0x100000202, registered, matched, active, busy 0 (0 ms), retain 39>
    {
      "IOPolledInterface" = "AppleARMWatchdogTimerHibernateHandler is not serializable"
      "IOPlatformSerialNumber" = "XXXXXXXXXX"
      "IOPlatformUUID" = "A5F4C9B2-3D6E-4F70-8A12-B3C4D5E6F708"
      "model" = <"MacBookPro18,3">
    }
"#;
        assert_eq!(platform_uuid_from_ioreg(output).as_deref(), Some("A5F4C9B2-3D6E-4F70-8A12-B3C4D5E6F708"));
        assert_eq!(platform_uuid_from_ioreg("no such line"), None);
        assert_eq!(platform_uuid_from_ioreg(r#"  "IOPlatformUUID" = """#), None);
        // The hub's device ID for that Mac.
        assert_eq!(device_from_machine_id("A5F4C9B2-3D6E-4F70-8A12-B3C4D5E6F708").len(), 32);
        assert_eq!(device_from_machine_id("A5F4C9B2-3D6E-4F70-8A12-B3C4D5E6F708\n"), device_from_machine_id("a5f4c9b2-3d6e-4f70-8a12-b3c4d5e6f708"));
    }

    fn seal(payload: &str) -> String {
        let signature = signing_key().sign(payload.as_bytes());
        format!(
            r#"{{"payload":"{}","signature":"{}"}}"#,
            URL_SAFE_NO_PAD.encode(payload),
            URL_SAFE_NO_PAD.encode(signature.to_bytes())
        )
    }

    fn entitlement(features: &str, device: &str, issued: u64) -> String {
        seal(&format!(r#"{{"v":1,"tier":"pro","features":[{features}],"device":"{device}","issued":{issued},"expires":{}}}"#, issued + 30 * DAY))
    }

    fn key() -> [u8; 32] {
        signing_key().verifying_key().to_bytes()
    }

    /// docs/entitlement.md's sample: signed with the documented test key, for the documented
    /// machine GUID, issued 2026-12-09 12:00 UTC, expiring 30 days later.
    const SAMPLE: &str = r#"{
  "payload": "eyJ2IjoxLCJ0aWVyIjoicHJvIiwiZmVhdHVyZXMiOlsicHJvamVjdC51cHNjYWxpbmciLCJwcm9qZWN0LmZyYW1lLWdlbmVyYXRpb24iLCJyZWFkLmNhdGFsb2dzIl0sImRldmljZSI6IjkyZDI2NTg2YzlmOGY5YzUzNDFmODFiZWUzMjkxNGY2IiwiaXNzdWVkIjoxNzk2ODE3NjAwLCJleHBpcmVzIjoxNzk5NDA5NjAwfQ",
  "signature": "v07jNZWeYTkVU9DpPloDjtBM2P5mkFcZktmyq82-HfwDt22A_tbSYUL5e_lwQOWCMn4FrtUPMIbDwkUd3gO-AA"
}"#;
    const SAMPLE_KEY_HEX: &str = "ea4a6c63e29c520abef5507b132ec5f9954776aebebe7b92421eea691446d22c";

    fn from_hex(h: &str) -> [u8; 32] {
        let mut k = [0u8; 32];
        for (i, b) in k.iter_mut().enumerate() {
            *b = u8::from_str_radix(&h[i * 2..i * 2 + 2], 16).unwrap();
        }
        k
    }

    #[test]
    fn the_built_in_key_is_the_licence_services() {
        let hex: String = PUBLIC_KEY.iter().map(|b| format!("{b:02x}")).collect();
        assert_eq!(hex, "51987208fe2204cf9e38ab04a2edda24d7e1df63ea1e1c254e83727a2728effe");
        assert_eq!(URL_SAFE_NO_PAD.encode(PUBLIC_KEY), "UZhyCP4iBM-eOKsEou3aJNfh32PqHhwlToNyeico7_4");
    }

    #[test]
    fn device_ids_as_documented() {
        assert_eq!(device_from_machine_id("6F9619FF-8B86-D011-B42D-00C04FC964FF"), "92d26586c9f8f9c5341f81bee32914f6");
        assert_eq!(device_from_machine_id("  6f9619ff-8b86-d011-b42d-00c04fc964ff\r\n"), "92d26586c9f8f9c5341f81bee32914f6");
        assert_eq!(device_from_machine_id("b08dfa6083e7567a1921a715000001fb"), "3792f1131b82015fdd3da045a919050b");
        assert_eq!(device_from_machine_id("A5F4C9B2-3D6E-4F70-8A12-B3C4D5E6F708"), "988e10489a9c89c0e2c203959148dde3");
    }

    #[test]
    fn this_pc_has_a_device_id() {
        let id = device_id().expect("the machine GUID");
        assert_eq!(id.len(), 32);
        assert!(id.bytes().all(|b| b.is_ascii_hexdigit() && !b.is_ascii_uppercase()), "{id}");
    }

    #[test]
    fn the_documented_sample_opens_with_the_test_key_only() {
        let device = "92d26586c9f8f9c5341f81bee32914f6";
        let test_key = from_hex(SAMPLE_KEY_HEX);
        let pro = check(SAMPLE, &test_key, Some(device), NOW);
        assert_eq!(pro.standing, Standing::On);
        assert!(pro.unlocks("project.upscaling") && pro.unlocks("read.catalogs"));
        assert!(!pro.unlocks(DOWNSCALING), "the sample has no Controller feature");
        // From an hour before it was issued (a day of slack) to the second before it expires.
        assert_eq!(check(SAMPLE, &test_key, Some(device), 1_796_731_200).standing, Standing::On);
        assert_eq!(check(SAMPLE, &test_key, Some(device), 1_796_731_199).standing, Standing::Unconfirmed);
        assert_eq!(check(SAMPLE, &test_key, Some(device), 1_799_409_599).standing, Standing::On);
        assert_eq!(check(SAMPLE, &test_key, Some(device), 1_799_409_600).standing, Standing::Expired);
        // Not with the real key, and not on another PC.
        assert_eq!(check(SAMPLE, &PUBLIC_KEY, Some(device), NOW).standing, Standing::Unconfirmed);
        assert_eq!(check(SAMPLE, &test_key, Some(DEVICE), NOW).standing, Standing::Unconfirmed);
        assert_eq!(check(SAMPLE, &test_key, None, NOW).standing, Standing::Unconfirmed);
    }

    #[test]
    fn downscaling_is_unlocked_only_by_a_good_entitlement_that_names_it() {
        let with = entitlement(r#""project.upscaling","control.downscaling""#, DEVICE, NOW);
        let without = entitlement(r#""project.upscaling""#, DEVICE, NOW);
        assert!(check(&with, &key(), Some(DEVICE), NOW).unlocks(DOWNSCALING));
        assert!(!check(&without, &key(), Some(DEVICE), NOW).unlocks(DOWNSCALING));
        assert!(!check(&with, &key(), Some(DEVICE), NOW + 30 * DAY).unlocks(DOWNSCALING), "expired");
        assert!(!check(&with, &PUBLIC_KEY, Some(DEVICE), NOW).unlocks(DOWNSCALING), "signed by someone else");
    }

    #[test]
    fn a_changed_byte_unreadable_files_and_other_versions_are_refused() {
        let good = entitlement(r#""control.downscaling""#, DEVICE, NOW);
        let v: Value = serde_json::from_str(&good).unwrap();
        let mut payload = URL_SAFE_NO_PAD.decode(v["payload"].as_str().unwrap()).unwrap();
        let n = payload.len() - 2;
        payload[n] ^= 1;
        let forged = format!(r#"{{"payload":"{}","signature":"{}"}}"#, URL_SAFE_NO_PAD.encode(&payload), v["signature"].as_str().unwrap());
        let refused = |text: &str| check(text, &key(), Some(DEVICE), NOW).standing;
        assert_eq!(refused(&forged), Standing::Unconfirmed);
        assert_eq!(refused(""), Standing::Unconfirmed);
        assert_eq!(refused("{}"), Standing::Unconfirmed);
        assert_eq!(refused(r#"{"payload":"!!","signature":"AAAA"}"#), Standing::Unconfirmed);
        let padded = good.replacen(r#"","signature""#, r#"==","signature""#, 1);
        assert_eq!(refused(&padded), Standing::Unconfirmed, "padding is not part of the format");
        for payload in [
            format!(r#"{{"v":2,"features":["control.downscaling"],"device":"{DEVICE}","issued":{NOW},"expires":{}}}"#, NOW + DAY),
            format!(r#"{{"features":["control.downscaling"],"device":"{DEVICE}","issued":{NOW},"expires":{}}}"#, NOW + DAY),
            format!(r#"{{"v":1,"features":["control.downscaling"],"device":"{DEVICE}","issued":-5,"expires":{}}}"#, NOW + DAY),
            "not json".to_string(),
        ] {
            assert_eq!(refused(&seal(&payload)), Standing::Unconfirmed, "{payload}");
        }
        // Fields it does not know are fine.
        let extra = seal(&format!(r#"{{"v":1,"features":["control.downscaling"],"device":"{DEVICE}","issued":{NOW},"expires":{},"seats":3}}"#, NOW + DAY));
        assert!(check(&extra, &key(), Some(DEVICE), NOW).unlocks(DOWNSCALING));
    }

    #[test]
    fn the_window_is_told_how_pro_stands_and_what_it_unlocks() {
        let with = check(&entitlement(r#""control.downscaling""#, DEVICE, NOW), &key(), Some(DEVICE), NOW);
        assert_eq!(with.status(), ProStatus { build: true, standing: "on", downscaling: true });
        let without = check(&entitlement(r#""project.upscaling""#, DEVICE, NOW), &key(), Some(DEVICE), NOW);
        assert_eq!(without.status(), ProStatus { build: true, standing: "on", downscaling: false });
        let expired = check(&entitlement(r#""control.downscaling""#, DEVICE, NOW), &key(), Some(DEVICE), NOW + 30 * DAY);
        assert_eq!(expired.status(), ProStatus { build: true, standing: "expired", downscaling: false });
        let other = check(&entitlement(r#""control.downscaling""#, "ffffffffffffffffffffffffffffffff", NOW), &key(), Some(DEVICE), NOW);
        assert_eq!(other.status(), ProStatus { build: true, standing: "unconfirmed", downscaling: false });
        assert_eq!(Pro::default().status(), ProStatus { build: true, standing: "none", downscaling: false });
        // The names are the window's (src/lib/types.ts, ProStanding).
        let types = include_str!("../../src/lib/types.ts");
        assert!(types.contains("export type ProStanding = 'none' | 'on' | 'expired' | 'unconfirmed'"));
    }

    #[test]
    fn the_watch_follows_the_file() {
        let dir = std::env::temp_dir().join(format!("pctl-pro-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("entitlement.json");
        let mut w = Watch::with(Some(path.clone()), Some(DEVICE.into()), key());
        assert_eq!(w.get_at(NOW).standing, Standing::None);

        std::fs::write(&path, entitlement(r#""control.downscaling""#, DEVICE, NOW)).unwrap();
        assert!(w.get_at(NOW).unlocks(DOWNSCALING), "a new file is read at once");

        // Replaced by one for another PC (a different length, so a changed stamp for sure).
        std::fs::write(&path, entitlement(r#""control.downscaling","x""#, "ffffffffffffffffffffffffffffffff", NOW)).unwrap();
        assert_eq!(w.get_at(NOW).standing, Standing::Unconfirmed);

        std::fs::remove_file(&path).unwrap();
        assert_eq!(w.get_at(NOW).standing, Standing::None, "Pro taken off the PC");
        let _ = std::fs::remove_dir_all(&dir);

        // No folder to look in at all: free.
        let mut w = Watch::with(None, Some(DEVICE.into()), key());
        assert_eq!(w.get_at(NOW).standing, Standing::None);
    }
}
