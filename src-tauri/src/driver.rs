//! The PSP's USB driver on Windows. PSP-Controller's USB device on the PSP answers Windows'
//! question for "Microsoft OS descriptors" with "WINUSB", so Windows binds its built-in WinUSB
//! driver by itself the first time the PSP is plugged in, with no driver to install. Should
//! that not happen (Windows asked about this PSP before, an old setup), the app offers to set
//! WinUSB up for the PSP itself: the same steps as PSP-Projector's and PSP-Connect's setup,
//! in a copy of the app started with administrator rights (`--install-winusb`), after Windows
//! asks for them.

#[cfg(windows)]
pub use win::*;

/// Result codes of the elevated helper (its exit code).
pub const OK: u32 = 0;
pub const NO_DEVICE: u32 = 0x2001;
pub const NO_INF: u32 = 0x2002;
pub const NO_ENTRY: u32 = 0x2003;
pub const NOT_BOUND: u32 = 0x2004;
pub const REBOOT: u32 = 0x2005;

/// The sentence the window shows for a result.
pub fn message(code: u32) -> String {
    let by_hand = " You can also set the driver up by hand with the free tool Zadig (zadig.akeo.ie): Options \u{2192} List All Devices, \
                   pick the device whose USB ID is 054C C0C1, choose WinUSB and press Install Driver.";
    match code {
        OK => "WinUSB is set up for the PSP.".into(),
        REBOOT => "WinUSB is set up for the PSP. Windows wants a restart before the PSP can be used.".into(),
        NO_DEVICE => "No PSP without a driver was found. Is PSP-Controller running on the PSP, with the cable in?".into(),
        NO_INF => format!("Windows' own WinUSB setup file (winusb.inf) is missing, so the driver cannot be set up.{by_hand}"),
        NO_ENTRY => format!("Windows' WinUSB setup file offers no driver for the PSP.{by_hand}"),
        NOT_BOUND => format!("Windows kept another driver for the PSP.{by_hand}"),
        0x4C7 => "The driver setup was cancelled (Windows asked for administrator rights).".into(),
        other => format!("The driver could not be set up (error 0x{other:08X}).{by_hand}"),
    }
}

/// Whether a hardware ID (any case) is PSP-Controller's USB device.
pub fn is_our_hardware_id(id: &str) -> bool {
    let id = id.to_ascii_lowercase();
    let base = "usb\\vid_054c&pid_c0c1";
    id == base || id.starts_with(&format!("{base}&rev_"))
}

#[cfg(windows)]
mod win {
    use std::os::windows::ffi::OsStrExt;

    use windows::core::{GUID, HSTRING, PCWSTR};
    use windows::Win32::Devices::DeviceAndDriverInstallation::{
        CMP_WaitNoPendingInstallEvents, DiInstallDevice, SetupDiBuildDriverInfoList, SetupDiCallClassInstaller, SetupDiCreateDevRegKeyW,
        SetupDiCreateDeviceInfoList, SetupDiDestroyDeviceInfoList, SetupDiEnumDeviceInfo, SetupDiEnumDriverInfoW, SetupDiGetClassDevsW,
        SetupDiGetDeviceInstallParamsW, SetupDiGetDeviceInstanceIdW, SetupDiGetDeviceRegistryPropertyW, SetupDiGetDriverInfoDetailW,
        SetupDiOpenDevRegKey, SetupDiOpenDeviceInfoW, SetupDiSetClassInstallParamsW, SetupDiSetDeviceInstallParamsW,
        SetupDiSetDeviceRegistryPropertyW, SetupDiSetSelectedDriverW, DICS_FLAG_GLOBAL, DICS_PROPCHANGE, DIF_PROPERTYCHANGE, DIGCF_ALLCLASSES,
        DIGCF_PRESENT, DIINSTALLDEVICE_FLAGS, DIREG_DEV, DI_ENUMSINGLEINF, DI_FLAGSEX_ALLOWEXCLUDEDDRVS, HDEVINFO, SPDIT_CLASSDRIVER,
        SPDRP_CLASSGUID, SPDRP_HARDWAREID, SPDRP_SERVICE, SP_CLASSINSTALL_HEADER, SP_DEVINFO_DATA, SP_DEVINSTALL_PARAMS_W,
        SP_DRVINFO_DATA_V2_W, SP_DRVINFO_DETAIL_DATA_W, SP_PROPCHANGE_PARAMS, SETUP_DI_REGISTRY_PROPERTY,
    };
    use windows::Win32::Foundation::{CloseHandle, GetLastError, HWND, WAIT_OBJECT_0};
    use windows::Win32::System::LibraryLoader::{SetDefaultDllDirectories, LOAD_LIBRARY_SEARCH_SYSTEM32};
    use windows::Win32::System::Registry::{RegCloseKey, RegQueryValueExW, RegSetValueExW, KEY_READ, REG_MULTI_SZ, REG_VALUE_TYPE};
    use windows::Win32::System::SystemInformation::GetSystemWindowsDirectoryW;
    use windows::Win32::System::Threading::{GetExitCodeProcess, WaitForSingleObject, INFINITE};
    use windows::Win32::UI::Shell::{ShellExecuteExW, SEE_MASK_NOASYNC, SEE_MASK_NOCLOSEPROCESS, SHELLEXECUTEINFOW};
    use windows::Win32::UI::WindowsAndMessaging::SW_HIDE;

    use super::*;

    /// The device setup class of winusb.inf ("Universal Serial Bus devices").
    const USB_DEVICE_CLASS: GUID = GUID::from_u128(0x88bae032_5a81_49f0_bc3d_a4ff138216d6);
    const USB_DEVICE_CLASS_TEXT: &str = "{88BAE032-5A81-49F0-BC3D-A4FF138216D6}";
    /// PSP-Controller's own device interface, registered by WinUSB for the PSP.
    const INTERFACE_GUID: &str = "{415018CE-F641-406F-A5CD-C49B44CA2253}";

    fn wide(s: &str) -> Vec<u16> {
        std::ffi::OsStr::new(s).encode_wide().chain(Some(0)).collect()
    }

    fn text(buf: &[u16]) -> String {
        let end = buf.iter().position(|&c| c == 0).unwrap_or(buf.len());
        String::from_utf16_lossy(&buf[..end])
    }

    struct DevSet(HDEVINFO);
    impl Drop for DevSet {
        fn drop(&mut self) {
            // SAFETY: a set this module made.
            unsafe {
                let _ = SetupDiDestroyDeviceInfoList(self.0);
            }
        }
    }

    fn last_error() -> u32 {
        // SAFETY: reads this thread's last error.
        let e = unsafe { GetLastError() }.0;
        if e == 0 {
            31 // ERROR_GEN_FAILURE
        } else {
            e
        }
    }

    /// A string or multi-string device property, as a list.
    fn property_list(set: HDEVINFO, dev: &SP_DEVINFO_DATA, prop: SETUP_DI_REGISTRY_PROPERTY) -> Vec<String> {
        let mut buf = vec![0u8; 4096];
        let mut kind = 0u32;
        // SAFETY: the buffer is as long as the slice says.
        if unsafe { SetupDiGetDeviceRegistryPropertyW(set, dev, prop, Some(&mut kind), Some(&mut buf[..4092]), None) }.is_err() {
            return Vec::new();
        }
        let words: Vec<u16> = buf.as_chunks::<2>().0.iter().map(|c| u16::from_le_bytes([c[0], c[1]])).collect();
        let mut out = Vec::new();
        let mut i = 0;
        while i < words.len() && words[i] != 0 {
            let s = text(&words[i..]);
            i += s.encode_utf16().count() + 1;
            out.push(s);
            if kind != REG_MULTI_SZ.0 {
                break;
            }
        }
        out
    }

    /// Instance IDs of the PSPs running PSP-Controller that are plugged in, each with whether
    /// it has a driver.
    pub fn our_devices() -> Vec<(String, bool)> {
        let mut out = Vec::new();
        // SAFETY: SetupAPI calls on a set destroyed when `set` goes; outputs live through them.
        unsafe {
            let Ok(h) = SetupDiGetClassDevsW(None, &HSTRING::from("USB"), None, DIGCF_PRESENT | DIGCF_ALLCLASSES) else { return out };
            let set = DevSet(h);
            let mut dev = SP_DEVINFO_DATA { cbSize: std::mem::size_of::<SP_DEVINFO_DATA>() as u32, ..Default::default() };
            let mut i = 0;
            while SetupDiEnumDeviceInfo(set.0, i, &mut dev).is_ok() {
                i += 1;
                if !property_list(set.0, &dev, SPDRP_HARDWAREID).iter().any(|id| is_our_hardware_id(id)) {
                    continue;
                }
                let mut id = [0u16; 512];
                if SetupDiGetDeviceInstanceIdW(set.0, &dev, Some(&mut id), None).is_err() {
                    continue;
                }
                let service = property_list(set.0, &dev, SPDRP_SERVICE).into_iter().next().unwrap_or_default();
                out.push((text(&id), !service.is_empty()));
            }
        }
        out
    }

    /// Whether a PSP running PSP-Controller is plugged in without a driver.
    pub fn driverless_psp() -> bool {
        our_devices().iter().any(|(_, has)| !has)
    }

    fn winusb_inf() -> Option<String> {
        let mut dir = [0u16; 260];
        // SAFETY: the buffer is as long as stated.
        let n = unsafe { GetSystemWindowsDirectoryW(Some(&mut dir)) } as usize;
        if n == 0 || n >= dir.len() {
            return None;
        }
        let path = format!("{}\\INF\\winusb.inf", text(&dir));
        std::path::Path::new(&path).is_file().then_some(path)
    }

    fn write_interface_guid(set: HDEVINFO, dev: &SP_DEVINFO_DATA) -> bool {
        // SAFETY: the key is closed below; the value is a multi-string ending in two zeros.
        unsafe {
            let Ok(key) = SetupDiCreateDevRegKeyW(set, dev, DICS_FLAG_GLOBAL.0, 0, DIREG_DEV, None, PCWSTR::null()) else { return false };
            let mut value = wide(INTERFACE_GUID);
            value.push(0);
            let bytes: Vec<u8> = value.iter().flat_map(|w| w.to_le_bytes()).collect();
            let r = RegSetValueExW(key, &HSTRING::from("DeviceInterfaceGUIDs"), None, REG_MULTI_SZ, Some(&bytes));
            let _ = RegCloseKey(key);
            r.is_ok()
        }
    }

    fn has_interface_guid(set: HDEVINFO, dev: &SP_DEVINFO_DATA) -> bool {
        // SAFETY: as above; the buffer is as long as stated.
        unsafe {
            let Ok(key) = SetupDiOpenDevRegKey(set, dev, DICS_FLAG_GLOBAL.0, 0, DIREG_DEV, KEY_READ.0) else { return false };
            let mut buf = [0u16; 128];
            let mut size = (buf.len() * 2 - 4) as u32;
            let mut kind = REG_VALUE_TYPE(0);
            let ok = RegQueryValueExW(key, &HSTRING::from("DeviceInterfaceGUIDs"), None, Some(&mut kind), Some(buf.as_mut_ptr().cast()), Some(&mut size)).is_ok();
            let _ = RegCloseKey(key);
            ok && kind == REG_MULTI_SZ && text(&buf).eq_ignore_ascii_case(INTERFACE_GUID)
        }
    }

    /// Stops and starts the device so its driver reads its settings again.
    fn restart_device(set: HDEVINFO, dev: &SP_DEVINFO_DATA) -> bool {
        let p = SP_PROPCHANGE_PARAMS {
            ClassInstallHeader: SP_CLASSINSTALL_HEADER { cbSize: std::mem::size_of::<SP_CLASSINSTALL_HEADER>() as u32, InstallFunction: DIF_PROPERTYCHANGE },
            StateChange: DICS_PROPCHANGE,
            Scope: DICS_FLAG_GLOBAL,
            HwProfile: 0,
        };
        // SAFETY: the parameters live through both calls.
        unsafe {
            SetupDiSetClassInstallParamsW(set, Some(dev), Some(&p.ClassInstallHeader), std::mem::size_of::<SP_PROPCHANGE_PARAMS>() as u32).is_ok()
                && SetupDiCallClassInstaller(DIF_PROPERTYCHANGE, set, Some(dev)).is_ok()
        }
    }

    /// Whether this entry of the driver list is winusb.inf's "WinUsb Device".
    fn is_winusb_entry(set: HDEVINFO, dev: &SP_DEVINFO_DATA, drv: &SP_DRVINFO_DATA_V2_W) -> bool {
        let mut buf = vec![0u8; std::mem::size_of::<SP_DRVINFO_DETAIL_DATA_W>() + 4096];
        let d = buf.as_mut_ptr() as *mut SP_DRVINFO_DETAIL_DATA_W;
        // SAFETY: the buffer is bigger than the struct; a too-small buffer still gets the fixed
        // part, which is all that is read.
        unsafe {
            (*d).cbSize = std::mem::size_of::<SP_DRVINFO_DETAIL_DATA_W>() as u32;
            if SetupDiGetDriverInfoDetailW(set, Some(dev), drv, Some(d), buf.len() as u32, None).is_err() && GetLastError().0 != 122 {
                return false;
            }
            let inf = text(&(*d).InfFileName).to_lowercase();
            inf.ends_with("\\winusb.inf") && text(&(*d).SectionName).eq_ignore_ascii_case("WINUSB")
        }
    }

    /// Sets WinUSB up for one device (as administrator). Returns OK or a code; `reboot` says
    /// whether Windows wants a restart.
    fn install_winusb(instance_id: &str, reboot: &mut bool) -> u32 {
        *reboot = false;
        let Some(inf) = winusb_inf() else { return NO_INF };
        // SAFETY: SetupAPI calls on a set destroyed when `set` goes; every struct passed lives
        // through the call that reads it.
        unsafe {
            let Ok(h) = SetupDiCreateDeviceInfoList(None, None) else { return last_error() };
            let set = DevSet(h);
            let mut dev = SP_DEVINFO_DATA { cbSize: std::mem::size_of::<SP_DEVINFO_DATA>() as u32, ..Default::default() };
            if SetupDiOpenDeviceInfoW(set.0, &HSTRING::from(instance_id), None, 0, Some(&mut dev)).is_err() {
                return last_error();
            }
            // Before the install, so the driver's first start already registers it.
            if !write_interface_guid(set.0, &dev) {
                return last_error();
            }
            // Only drivers of the device's own setup class are offered for it.
            if dev.ClassGuid != USB_DEVICE_CLASS {
                let class: Vec<u8> = wide(USB_DEVICE_CLASS_TEXT).iter().flat_map(|w| w.to_le_bytes()).collect();
                if SetupDiSetDeviceRegistryPropertyW(set.0, &mut dev, SPDRP_CLASSGUID, Some(&class)).is_err() {
                    return last_error();
                }
            }
            // The driver list comes from winusb.inf alone.
            let mut params = SP_DEVINSTALL_PARAMS_W { cbSize: std::mem::size_of::<SP_DEVINSTALL_PARAMS_W>() as u32, ..Default::default() };
            if SetupDiGetDeviceInstallParamsW(set.0, Some(&dev), &mut params).is_err() {
                return last_error();
            }
            let path = wide(&inf);
            let n = path.len().min(params.DriverPath.len() - 1);
            params.DriverPath[..n].copy_from_slice(&path[..n]);
            params.DriverPath[n] = 0;
            params.Flags |= DI_ENUMSINGLEINF;
            params.FlagsEx |= DI_FLAGSEX_ALLOWEXCLUDEDDRVS;
            if SetupDiSetDeviceInstallParamsW(set.0, Some(&dev), &params).is_err() {
                return last_error();
            }
            if SetupDiBuildDriverInfoList(set.0, Some(&mut dev), SPDIT_CLASSDRIVER).is_err() {
                return last_error();
            }
            let mut drv = SP_DRVINFO_DATA_V2_W::default();
            let mut found = false;
            for i in 0.. {
                drv = SP_DRVINFO_DATA_V2_W { cbSize: std::mem::size_of::<SP_DRVINFO_DATA_V2_W>() as u32, ..Default::default() };
                if SetupDiEnumDriverInfoW(set.0, Some(&dev), SPDIT_CLASSDRIVER, i, &mut drv).is_err() {
                    break;
                }
                if is_winusb_entry(set.0, &dev, &drv) {
                    found = true;
                    break;
                }
            }
            if !found {
                return NO_ENTRY;
            }
            if SetupDiSetSelectedDriverW(set.0, Some(&mut dev), Some(&mut drv)).is_err() {
                return last_error();
            }
            let mut need_reboot = windows::core::BOOL(0);
            if DiInstallDevice(None, set.0, &dev, Some(&drv), DIINSTALLDEVICE_FLAGS(0), Some(&mut need_reboot)).is_err() {
                return last_error();
            }
            *reboot = need_reboot.as_bool();
            let service = property_list(set.0, &dev, SPDRP_SERVICE).into_iter().next().unwrap_or_default();
            if !service.eq_ignore_ascii_case("winusb") {
                return NOT_BOUND;
            }
            // Normally still there; if the install dropped it, put it back.
            if !has_interface_guid(set.0, &dev) {
                if !write_interface_guid(set.0, &dev) {
                    return last_error();
                }
                if !restart_device(set.0, &dev) {
                    *reboot = true;
                }
            }
        }
        OK
    }

    /// The elevated helper (`--install-winusb`): sets WinUSB up for every PSP running
    /// PSP-Controller that has no driver. Returns its exit code.
    pub fn install_main() -> u32 {
        // SAFETY: from here on, DLLs come only from System32, never from the exe's folder; then
        // waits for Windows to finish setting up a device it has just seen.
        unsafe {
            let _ = SetDefaultDllDirectories(LOAD_LIBRARY_SEARCH_SYSTEM32);
            CMP_WaitNoPendingInstallEvents(60_000);
        }
        let todo: Vec<String> = our_devices().into_iter().filter(|(_, has)| !has).map(|(id, _)| id).collect();
        if todo.is_empty() {
            return NO_DEVICE;
        }
        let mut result = OK;
        let mut reboot = false;
        for id in todo {
            let mut r = false;
            let e = install_winusb(&id, &mut r);
            if e != OK {
                result = e;
            }
            reboot |= r;
        }
        if result == OK && reboot {
            REBOOT
        } else {
            result
        }
    }

    /// Starts the helper as administrator (Windows asks first) and waits for it. Returns its
    /// result code.
    pub fn run_elevated_setup(owner: Option<isize>) -> u32 {
        let Ok(exe) = std::env::current_exe() else { return 31 };
        let file = HSTRING::from(exe.as_os_str());
        let verb = HSTRING::from("runas");
        let args = HSTRING::from("--install-winusb");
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
                return last_error();
            }
            let mut code = 31u32;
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
    fn our_device_is_told_from_the_others() {
        assert!(is_our_hardware_id("USB\\VID_054C&PID_C0C1&REV_0100"));
        assert!(is_our_hardware_id("usb\\vid_054c&pid_c0c1"));
        assert!(!is_our_hardware_id("USB\\VID_054C&PID_01C9&REV_0100"));
        assert!(!is_our_hardware_id("USB\\VID_054C&PID_C0C10"));
        assert!(message(NO_INF).contains("Zadig"));
        assert!(message(0x4C7).contains("cancelled"));
    }

    #[cfg(windows)]
    #[test]
    fn listing_devices_works_without_a_psp() {
        // Nothing is plugged in during the tests (or a real PSP is): either way the call works.
        let _ = our_devices();
    }
}
