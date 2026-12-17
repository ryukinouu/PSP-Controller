//! What a PSP button can press, named as the browser names keys (KeyboardEvent.code: "KeyW",
//! "Space", "ArrowUp"), so the window can catch a key to bind it, and the same names work on
//! every system: each input layer (input/) turns them into its own codes. Besides the keys:
//! the mouse's buttons ("MouseLeft", "MouseRight", "MouseMiddle") and wheel ("WheelUp",
//! "WheelDown"), and the buttons of a virtual Xbox controller ("PadA" .. "PadRStickRight",
//! see `PAD`).

/// A key: its name, what the window shows, and on Windows its virtual-key code, its scan code
/// (set 1) and whether it is an "extended" key.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Key {
    pub code: &'static str,
    pub label: &'static str,
    pub vk: u16,
    pub scan: u16,
    pub extended: bool,
}

const fn k(code: &'static str, label: &'static str, vk: u16, scan: u16, extended: bool) -> Key {
    Key { code, label, vk, scan, extended }
}

pub const KEYS: &[Key] = &[
    k("KeyA", "A", 0x41, 0x1E, false),
    k("KeyB", "B", 0x42, 0x30, false),
    k("KeyC", "C", 0x43, 0x2E, false),
    k("KeyD", "D", 0x44, 0x20, false),
    k("KeyE", "E", 0x45, 0x12, false),
    k("KeyF", "F", 0x46, 0x21, false),
    k("KeyG", "G", 0x47, 0x22, false),
    k("KeyH", "H", 0x48, 0x23, false),
    k("KeyI", "I", 0x49, 0x17, false),
    k("KeyJ", "J", 0x4A, 0x24, false),
    k("KeyK", "K", 0x4B, 0x25, false),
    k("KeyL", "L", 0x4C, 0x26, false),
    k("KeyM", "M", 0x4D, 0x32, false),
    k("KeyN", "N", 0x4E, 0x31, false),
    k("KeyO", "O", 0x4F, 0x18, false),
    k("KeyP", "P", 0x50, 0x19, false),
    k("KeyQ", "Q", 0x51, 0x10, false),
    k("KeyR", "R", 0x52, 0x13, false),
    k("KeyS", "S", 0x53, 0x1F, false),
    k("KeyT", "T", 0x54, 0x14, false),
    k("KeyU", "U", 0x55, 0x16, false),
    k("KeyV", "V", 0x56, 0x2F, false),
    k("KeyW", "W", 0x57, 0x11, false),
    k("KeyX", "X", 0x58, 0x2D, false),
    k("KeyY", "Y", 0x59, 0x15, false),
    k("KeyZ", "Z", 0x5A, 0x2C, false),
    k("Digit1", "1", 0x31, 0x02, false),
    k("Digit2", "2", 0x32, 0x03, false),
    k("Digit3", "3", 0x33, 0x04, false),
    k("Digit4", "4", 0x34, 0x05, false),
    k("Digit5", "5", 0x35, 0x06, false),
    k("Digit6", "6", 0x36, 0x07, false),
    k("Digit7", "7", 0x37, 0x08, false),
    k("Digit8", "8", 0x38, 0x09, false),
    k("Digit9", "9", 0x39, 0x0A, false),
    k("Digit0", "0", 0x30, 0x0B, false),
    k("Enter", "Enter", 0x0D, 0x1C, false),
    k("Escape", "Esc", 0x1B, 0x01, false),
    k("Backspace", "Backspace", 0x08, 0x0E, false),
    k("Tab", "Tab", 0x09, 0x0F, false),
    k("Space", "Space", 0x20, 0x39, false),
    k("Minus", "-", 0xBD, 0x0C, false),
    k("Equal", "=", 0xBB, 0x0D, false),
    k("BracketLeft", "[", 0xDB, 0x1A, false),
    k("BracketRight", "]", 0xDD, 0x1B, false),
    k("Backslash", "\\", 0xDC, 0x2B, false),
    k("Semicolon", ";", 0xBA, 0x27, false),
    k("Quote", "'", 0xDE, 0x28, false),
    k("Backquote", "`", 0xC0, 0x29, false),
    k("Comma", ",", 0xBC, 0x33, false),
    k("Period", ".", 0xBE, 0x34, false),
    k("Slash", "/", 0xBF, 0x35, false),
    k("CapsLock", "Caps Lock", 0x14, 0x3A, false),
    k("F1", "F1", 0x70, 0x3B, false),
    k("F2", "F2", 0x71, 0x3C, false),
    k("F3", "F3", 0x72, 0x3D, false),
    k("F4", "F4", 0x73, 0x3E, false),
    k("F5", "F5", 0x74, 0x3F, false),
    k("F6", "F6", 0x75, 0x40, false),
    k("F7", "F7", 0x76, 0x41, false),
    k("F8", "F8", 0x77, 0x42, false),
    k("F9", "F9", 0x78, 0x43, false),
    k("F10", "F10", 0x79, 0x44, false),
    k("F11", "F11", 0x7A, 0x57, false),
    k("F12", "F12", 0x7B, 0x58, false),
    k("Insert", "Insert", 0x2D, 0x52, true),
    k("Home", "Home", 0x24, 0x47, true),
    k("PageUp", "Page Up", 0x21, 0x49, true),
    k("Delete", "Delete", 0x2E, 0x53, true),
    k("End", "End", 0x23, 0x4F, true),
    k("PageDown", "Page Down", 0x22, 0x51, true),
    k("ArrowRight", "→", 0x27, 0x4D, true),
    k("ArrowLeft", "←", 0x25, 0x4B, true),
    k("ArrowDown", "↓", 0x28, 0x50, true),
    k("ArrowUp", "↑", 0x26, 0x48, true),
    k("ShiftLeft", "Shift", 0xA0, 0x2A, false),
    k("ShiftRight", "Right Shift", 0xA1, 0x36, false),
    k("ControlLeft", "Ctrl", 0xA2, 0x1D, false),
    k("ControlRight", "Right Ctrl", 0xA3, 0x1D, true),
    k("AltLeft", "Alt", 0xA4, 0x38, false),
    k("AltRight", "Right Alt", 0xA5, 0x38, true),
    k("Numpad0", "Num 0", 0x60, 0x52, false),
    k("Numpad1", "Num 1", 0x61, 0x4F, false),
    k("Numpad2", "Num 2", 0x62, 0x50, false),
    k("Numpad3", "Num 3", 0x63, 0x51, false),
    k("Numpad4", "Num 4", 0x64, 0x4B, false),
    k("Numpad5", "Num 5", 0x65, 0x4C, false),
    k("Numpad6", "Num 6", 0x66, 0x4D, false),
    k("Numpad7", "Num 7", 0x67, 0x47, false),
    k("Numpad8", "Num 8", 0x68, 0x48, false),
    k("Numpad9", "Num 9", 0x69, 0x49, false),
    k("NumpadAdd", "Num +", 0x6B, 0x4E, false),
    k("NumpadSubtract", "Num -", 0x6D, 0x4A, false),
    k("NumpadMultiply", "Num *", 0x6A, 0x37, false),
    k("NumpadDivide", "Num /", 0x6F, 0x35, true),
    k("NumpadDecimal", "Num .", 0x6E, 0x53, false),
    k("NumpadEnter", "Num Enter", 0x0D, 0x1C, true),
];

pub const MOUSE: &[(&str, &str)] = &[
    ("MouseLeft", "Left click"),
    ("MouseRight", "Right click"),
    ("MouseMiddle", "Middle click"),
    ("WheelUp", "Wheel up"),
    ("WheelDown", "Wheel down"),
];

/// The virtual Xbox controller's buttons: name, what the window shows, and the bit in the
/// controller's report (XInput's XINPUT_GAMEPAD_* values). The triggers ("PadLT", "PadRT")
/// and the right stick's four ways ("PadRStick..") have no bit: a button pulls the trigger
/// all the way, or pushes the right stick all the way that way. The Guide button is left out:
/// Windows opens its Game Bar with it.
pub const PAD: &[(&str, &str, u16)] = &[
    ("PadA", "Pad A", 0x1000),
    ("PadB", "Pad B", 0x2000),
    ("PadX", "Pad X", 0x4000),
    ("PadY", "Pad Y", 0x8000),
    ("PadLB", "Pad LB", 0x0100),
    ("PadRB", "Pad RB", 0x0200),
    ("PadLT", "Pad LT", 0),
    ("PadRT", "Pad RT", 0),
    ("PadBack", "Pad Back", 0x0020),
    ("PadStart", "Pad Start", 0x0010),
    ("PadLS", "Pad left stick click", 0x0040),
    ("PadRS", "Pad right stick click", 0x0080),
    ("PadUp", "Pad \u{2191}", 0x0001),
    ("PadDown", "Pad \u{2193}", 0x0002),
    ("PadLeft", "Pad \u{2190}", 0x0004),
    ("PadRight", "Pad \u{2192}", 0x0008),
    ("PadRStickUp", "Right stick \u{2191}", 0),
    ("PadRStickDown", "Right stick \u{2193}", 0),
    ("PadRStickLeft", "Right stick \u{2190}", 0),
    ("PadRStickRight", "Right stick \u{2192}", 0),
];

/// Whether `code` is one of the virtual controller's.
pub fn is_pad(code: &str) -> bool {
    code.starts_with("Pad") && PAD.iter().any(|p| p.0 == code)
}

/// Keys a button may never press: the Windows key (it takes the game out of full screen and
/// opens the Start menu) and the menu key.
pub const REFUSED: &[&str] = &["MetaLeft", "MetaRight", "OSLeft", "OSRight", "ContextMenu"];

pub fn find(code: &str) -> Option<&'static Key> {
    KEYS.iter().find(|key| key.code == code)
}

/// Whether `code` names something a button can press ("" is nothing, also fine).
pub fn valid(code: &str) -> bool {
    code.is_empty() || find(code).is_some() || MOUSE.iter().any(|m| m.0 == code) || is_pad(code)
}

/// What the window shows for `code`.
pub fn label(code: &str) -> String {
    if code.is_empty() {
        return "Nothing".into();
    }
    find(code)
        .map(|key| key.label.to_string())
        .or_else(|| MOUSE.iter().find(|m| m.0 == code).map(|m| m.1.to_string()))
        .or_else(|| PAD.iter().find(|p| p.0 == code).map(|p| p.1.to_string()))
        .unwrap_or_else(|| code.to_string())
}

/// The key's code on Linux (evdev, linux/input-event-codes.h), as input/linux.rs sends it
/// through uinput. For the keys of a PC keyboard's main block and number pad evdev's codes are
/// the keyboard's own scan codes, which the table has; the keys Windows marks "extended" have
/// codes of their own.
#[cfg_attr(not(any(target_os = "linux", test)), allow(dead_code))]
pub fn evdev(code: &str) -> Option<u16> {
    let own = match code {
        "NumpadEnter" => 96,
        "ControlRight" => 97,
        "NumpadDivide" => 98,
        "AltRight" => 100,
        "Home" => 102,
        "ArrowUp" => 103,
        "PageUp" => 104,
        "ArrowLeft" => 105,
        "ArrowRight" => 106,
        "End" => 107,
        "ArrowDown" => 108,
        "PageDown" => 109,
        "Insert" => 110,
        "Delete" => 111,
        _ => 0,
    };
    if own != 0 {
        return Some(own);
    }
    find(code).filter(|key| !key.extended).map(|key| key.scan)
}

/// The keys' codes on macOS (the virtual key codes of Carbon's Events.h, which CGEvent takes;
/// they name places on the keyboard, as the names here do).
#[cfg_attr(not(any(target_os = "macos", test)), allow(dead_code))]
const MAC: &[(&str, u16)] = &[
    ("KeyA", 0x00),
    ("KeyS", 0x01),
    ("KeyD", 0x02),
    ("KeyF", 0x03),
    ("KeyH", 0x04),
    ("KeyG", 0x05),
    ("KeyZ", 0x06),
    ("KeyX", 0x07),
    ("KeyC", 0x08),
    ("KeyV", 0x09),
    ("KeyB", 0x0B),
    ("KeyQ", 0x0C),
    ("KeyW", 0x0D),
    ("KeyE", 0x0E),
    ("KeyR", 0x0F),
    ("KeyY", 0x10),
    ("KeyT", 0x11),
    ("Digit1", 0x12),
    ("Digit2", 0x13),
    ("Digit3", 0x14),
    ("Digit4", 0x15),
    ("Digit6", 0x16),
    ("Digit5", 0x17),
    ("Equal", 0x18),
    ("Digit9", 0x19),
    ("Digit7", 0x1A),
    ("Minus", 0x1B),
    ("Digit8", 0x1C),
    ("Digit0", 0x1D),
    ("BracketRight", 0x1E),
    ("KeyO", 0x1F),
    ("KeyU", 0x20),
    ("BracketLeft", 0x21),
    ("KeyI", 0x22),
    ("KeyP", 0x23),
    ("Enter", 0x24),
    ("KeyL", 0x25),
    ("KeyJ", 0x26),
    ("Quote", 0x27),
    ("KeyK", 0x28),
    ("Semicolon", 0x29),
    ("Backslash", 0x2A),
    ("Comma", 0x2B),
    ("Slash", 0x2C),
    ("KeyN", 0x2D),
    ("KeyM", 0x2E),
    ("Period", 0x2F),
    ("Tab", 0x30),
    ("Space", 0x31),
    ("Backquote", 0x32),
    ("Backspace", 0x33),
    ("Escape", 0x35),
    ("ShiftLeft", 0x38),
    ("CapsLock", 0x39),
    ("AltLeft", 0x3A),
    ("ControlLeft", 0x3B),
    ("ShiftRight", 0x3C),
    ("AltRight", 0x3D),
    ("ControlRight", 0x3E),
    ("NumpadDecimal", 0x41),
    ("NumpadMultiply", 0x43),
    ("NumpadAdd", 0x45),
    ("NumpadDivide", 0x4B),
    ("NumpadEnter", 0x4C),
    ("NumpadSubtract", 0x4E),
    ("Numpad0", 0x52),
    ("Numpad1", 0x53),
    ("Numpad2", 0x54),
    ("Numpad3", 0x55),
    ("Numpad4", 0x56),
    ("Numpad5", 0x57),
    ("Numpad6", 0x58),
    ("Numpad7", 0x59),
    ("Numpad8", 0x5B),
    ("Numpad9", 0x5C),
    ("F5", 0x60),
    ("F6", 0x61),
    ("F7", 0x62),
    ("F3", 0x63),
    ("F8", 0x64),
    ("F9", 0x65),
    ("F11", 0x67),
    ("F10", 0x6D),
    ("F12", 0x6F),
    ("Insert", 0x72),
    ("Home", 0x73),
    ("PageUp", 0x74),
    ("Delete", 0x75),
    ("F4", 0x76),
    ("End", 0x77),
    ("F2", 0x78),
    ("PageDown", 0x79),
    ("F1", 0x7A),
    ("ArrowLeft", 0x7B),
    ("ArrowRight", 0x7C),
    ("ArrowDown", 0x7D),
    ("ArrowUp", 0x7E),
];

/// The key's code on macOS, as input/macos.rs sends it.
#[cfg_attr(not(any(target_os = "macos", test)), allow(dead_code))]
pub fn mac(code: &str) -> Option<u16> {
    MAC.iter().find(|key| key.0 == code).map(|key| key.1)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn names_are_unique_and_known() {
        for (i, a) in KEYS.iter().enumerate() {
            assert!(KEYS[i + 1..].iter().all(|b| b.code != a.code), "{} twice", a.code);
        }
        assert!(valid("KeyW") && valid("Space") && valid("MouseLeft") && valid("WheelDown") && valid("PadA") && valid("PadRStickUp") && valid(""));
        assert!(!valid("MetaLeft") && !valid("Nonsense") && !valid("PadGuide") && !valid("Pad"));
        let all: Vec<&str> = KEYS.iter().map(|k| k.code).chain(MOUSE.iter().map(|m| m.0)).chain(PAD.iter().map(|p| p.0)).collect();
        for (i, a) in all.iter().enumerate() {
            assert!(!all[i + 1..].contains(a), "{a} twice");
        }
        assert!(is_pad("PadLT") && !is_pad("KeyP") && !is_pad("Pause"));
        assert_eq!(label("PadA"), "Pad A");
        assert_eq!(label("ArrowUp"), "↑");
        assert_eq!(label(""), "Nothing");
        assert!(find("ArrowLeft").unwrap().extended);
        assert_eq!(find("KeyW").unwrap().scan, 0x11);
    }
    /// Every key the window offers has a code on Linux, none twice; a few are checked against
    /// linux/input-event-codes.h by hand.
    #[test]
    fn every_key_has_its_linux_code() {
        let codes: Vec<(&str, u16)> = KEYS.iter().map(|k| (k.code, evdev(k.code).unwrap_or_else(|| panic!("{} has no evdev code", k.code)))).collect();
        for (i, a) in codes.iter().enumerate() {
            assert!(a.1 > 0 && a.1 < 0x100, "{} is {}", a.0, a.1);
            assert!(codes[i + 1..].iter().all(|b| b.1 != a.1), "{} shares its code {}", a.0, a.1);
        }
        let known = [
            ("Escape", 1),
            ("Digit1", 2),
            ("Digit0", 11),
            ("Backspace", 14),
            ("Tab", 15),
            ("KeyQ", 16),
            ("KeyW", 17),
            ("Enter", 28),
            ("ControlLeft", 29),
            ("KeyA", 30),
            ("Backquote", 41),
            ("ShiftLeft", 42),
            ("KeyZ", 44),
            ("ShiftRight", 54),
            ("NumpadMultiply", 55),
            ("AltLeft", 56),
            ("Space", 57),
            ("CapsLock", 58),
            ("F1", 59),
            ("F10", 68),
            ("Numpad7", 71),
            ("Numpad0", 82),
            ("NumpadDecimal", 83),
            ("F11", 87),
            ("F12", 88),
            ("NumpadEnter", 96),
            ("ControlRight", 97),
            ("NumpadDivide", 98),
            ("AltRight", 100),
            ("ArrowUp", 103),
            ("ArrowLeft", 105),
            ("ArrowRight", 106),
            ("ArrowDown", 108),
            ("Insert", 110),
            ("Delete", 111),
        ];
        for (code, want) in known {
            assert_eq!(evdev(code), Some(want), "{code}");
        }
        assert_eq!(evdev("MouseLeft"), None);
        assert_eq!(evdev("PadA"), None);
    }

    /// Every key the window offers has a code on macOS, none twice, and the table names no
    /// key the window does not have.
    #[test]
    fn every_key_has_its_mac_code() {
        for key in KEYS {
            assert!(mac(key.code).is_some(), "{} has no macOS code", key.code);
        }
        for (i, a) in MAC.iter().enumerate() {
            assert!(find(a.0).is_some(), "{} is not a key", a.0);
            assert!(MAC[i + 1..].iter().all(|b| b.1 != a.1 && b.0 != a.0), "{} twice", a.0);
        }
        assert_eq!(mac("KeyW"), Some(0x0D));
        assert_eq!(mac("Space"), Some(0x31));
        assert_eq!(mac("ArrowUp"), Some(0x7E));
        assert_eq!(mac("MouseLeft"), None);
    }
}
