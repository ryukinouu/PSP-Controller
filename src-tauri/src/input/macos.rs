//! Key presses, mouse moves and the wheel on macOS, with CGEvent: each is made as an event of
//! the keyboard or mouse and posted where the system takes those of real ones. macOS passes
//! them on only once PSP-Controller is switched on under Privacy & Security, Accessibility
//! (access.rs asks for that); until then they go nowhere.
//!
//! There is no virtual controller on macOS: making one needs a driver that Apple has to
//! approve (input/mod.rs says so to the window).

use std::ffi::c_void;

use crate::keys;
use crate::mapping::{Pad, Sink};

#[repr(C)]
#[derive(Clone, Copy)]
struct Point {
    x: f64,
    y: f64,
}

/// A structure of CoreFoundation's that is only ever pointed at.
#[repr(C)]
struct Opaque {
    _private: [u8; 0],
}

type Ref = *const c_void;

#[link(name = "CoreGraphics", kind = "framework")]
extern "C" {
    fn CGEventSourceCreate(state: i32) -> Ref;
    fn CGEventCreate(source: Ref) -> Ref;
    fn CGEventCreateKeyboardEvent(source: Ref, key: u16, down: bool) -> Ref;
    fn CGEventCreateMouseEvent(source: Ref, kind: u32, at: Point, button: u32) -> Ref;
    fn CGEventCreateScrollWheelEvent2(source: Ref, units: u32, wheels: u32, wheel1: i32, wheel2: i32, wheel3: i32) -> Ref;
    fn CGEventGetLocation(event: Ref) -> Point;
    fn CGEventSetIntegerValueField(event: Ref, field: u32, value: i64);
    fn CGEventPost(tap: u32, event: Ref);
}

#[link(name = "CoreFoundation", kind = "framework")]
extern "C" {
    static kCFBooleanTrue: Ref;
    static kCFTypeDictionaryKeyCallBacks: Opaque;
    static kCFTypeDictionaryValueCallBacks: Opaque;
    fn CFDictionaryCreate(allocator: Ref, keys: *const Ref, values: *const Ref, count: isize, key_calls: *const Opaque, value_calls: *const Opaque) -> Ref;
    fn CFRelease(object: Ref);
}

#[link(name = "ApplicationServices", kind = "framework")]
extern "C" {
    static kAXTrustedCheckOptionPrompt: Ref;
    fn AXIsProcessTrusted() -> u8;
    fn AXIsProcessTrustedWithOptions(options: Ref) -> u8;
}

/// kCGEventSourceStateHIDSystemState: the events count as the hardware's, so a Shift held
/// here is held for the keys that follow.
const HID_STATE: i32 = 1;
/// kCGHIDEventTap.
const HID_TAP: u32 = 0;
const LEFT_DOWN: u32 = 1;
const LEFT_UP: u32 = 2;
const RIGHT_DOWN: u32 = 3;
const RIGHT_UP: u32 = 4;
const MOVED: u32 = 5;
const LEFT_DRAGGED: u32 = 6;
const RIGHT_DRAGGED: u32 = 7;
const OTHER_DOWN: u32 = 25;
const OTHER_UP: u32 = 26;
const OTHER_DRAGGED: u32 = 27;
/// kCGMouseEventDeltaX and kCGMouseEventDeltaY: how far the mouse moved, which a game that
/// holds the pointer in place reads instead of where it is.
const DELTA_X: u32 = 4;
const DELTA_Y: u32 = 5;
/// kCGScrollEventUnitLine.
const LINES: u32 = 1;

/// Whether PSP-Controller is switched on under Accessibility.
pub fn accessibility_allowed() -> bool {
    // SAFETY: a plain query.
    unsafe { AXIsProcessTrusted() != 0 }
}

/// Has macOS show its own note about Accessibility, which also puts PSP-Controller in the list
/// to be switched on.
pub fn ask_for_accessibility() {
    // SAFETY: a dictionary of one key and value that CoreFoundation owns for good, made with
    // its own ways of keeping them, and released here.
    unsafe {
        let keys = [kAXTrustedCheckOptionPrompt];
        let values = [kCFBooleanTrue];
        let options = CFDictionaryCreate(std::ptr::null(), keys.as_ptr(), values.as_ptr(), 1, &raw const kCFTypeDictionaryKeyCallBacks, &raw const kCFTypeDictionaryValueCallBacks);
        if !options.is_null() {
            AXIsProcessTrustedWithOptions(options);
            CFRelease(options);
        }
    }
}

pub struct EventSink {
    source: Ref,
    left: bool,
    right: bool,
    middle: bool,
}

// SAFETY: the event source is only used by the one thread that holds the sink at a time (the
// engine keeps it under its lock); CGEventSource may be used from any thread.
unsafe impl Send for EventSink {}

impl EventSink {
    pub fn new() -> EventSink {
        // SAFETY: makes an object this sink owns (null if the system refuses, which the calls
        // below take as "no source").
        EventSink { source: unsafe { CGEventSourceCreate(HID_STATE) }, left: false, right: false, middle: false }
    }

    fn post(&self, event: Ref) {
        if event.is_null() {
            return;
        }
        // SAFETY: an event made just now, posted and released.
        unsafe {
            CGEventPost(HID_TAP, event);
            CFRelease(event);
        }
    }

    /// Where the pointer is.
    fn pointer(&self) -> Point {
        // SAFETY: an empty event holds the pointer's place; it is released at once.
        unsafe {
            let event = CGEventCreate(std::ptr::null());
            if event.is_null() {
                return Point { x: 0.0, y: 0.0 };
            }
            let at = CGEventGetLocation(event);
            CFRelease(event);
            at
        }
    }

    fn mouse(&self, kind: u32, at: Point, button: u32, dx: i32, dy: i32) {
        // SAFETY: plain calls on an event made here.
        unsafe {
            let event = CGEventCreateMouseEvent(self.source, kind, at, button);
            if !event.is_null() {
                CGEventSetIntegerValueField(event, DELTA_X, dx as i64);
                CGEventSetIntegerValueField(event, DELTA_Y, dy as i64);
            }
            self.post(event);
        }
    }
}

impl Drop for EventSink {
    fn drop(&mut self) {
        if !self.source.is_null() {
            // SAFETY: made in `new`, released once.
            unsafe { CFRelease(self.source) };
        }
    }
}

impl Sink for EventSink {
    fn key(&mut self, code: &str, down: bool) {
        let button = match code {
            "MouseLeft" => Some((0, if down { LEFT_DOWN } else { LEFT_UP })),
            "MouseRight" => Some((1, if down { RIGHT_DOWN } else { RIGHT_UP })),
            "MouseMiddle" => Some((2, if down { OTHER_DOWN } else { OTHER_UP })),
            _ => None,
        };
        if let Some((button, kind)) = button {
            match button {
                0 => self.left = down,
                1 => self.right = down,
                _ => self.middle = down,
            }
            self.mouse(kind, self.pointer(), button, 0, 0);
            return;
        }
        let Some(key) = keys::mac(code) else { return };
        // SAFETY: makes an event this call posts and releases.
        self.post(unsafe { CGEventCreateKeyboardEvent(self.source, key, down) });
    }

    fn mouse_move(&mut self, dx: i32, dy: i32) {
        if dx == 0 && dy == 0 {
            return;
        }
        let from = self.pointer();
        let at = Point { x: from.x + dx as f64, y: from.y + dy as f64 };
        // With a button held, a move is a drag of that button.
        let (kind, button) = if self.left {
            (LEFT_DRAGGED, 0)
        } else if self.right {
            (RIGHT_DRAGGED, 1)
        } else if self.middle {
            (OTHER_DRAGGED, 2)
        } else {
            (MOVED, 0)
        };
        self.mouse(kind, at, button, dx, dy);
    }

    fn wheel(&mut self, notches: i32) {
        // SAFETY: makes an event this call posts and releases; one wheel, in lines.
        self.post(unsafe { CGEventCreateScrollWheelEvent2(self.source, LINES, 1, notches, 0, 0) });
    }

    /// There is no virtual controller on macOS.
    fn pad(&mut self, _pad: &Pad) {}
}
