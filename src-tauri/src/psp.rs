//! The PSP app's own C, built for this computer by build.rs: the frame decoder
//! (psp/common/pctl_frame.c), the button filter (psp/app/filter.c) and the sound ring
//! (psp/app/ring.c). The tests check the encoder against the decoder the PSP runs, and the
//! pretend PSP (pretend.rs) shows what the PSP would show.

use std::os::raw::{c_int, c_uint};

use crate::proto::{PIC_H, PIC_W};

#[repr(C)]
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
pub struct FrameInfo {
    pub frame: u32,
    pub input_seq: u32,
    pub pc_time_ms: u32,
    pub tiles: u16,
    pub flags: u8,
}

#[repr(C)]
#[derive(Debug, Default, Clone, Copy)]
struct InputFilterC {
    prev: u32,
    swallowed: u32,
    menu: c_int,
}

/// What filter_step() gives: the buttons as the PC is to see them.
#[repr(C)]
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
pub struct FilterOut {
    pub buttons: u32,
    pub downs: u32,
    pub pressed: u32,
    pub menu_changed: c_int,
}

#[repr(C)]
struct AudioRingC {
    frames: *mut u32,
    size: u32,
    w: u32,
    r: u32,
    start: u32,
    most: u32,
    playing: c_int,
    underruns: u32,
    dropped: u32,
    overflowed: u32,
}

extern "C" {
    fn pctl_frame_apply(picture: *mut u16, stride: c_int, payload: *const u8, length: u32, info: *mut FrameInfo) -> c_int;
    fn filter_reset(f: *mut InputFilterC);
    fn filter_step(f: *mut InputFilterC, raw: u32) -> FilterOut;
    fn filter_set_menu(f: *mut InputFilterC, open: c_int);
    fn ring_init(q: *mut AudioRingC, storage: *mut u32, size: u32, start: u32, most: u32);
    fn ring_level(q: *const AudioRingC) -> u32;
    fn ring_write(q: *mut AudioRingC, frames: *const u32, n: u32);
    fn ring_read(q: *mut AudioRingC, out: *mut u32, n: u32) -> u32;
    fn ring_clear(q: *mut AudioRingC);
    fn pctl_layout(out: *mut c_uint, room: c_uint) -> c_uint;
}

/// Applies a FRAME message's payload (after the 8-byte header) to a 480x272 picture, as the
/// PSP does. Err is the decoder's error code.
pub fn apply_frame(picture: &mut [u16], payload: &[u8]) -> Result<FrameInfo, i32> {
    assert!(picture.len() >= PIC_W * PIC_H);
    let mut info = FrameInfo::default();
    // SAFETY: the picture holds 480x272 pixels at a stride of 480, and the decoder reads at
    // most `length` bytes of the payload; both live through the call.
    let r = unsafe { pctl_frame_apply(picture.as_mut_ptr(), PIC_W as c_int, payload.as_ptr(), payload.len() as u32, &mut info) };
    if r == 0 {
        Ok(info)
    } else {
        Err(r)
    }
}

/// The PSP's button filter (SELECT + START for its menu).
#[derive(Debug, Default)]
pub struct Filter(InputFilterC);

impl Filter {
    pub fn new() -> Self {
        let mut f = Filter::default();
        // SAFETY: a plain struct of ours.
        unsafe { filter_reset(&mut f.0) };
        f
    }
    pub fn step(&mut self, raw: u32) -> FilterOut {
        // SAFETY: as above.
        unsafe { filter_step(&mut self.0, raw) }
    }
    pub fn set_menu(&mut self, open: bool) {
        // SAFETY: as above.
        unsafe { filter_set_menu(&mut self.0, open as c_int) }
    }
    pub fn menu(&self) -> bool {
        self.0.menu != 0
    }
}

/// The PSP's sound ring.
pub struct Ring {
    ring: Box<AudioRingC>,
    _storage: Box<[u32]>,
}

// SAFETY: the ring's pointer is into its own boxed storage, which moves with it.
unsafe impl Send for Ring {}

impl Ring {
    pub fn new(size: u32, start: u32, most: u32) -> Self {
        let mut storage = vec![0u32; size as usize].into_boxed_slice();
        let mut ring = Box::new(AudioRingC {
            frames: std::ptr::null_mut(),
            size: 0,
            w: 0,
            r: 0,
            start: 0,
            most: 0,
            playing: 0,
            underruns: 0,
            dropped: 0,
            overflowed: 0,
        });
        // SAFETY: the storage holds `size` frames and is kept (boxed) as long as the ring.
        unsafe { ring_init(&mut *ring, storage.as_mut_ptr(), size, start, most) };
        Ring { ring, _storage: storage }
    }
    pub fn level(&self) -> u32 {
        // SAFETY: the ring is initialised.
        unsafe { ring_level(&*self.ring) }
    }
    pub fn write(&mut self, frames: &[u32]) {
        // SAFETY: `frames` holds as many frames as stated.
        unsafe { ring_write(&mut *self.ring, frames.as_ptr(), frames.len() as u32) }
    }
    pub fn read(&mut self, out: &mut [u32]) -> u32 {
        // SAFETY: `out` holds as many frames as stated.
        unsafe { ring_read(&mut *self.ring, out.as_mut_ptr(), out.len() as u32) }
    }
    pub fn clear(&mut self) {
        // SAFETY: the ring is initialised.
        unsafe { ring_clear(&mut *self.ring) }
    }
    pub fn playing(&self) -> bool {
        self.ring.playing != 0
    }
    pub fn underruns(&self) -> u32 {
        self.ring.underruns
    }
    pub fn dropped(&self) -> u32 {
        self.ring.dropped
    }
    pub fn overflowed(&self) -> u32 {
        self.ring.overflowed
    }
}

/// The protocol's structs as the C compiler lays them out (psp/common/pctl_sizes.c).
pub fn c_layout() -> Vec<u32> {
    let mut out = vec![0u32; 64];
    // SAFETY: the C function writes at most `room` values.
    let n = unsafe { pctl_layout(out.as_mut_ptr(), out.len() as c_uint) } as usize;
    out.truncate(n.min(64));
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::proto::btn;

    #[test]
    fn buttons_pass_through_and_select_start_opens_the_menu() {
        let mut f = Filter::new();
        let out = f.step(btn::CROSS);
        assert_eq!((out.buttons, out.downs), (btn::CROSS, btn::CROSS));
        let out = f.step(btn::CROSS);
        assert_eq!((out.buttons, out.downs), (btn::CROSS, 0));
        // SELECT goes to the PC (the PC decides what it does) ...
        let out = f.step(btn::SELECT);
        assert_eq!((out.buttons, out.downs), (btn::SELECT, btn::SELECT));
        // ... START with it opens the menu: nothing more goes to the PC.
        let out = f.step(btn::SELECT | btn::START);
        assert_eq!(out.menu_changed, 1);
        assert!(f.menu());
        assert_eq!((out.buttons, out.downs), (0, 0));
        // In the menu, presses drive the menu only.
        let out = f.step(btn::SELECT | btn::START | btn::CROSS);
        assert_eq!((out.buttons, out.downs, out.pressed), (0, 0, btn::CROSS));
        // SELECT + START again closes it; the buttons held then stay away until let go.
        f.step(0);
        f.step(btn::SELECT);
        let out = f.step(btn::SELECT | btn::START);
        assert_eq!(out.menu_changed, 1);
        assert!(!f.menu());
        assert_eq!(out.buttons, 0);
        let out = f.step(btn::SELECT | btn::START | btn::CIRCLE);
        assert_eq!((out.buttons, out.downs), (btn::CIRCLE, btn::CIRCLE));
        let out = f.step(btn::CIRCLE);
        assert_eq!(out.buttons, btn::CIRCLE);
        let out = f.step(btn::START);
        assert_eq!((out.buttons, out.downs), (btn::START, btn::START));
    }

    #[test]
    fn closing_the_menu_from_the_psp_keeps_held_buttons_away() {
        let mut f = Filter::new();
        f.step(btn::SELECT);
        f.step(btn::SELECT | btn::START);
        f.step(btn::CROSS);
        f.set_menu(false);
        let out = f.step(btn::CROSS);
        assert_eq!(out.buttons, 0, "the CROSS that chose \"Back to the game\" is not passed on");
        f.step(0);
        assert_eq!(f.step(btn::CROSS).downs, btn::CROSS);
    }

    #[test]
    fn start_alone_and_select_after_start_are_plain_buttons() {
        let mut f = Filter::new();
        assert_eq!(f.step(btn::START).buttons, btn::START);
        let out = f.step(btn::START | btn::SELECT);
        assert_eq!(out.menu_changed, 0, "START first, then SELECT: no menu");
        assert_eq!(out.buttons, btn::START | btn::SELECT);
    }

    #[test]
    fn the_sound_ring_gathers_plays_and_catches_up() {
        let mut ring = Ring::new(1024, 96, 512);
        let mut out = [0u32; 32];
        ring.write(&[7; 64]);
        assert_eq!(ring.read(&mut out), 0, "gathering until 96 frames wait");
        assert_eq!(out, [0; 32]);
        ring.write(&[9; 64]);
        assert_eq!(ring.read(&mut out), 32);
        assert_eq!(out, [7; 32]);
        assert!(ring.playing());
        assert_eq!(ring.level(), 96);
        // Running dry: what is left, then silence, then gathering again.
        let mut big = [0u32; 128];
        assert_eq!(ring.read(&mut big), 96);
        assert_eq!(ring.underruns(), 1);
        assert!(!ring.playing());
        // Too much waiting: the oldest go, down to the start level.
        ring.write(&[1; 600]);
        assert_eq!(ring.level(), 600);
        ring.read(&mut out);
        assert_eq!(ring.dropped(), 600 - 96);
        assert_eq!(ring.level(), 96 - 32);
        // More than fits is left out and counted.
        ring.clear();
        ring.write(&[2; 1100]);
        assert_eq!(ring.level(), 1024);
        assert_eq!(ring.overflowed(), 76);
    }
}
