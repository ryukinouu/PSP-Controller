//! Key presses, mouse moves, the wheel and the virtual controller on Linux, through uinput: the
//! kernel makes an input device out of what is written to /dev/uinput, and X11, Wayland
//! desktops and games read it like a keyboard, a mouse or a controller that was plugged in. One
//! device is the keyboard and mouse, there while the app runs; the controller is a second one,
//! there while a profile that uses it is being played. It says it is a wired Xbox 360
//! controller (045E:028E, the buttons and axes Linux's own driver for one has), so games and
//! Steam take it for one.
//!
//! An ordinary user may not open /dev/uinput until a udev rule allows it (access.rs).

use std::fs::{File, OpenOptions};
use std::io::Write;
use std::os::fd::AsRawFd;
use std::os::unix::fs::OpenOptionsExt;
use std::time::{Duration, Instant};

use super::{PadProblem, VirtualPad};
use crate::keys;
use crate::mapping::{Pad, Sink};

const UINPUT: &str = "/dev/uinput";

const EV_SYN: u16 = 0;
const EV_KEY: u16 = 1;
const EV_REL: u16 = 2;
const EV_ABS: u16 = 3;
const REL_X: u16 = 0;
const REL_Y: u16 = 1;
const REL_WHEEL: u16 = 8;
const REL_WHEEL_HI_RES: u16 = 11;
const BTN_LEFT: u16 = 0x110;
const BTN_RIGHT: u16 = 0x111;
const BTN_MIDDLE: u16 = 0x112;
const BUS_USB: u16 = 3;
const BUS_VIRTUAL: u16 = 6;

/// The controller's buttons as Linux's xpad driver names them, with XInput's bit for each
/// (keys::PAD). BTN_MODE (the Guide button) is declared and never pressed: games number the
/// buttons by counting the ones a controller has.
const PAD_BUTTONS: [(u16, u16); 11] = [
    (0x130, 0x1000), // BTN_A
    (0x131, 0x2000), // BTN_B
    (0x133, 0x4000), // BTN_X
    (0x134, 0x8000), // BTN_Y
    (0x136, 0x0100), // BTN_TL
    (0x137, 0x0200), // BTN_TR
    (0x13a, 0x0020), // BTN_SELECT (Back)
    (0x13b, 0x0010), // BTN_START
    (0x13c, 0x0000), // BTN_MODE
    (0x13d, 0x0040), // BTN_THUMBL
    (0x13e, 0x0080), // BTN_THUMBR
];
const ABS_X: u16 = 0x00;
const ABS_Y: u16 = 0x01;
const ABS_Z: u16 = 0x02;
const ABS_RX: u16 = 0x03;
const ABS_RY: u16 = 0x04;
const ABS_RZ: u16 = 0x05;
const ABS_HAT0X: u16 = 0x10;
const ABS_HAT0Y: u16 = 0x11;
const PAD_UP: u16 = 0x0001;
const PAD_DOWN: u16 = 0x0002;
const PAD_LEFT: u16 = 0x0004;
const PAD_RIGHT: u16 = 0x0008;

#[repr(C)]
struct InputId {
    bustype: u16,
    vendor: u16,
    product: u16,
    version: u16,
}

/// struct uinput_setup.
#[repr(C)]
struct Setup {
    id: InputId,
    name: [u8; 80],
    ff_effects_max: u32,
}

/// struct input_absinfo.
#[repr(C)]
struct AbsInfo {
    value: i32,
    minimum: i32,
    maximum: i32,
    fuzz: i32,
    flat: i32,
    resolution: i32,
}

/// struct uinput_abs_setup.
#[repr(C)]
struct AbsSetup {
    code: u16,
    absinfo: AbsInfo,
}

/// struct input_event.
#[repr(C)]
struct Event {
    time: libc::timeval,
    kind: u16,
    code: u16,
    value: i32,
}

/// An ioctl number of uinput (linux/uinput.h): the direction, the number, the size of what
/// goes with it.
const fn ioc(dir: u32, nr: u32, size: usize) -> u32 {
    (dir << 30) | ((size as u32) << 16) | ((b'U' as u32) << 8) | nr
}
const WRITE: u32 = 1;
#[cfg(test)]
const READ: u32 = 2;
const UI_DEV_CREATE: u32 = ioc(0, 1, 0);
const UI_DEV_DESTROY: u32 = ioc(0, 2, 0);
const UI_DEV_SETUP: u32 = ioc(WRITE, 3, std::mem::size_of::<Setup>());
const UI_ABS_SETUP: u32 = ioc(WRITE, 4, std::mem::size_of::<AbsSetup>());
const UI_SET_EVBIT: u32 = ioc(WRITE, 100, 4);
const UI_SET_KEYBIT: u32 = ioc(WRITE, 101, 4);
const UI_SET_RELBIT: u32 = ioc(WRITE, 102, 4);
const UI_SET_ABSBIT: u32 = ioc(WRITE, 103, 4);

/// Whether this user may open /dev/uinput.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum UinputAccess {
    Open,
    /// It is there, and the system refuses it.
    Refused,
    /// There is no such device: the kernel's uinput module is not loaded.
    Missing,
}

fn open_uinput() -> std::io::Result<File> {
    OpenOptions::new().write(true).custom_flags(libc::O_NONBLOCK).open(UINPUT)
}

/// Looks now. Opening it makes nothing: a device is only made by what is asked afterwards.
pub fn uinput_access() -> UinputAccess {
    match open_uinput() {
        Ok(_) => UinputAccess::Open,
        Err(e) if e.kind() == std::io::ErrorKind::PermissionDenied => UinputAccess::Refused,
        Err(_) => UinputAccess::Missing,
    }
}

/// An input device made through uinput; dropping it takes it away again.
struct Device {
    file: File,
}

/// One axis of a device: its code, its range, and for a stick how much of a change is noise
/// (`fuzz`) and how far from the middle still counts as the middle (`flat`).
struct Axis {
    code: u16,
    min: i32,
    max: i32,
    fuzz: i32,
    flat: i32,
}

impl Device {
    fn ioctl(file: &File, request: u32, value: libc::c_ulong) -> std::io::Result<()> {
        // SAFETY: the requests used here take an integer, or a pointer to a structure that
        // lives through the call (given as its address).
        if unsafe { libc::ioctl(file.as_raw_fd(), request as libc::Ioctl, value) } < 0 {
            return Err(std::io::Error::last_os_error());
        }
        Ok(())
    }

    fn create(name: &str, id: InputId, buttons: &[u16], rel: &[u16], abs: &[Axis]) -> std::io::Result<Device> {
        let file = open_uinput()?;
        Self::ioctl(&file, UI_SET_EVBIT, EV_KEY as libc::c_ulong)?;
        for &code in buttons {
            Self::ioctl(&file, UI_SET_KEYBIT, code as libc::c_ulong)?;
        }
        if !rel.is_empty() {
            Self::ioctl(&file, UI_SET_EVBIT, EV_REL as libc::c_ulong)?;
        }
        for &code in rel {
            Self::ioctl(&file, UI_SET_RELBIT, code as libc::c_ulong)?;
        }
        if !abs.is_empty() {
            Self::ioctl(&file, UI_SET_EVBIT, EV_ABS as libc::c_ulong)?;
        }
        for axis in abs {
            Self::ioctl(&file, UI_SET_ABSBIT, axis.code as libc::c_ulong)?;
            let setup = AbsSetup { code: axis.code, absinfo: AbsInfo { value: 0, minimum: axis.min, maximum: axis.max, fuzz: axis.fuzz, flat: axis.flat, resolution: 0 } };
            Self::ioctl(&file, UI_ABS_SETUP, &raw const setup as libc::c_ulong)?;
        }
        let mut setup = Setup { id, name: [0; 80], ff_effects_max: 0 };
        let bytes = name.as_bytes();
        setup.name[..bytes.len().min(79)].copy_from_slice(&bytes[..bytes.len().min(79)]);
        Self::ioctl(&file, UI_DEV_SETUP, &raw const setup as libc::c_ulong)?;
        Self::ioctl(&file, UI_DEV_CREATE, 0)?;
        Ok(Device { file })
    }

    /// Sends the events (kind, code, value) as one report.
    fn emit(&mut self, events: &[(u16, u16, i32)]) -> std::io::Result<()> {
        let mut bytes = Vec::with_capacity((events.len() + 1) * std::mem::size_of::<Event>());
        for &(kind, code, value) in events.iter().chain([&(EV_SYN, 0, 0)]) {
            let event = Event { time: libc::timeval { tv_sec: 0, tv_usec: 0 }, kind, code, value };
            // SAFETY: Event is plain data without padding (two 8-byte, two 2-byte and one
            // 4-byte field), read as the bytes the kernel takes.
            bytes.extend_from_slice(unsafe { std::slice::from_raw_parts((&raw const event).cast::<u8>(), std::mem::size_of::<Event>()) });
        }
        self.file.write_all(&bytes)
    }

    /// The device's name in /sys/devices/virtual/input ("input23").
    #[cfg(test)]
    fn sysname(&self) -> Option<String> {
        let mut name = [0u8; 64];
        // SAFETY: UI_GET_SYSNAME writes at most the 64 bytes its number says into `name`.
        let n = unsafe { libc::ioctl(self.file.as_raw_fd(), ioc(READ, 44, name.len()) as libc::Ioctl, name.as_mut_ptr()) };
        (n >= 0).then(|| String::from_utf8_lossy(&name[..name.iter().position(|&b| b == 0).unwrap_or(0)]).into_owned())
    }
}

impl Drop for Device {
    fn drop(&mut self) {
        let _ = Self::ioctl(&self.file, UI_DEV_DESTROY, 0);
    }
}

fn mouse_button(code: &str) -> Option<u16> {
    match code {
        "MouseLeft" => Some(BTN_LEFT),
        "MouseRight" => Some(BTN_RIGHT),
        "MouseMiddle" => Some(BTN_MIDDLE),
        _ => None,
    }
}

/// The keyboard and mouse. Made when the app starts, so the desktop knows it long before the
/// first key; where /dev/uinput cannot be opened yet, it is tried again now and then (the
/// person may allow it while the app runs).
pub struct UinputSink {
    device: Option<Device>,
    tried: Option<Instant>,
    said: bool,
}

impl UinputSink {
    pub fn new() -> UinputSink {
        let mut sink = UinputSink { device: None, tried: None, said: false };
        sink.device();
        sink
    }

    fn make() -> std::io::Result<Device> {
        let mut buttons: Vec<u16> = keys::KEYS.iter().filter_map(|key| keys::evdev(key.code)).collect();
        buttons.extend([BTN_LEFT, BTN_RIGHT, BTN_MIDDLE]);
        let id = InputId { bustype: BUS_VIRTUAL, vendor: crate::proto::USB_VID, product: crate::proto::USB_PID, version: 1 };
        Device::create("PSP-Controller keyboard and mouse", id, &buttons, &[REL_X, REL_Y, REL_WHEEL, REL_WHEEL_HI_RES], &[])
    }

    fn device(&mut self) -> Option<&mut Device> {
        if self.device.is_none() && self.tried.is_none_or(|at| at.elapsed() >= Duration::from_secs(1)) {
            self.tried = Some(Instant::now());
            match Self::make() {
                Ok(device) => {
                    crate::log!("keys: a virtual keyboard and mouse made through uinput");
                    self.device = Some(device);
                }
                Err(e) if !self.said => {
                    self.said = true;
                    crate::log!("error: keys: the virtual keyboard and mouse could not be made ({UINPUT}: {e})");
                }
                Err(_) => {}
            }
        }
        self.device.as_mut()
    }

    fn emit(&mut self, events: &[(u16, u16, i32)]) {
        let Some(device) = self.device() else { return };
        if let Err(e) = device.emit(events) {
            crate::log!("error: keys: the virtual keyboard and mouse stopped ({e}); making a new one");
            self.device = None;
        }
    }
}

impl Sink for UinputSink {
    fn key(&mut self, code: &str, down: bool) {
        if let Some(code) = mouse_button(code).or_else(|| keys::evdev(code)) {
            self.emit(&[(EV_KEY, code, down as i32)]);
        }
    }

    fn mouse_move(&mut self, dx: i32, dy: i32) {
        let moves: Vec<(u16, u16, i32)> = [(EV_REL, REL_X, dx), (EV_REL, REL_Y, dy)].into_iter().filter(|m| m.2 != 0).collect();
        if !moves.is_empty() {
            self.emit(&moves);
        }
    }

    fn wheel(&mut self, notches: i32) {
        // A notch is 120 of the finer unit, which newer programs read instead.
        self.emit(&[(EV_REL, REL_WHEEL, notches), (EV_REL, REL_WHEEL_HI_RES, notches * 120)]);
    }

    /// The virtual controller is not this sink's (the engine gives it to input::VirtualPad).
    fn pad(&mut self, _pad: &Pad) {}
}

fn pad_problem(e: std::io::Error) -> PadProblem {
    if e.kind() == std::io::ErrorKind::PermissionDenied {
        PadProblem::Failed("Linux does not let PSP-Controller make a virtual controller yet: allow it with the button at the top of the window.".into())
    } else {
        PadProblem::Failed(format!("The virtual controller could not be made ({UINPUT}: {e})."))
    }
}

/// Whether a controller can be made: /dev/uinput opens. Nothing is plugged in.
pub fn check() -> Result<(), PadProblem> {
    open_uinput().map(drop).map_err(pad_problem)
}

pub struct UinputPad {
    device: Device,
}

pub fn plug_in() -> Result<UinputPad, PadProblem> {
    let buttons: Vec<u16> = PAD_BUTTONS.iter().map(|b| b.0).collect();
    // No fuzz: the values are exact already, and the kernel would smooth small changes away.
    let stick = |code| Axis { code, min: -32768, max: 32767, fuzz: 0, flat: 128 };
    let trigger = |code| Axis { code, min: 0, max: 255, fuzz: 0, flat: 0 };
    let hat = |code| Axis { code, min: -1, max: 1, fuzz: 0, flat: 0 };
    let axes = [stick(ABS_X), stick(ABS_Y), trigger(ABS_Z), stick(ABS_RX), stick(ABS_RY), trigger(ABS_RZ), hat(ABS_HAT0X), hat(ABS_HAT0Y)];
    // What a wired Xbox 360 controller says of itself.
    let id = InputId { bustype: BUS_USB, vendor: 0x045E, product: 0x028E, version: 0x0114 };
    let device = Device::create("Microsoft X-Box 360 pad", id, &buttons, &[], &axes).map_err(pad_problem)?;
    let mut pad = UinputPad { device };
    pad.update(&Pad::default()).map_err(PadProblem::Failed)?;
    Ok(pad)
}

/// The controller's state as the events a real one sends: Linux has a stick's up as less than
/// 0, and the D-pad as a hat.
fn pad_events(pad: &Pad) -> Vec<(u16, u16, i32)> {
    let mut events: Vec<(u16, u16, i32)> = PAD_BUTTONS.iter().map(|&(code, bit)| (EV_KEY, code, (pad.buttons & bit != 0) as i32)).collect();
    let held = |bit: u16| (pad.buttons & bit != 0) as i32;
    events.extend([
        (EV_ABS, ABS_X, pad.lx as i32),
        (EV_ABS, ABS_Y, -(pad.ly as i32)),
        (EV_ABS, ABS_Z, pad.lt as i32),
        (EV_ABS, ABS_RX, pad.rx as i32),
        (EV_ABS, ABS_RY, -(pad.ry as i32)),
        (EV_ABS, ABS_RZ, pad.rt as i32),
        (EV_ABS, ABS_HAT0X, held(PAD_RIGHT) - held(PAD_LEFT)),
        (EV_ABS, ABS_HAT0Y, held(PAD_DOWN) - held(PAD_UP)),
    ]);
    events
}

impl VirtualPad for UinputPad {
    fn update(&mut self, pad: &Pad) -> Result<(), String> {
        // The whole state each time: the kernel passes on only what changed.
        self.device.emit(&pad_events(pad)).map_err(|e| format!("The virtual controller stopped taking its state ({e})."))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Read;
    use std::path::PathBuf;

    /// The numbers linux/uinput.h and linux/input.h give on a 64-bit system.
    #[test]
    fn the_requests_and_structures_are_the_kernels() {
        assert_eq!(UI_DEV_CREATE, 0x5501);
        assert_eq!(UI_DEV_DESTROY, 0x5502);
        assert_eq!(UI_DEV_SETUP, 0x405C_5503);
        assert_eq!(UI_ABS_SETUP, 0x401C_5504);
        assert_eq!(UI_SET_EVBIT, 0x4004_5564);
        assert_eq!(UI_SET_KEYBIT, 0x4004_5565);
        assert_eq!(UI_SET_RELBIT, 0x4004_5566);
        assert_eq!(UI_SET_ABSBIT, 0x4004_5567);
        assert_eq!(std::mem::size_of::<Event>(), 24);
    }

    /// The controller's buttons are XInput's (keys::PAD), each on the button Linux's driver
    /// for an Xbox 360 controller has it on; its sticks point up with less than 0.
    #[test]
    fn the_controllers_state_becomes_the_events_of_a_real_one() {
        let bit = |code: &str| keys::PAD.iter().find(|p| p.0 == code).unwrap().2;
        for (name, code) in
            [("PadA", 0x130), ("PadB", 0x131), ("PadX", 0x133), ("PadY", 0x134), ("PadLB", 0x136), ("PadRB", 0x137), ("PadBack", 0x13a), ("PadStart", 0x13b), ("PadLS", 0x13d), ("PadRS", 0x13e)]
        {
            assert_eq!(PAD_BUTTONS.iter().find(|b| b.0 == code).unwrap().1, bit(name), "{name}");
        }
        assert_eq!((bit("PadUp"), bit("PadDown"), bit("PadLeft"), bit("PadRight")), (PAD_UP, PAD_DOWN, PAD_LEFT, PAD_RIGHT));
        let pad = Pad { buttons: bit("PadA") | bit("PadUp") | bit("PadLeft"), lt: 255, rt: 0, lx: 32767, ly: 32767, rx: -32767, ry: 0 };
        let events = pad_events(&pad);
        let value = |kind: u16, code: u16| events.iter().find(|e| e.0 == kind && e.1 == code).unwrap().2;
        assert_eq!(value(EV_KEY, 0x130), 1);
        assert_eq!(value(EV_KEY, 0x131), 0);
        assert_eq!(value(EV_KEY, 0x13c), 0);
        assert_eq!((value(EV_ABS, ABS_X), value(EV_ABS, ABS_Y)), (32767, -32767));
        assert_eq!((value(EV_ABS, ABS_RX), value(EV_ABS, ABS_RY)), (-32767, 0));
        assert_eq!((value(EV_ABS, ABS_Z), value(EV_ABS, ABS_RZ)), (255, 0));
        assert_eq!((value(EV_ABS, ABS_HAT0X), value(EV_ABS, ABS_HAT0Y)), (-1, -1));
        assert_eq!(pad_events(&Pad::default()).iter().filter(|e| e.2 != 0).count(), 0);
    }

    /// Opens the event device the kernel made for `device`. Where /dev has no node for it (a
    /// container), one is made in the temporary folder, which root may do.
    fn reader(device: &Device) -> File {
        let sysname = device.sysname().expect("the kernel names the device");
        let dir = PathBuf::from("/sys/devices/virtual/input").join(&sysname);
        let event = std::fs::read_dir(&dir)
            .unwrap()
            .flatten()
            .map(|e| e.file_name().to_string_lossy().into_owned())
            .find(|name| name.starts_with("event"))
            .expect("the device has an event node");
        let open = |path: &std::path::Path| OpenOptions::new().read(true).custom_flags(libc::O_NONBLOCK).open(path);
        if let Ok(file) = open(&PathBuf::from("/dev/input").join(&event)) {
            return file;
        }
        let numbers = std::fs::read_to_string(dir.join(&event).join("dev")).unwrap();
        let (major, minor) = numbers.trim().split_once(':').unwrap();
        let node = std::env::temp_dir().join(format!("pctl-{}-{event}", std::process::id()));
        let path = std::ffi::CString::new(node.to_string_lossy().as_bytes()).unwrap();
        // SAFETY: makes a character device node at a path of this test's own.
        let made = unsafe { libc::mknod(path.as_ptr(), libc::S_IFCHR | 0o600, libc::makedev(major.parse().unwrap(), minor.parse().unwrap())) };
        assert_eq!(made, 0, "mknod {}: {}", node.display(), std::io::Error::last_os_error());
        let file = open(&node).unwrap();
        std::fs::remove_file(node).unwrap();
        file
    }

    /// What the device sent since the last call: (kind, code, value), without the report marks.
    fn sent(reader: &mut File) -> Vec<(u16, u16, i32)> {
        std::thread::sleep(Duration::from_millis(50));
        let mut events = Vec::new();
        let mut bytes = [0u8; 24 * 64];
        while let Ok(n) = reader.read(&mut bytes) {
            if n == 0 {
                break;
            }
            for e in bytes[..n].chunks_exact(24) {
                let kind = u16::from_ne_bytes([e[16], e[17]]);
                if kind != EV_SYN {
                    events.push((kind, u16::from_ne_bytes([e[18], e[19]]), i32::from_ne_bytes([e[20], e[21], e[22], e[23]])));
                }
            }
        }
        events
    }

    /// With /dev/uinput (run with `cargo test -- --ignored` as a user who may open it): the
    /// keyboard and mouse and the controller are made, and what the kernel then hands to
    /// programs is read back from their event devices.
    #[test]
    #[ignore = "needs /dev/uinput"]
    fn the_devices_send_what_they_are_told() {
        assert_eq!(uinput_access(), UinputAccess::Open, "{UINPUT} cannot be opened");
        let mut sink = UinputSink::new();
        let mut keyboard = reader(sink.device.as_ref().expect("the keyboard and mouse were made"));
        sink.key("KeyW", true);
        sink.key("KeyW", false);
        sink.key("ArrowUp", true);
        sink.key("ArrowUp", false);
        sink.key("MouseLeft", true);
        sink.key("MouseLeft", false);
        sink.key("PadA", true);
        sink.key("Nonsense", true);
        sink.mouse_move(5, -3);
        sink.mouse_move(0, 0);
        sink.wheel(-1);
        assert_eq!(
            sent(&mut keyboard),
            [
                (EV_KEY, 17, 1),
                (EV_KEY, 17, 0),
                (EV_KEY, 103, 1),
                (EV_KEY, 103, 0),
                (EV_KEY, BTN_LEFT, 1),
                (EV_KEY, BTN_LEFT, 0),
                (EV_REL, REL_X, 5),
                (EV_REL, REL_Y, -3),
                (EV_REL, REL_WHEEL, -1),
                (EV_REL, REL_WHEEL_HI_RES, -120),
            ]
        );
        // Every key the window offers is one the device has: each press comes out again.
        for key in keys::KEYS {
            sink.key(key.code, true);
            sink.key(key.code, false);
            let code = keys::evdev(key.code).unwrap();
            assert_eq!(sent(&mut keyboard), [(EV_KEY, code, 1), (EV_KEY, code, 0)], "{}", key.code);
        }

        check().expect("a controller can be made");
        let mut pad = plug_in().expect("the controller is plugged in");
        let name = std::fs::read_to_string(PathBuf::from("/sys/devices/virtual/input").join(pad.device.sysname().unwrap()).join("name")).unwrap();
        assert_eq!(name.trim(), "Microsoft X-Box 360 pad");
        let mut events = reader(&pad.device);
        let bit = |code: &str| keys::PAD.iter().find(|p| p.0 == code).unwrap().2;
        pad.update(&Pad { buttons: bit("PadA") | bit("PadRight"), lt: 200, rt: 0, lx: 12000, ly: 32767, rx: 0, ry: -32767 }).unwrap();
        assert_eq!(
            sent(&mut events),
            [(EV_KEY, 0x130, 1), (EV_ABS, ABS_X, 12000), (EV_ABS, ABS_Y, -32767), (EV_ABS, ABS_Z, 200), (EV_ABS, ABS_RY, 32767), (EV_ABS, ABS_HAT0X, 1)]
        );
        pad.update(&Pad::default()).unwrap();
        assert_eq!(
            sent(&mut events),
            [(EV_KEY, 0x130, 0), (EV_ABS, ABS_X, 0), (EV_ABS, ABS_Y, 0), (EV_ABS, ABS_Z, 0), (EV_ABS, ABS_RY, 0), (EV_ABS, ABS_HAT0X, 0)]
        );
        let sysname = pad.device.sysname().unwrap();
        drop(pad);
        std::thread::sleep(Duration::from_millis(100));
        assert!(!PathBuf::from("/sys/devices/virtual/input").join(sysname).exists(), "unplugged with its holder");
    }
}
