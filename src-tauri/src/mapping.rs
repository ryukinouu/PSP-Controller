//! From the PSP's controls to key presses, mouse moves and a virtual controller's state, by the
//! profile in use.
//!
//! * A button holds what it presses as long as it is held; a press too short for a game that
//!   looks once a frame is held for the profile's shortest time (`min_hold_ms`), and a press
//!   that came and went between two messages from the PSP still makes one such press.
//! * SELECT gives its own when let go without another button pressed meanwhile; held longer
//!   (`select_hold_ms`) it goes down until SELECT is let go. With SELECT held, a button that has
//!   a combination (`combos`) presses that instead of its own, and the stick may do something
//!   else (`select_stick`: the gamepad's profile makes it the right stick; then SELECT is not
//!   held down by itself, only tapped).
//! * The stick works as four more buttons past its dead zone (a little less to let go, so a
//!   key does not chatter at the edge), moves the mouse (faster the further it is pushed), or
//!   is one of the virtual controller's sticks.
//! * The mouse wheel turns a notch when its button goes down, and keeps turning while it is
//!   held.
//! * The virtual controller's buttons, triggers and sticks make one report, sent whenever it
//!   changes (`Sink::pad`); a profile that uses none of them never sends one.
//! * Several buttons may press one key (the D-pad and the stick both on W): the key stays down
//!   while any of them holds it.
//! * When the PSP's menu opens, the PSP goes, the profile changes or the app stops, everything
//!   is let go at once (`release_all`).
//!
//! Times are milliseconds on one clock; everything goes to a `Sink` (input/ on each system, a
//! recording one in the tests and the demo), never straight to the system.

use std::collections::BTreeMap;

use serde::Serialize;

use crate::keys;
use crate::profiles::{Profile, StickMode, BUTTONS};
use crate::proto::{btn, Input, INPUTF_MENU};

pub trait Sink {
    fn key(&mut self, code: &str, down: bool);
    fn mouse_move(&mut self, dx: i32, dy: i32);
    /// The mouse wheel turned `notches` (more than 0: up, away from the player).
    fn wheel(&mut self, notches: i32);
    /// The virtual controller's whole state, whenever it changes.
    fn pad(&mut self, pad: &Pad);
}

/// The virtual controller's state as XInput has it (XINPUT_GAMEPAD): buttons (keys::PAD's
/// bits), the triggers 0..255, the sticks -32767..32767 with up and right above 0.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Pad {
    pub buttons: u16,
    pub lt: u8,
    pub rt: u8,
    pub lx: i16,
    pub ly: i16,
    pub rx: i16,
    pub ry: i16,
}

impl Pad {
    /// In words, for the tests, the demo and the log: "A+LB RT L(50,0)", "rest" for nothing.
    pub fn describe(&self) -> String {
        let mut parts: Vec<String> = Vec::new();
        let names: Vec<&str> = keys::PAD.iter().filter(|p| p.2 != 0 && self.buttons & p.2 != 0).map(|p| &p.0[3..]).collect();
        if !names.is_empty() {
            parts.push(names.join("+"));
        }
        if self.lt > 0 {
            parts.push("LT".into());
        }
        if self.rt > 0 {
            parts.push("RT".into());
        }
        let pct = |v: i16| v as i32 * 100 / 32767;
        if (self.lx, self.ly) != (0, 0) {
            parts.push(format!("L({},{})", pct(self.lx), pct(self.ly)));
        }
        if (self.rx, self.ry) != (0, 0) {
            parts.push(format!("R({},{})", pct(self.rx), pct(self.ry)));
        }
        if parts.is_empty() {
            "rest".into()
        } else {
            parts.join(" ")
        }
    }
}

/// Who holds a key: a button (its bit), a stick direction, or a button with SELECT.
type Source = u64;
const STICK: [Source; 4] = [1 << 16, 1 << 17, 1 << 18, 1 << 19];
fn combo_source(bit: u32) -> Source {
    (bit as u64) << 32
}

/// The wheel turns again after this long held, then every `WHEEL_EVERY` ms.
const WHEEL_DELAY: u64 = 400;
const WHEEL_EVERY: u64 = 100;
/// How far the stick goes before it counts as all the way (the PSP's seldom reaches the edge
/// in every direction).
const FULL: f64 = 0.95;

fn is_wheel(code: &str) -> bool {
    code == "WheelUp" || code == "WheelDown"
}

/// Tells the sink that `code` went down or up. The controller's buttons are left for its
/// report (`flush_pad`); the wheel turns when its button goes down.
fn out(sink: &mut dyn Sink, code: &str, down: bool) {
    match code {
        "WheelUp" if down => sink.wheel(1),
        "WheelDown" if down => sink.wheel(-1),
        c if is_wheel(c) || keys::is_pad(c) => {}
        c => sink.key(c, down),
    }
}

#[derive(Debug, Clone)]
struct Held {
    sources: Source,
    since: u64,
    release_at: Option<u64>,
    /// The wheel's next turn while held.
    repeat_at: Option<u64>,
}

#[derive(Debug, Clone, Copy)]
struct SelectHold {
    down_at: u64,
    other: bool,
    long: bool,
}

pub struct Mapper {
    profile: Profile,
    held: BTreeMap<String, Held>,
    prev: u32,
    /// The key each held button pressed, and as whom.
    pressed_by: BTreeMap<u32, (String, Source)>,
    select: Option<SelectHold>,
    stick: (i32, i32),
    stick_on: [bool; 4],
    /// What the stick does now (the profile's, or its SELECT one while SELECT is held).
    stick_mode: StickMode,
    mouse_rest: (f64, f64),
    last_tick: Option<u64>,
    menu: bool,
    /// The controller's report last sent.
    pad_sent: Pad,
}

impl Mapper {
    pub fn new(profile: Profile) -> Self {
        Mapper {
            stick_mode: profile.stick,
            profile,
            held: BTreeMap::new(),
            prev: 0,
            pressed_by: BTreeMap::new(),
            select: None,
            stick: (0, 0),
            stick_on: [false; 4],
            mouse_rest: (0.0, 0.0),
            last_tick: None,
            menu: false,
            pad_sent: Pad::default(),
        }
    }

    pub fn profile(&self) -> &Profile {
        &self.profile
    }

    /// Changes the profile: everything held is let go first.
    pub fn set_profile(&mut self, profile: Profile, sink: &mut dyn Sink) {
        self.release_all(sink);
        self.stick_mode = profile.stick;
        self.profile = profile;
    }

    /// What is down now, by name (keys, mouse buttons, the controller's buttons).
    pub fn held_keys(&self) -> Vec<String> {
        self.held.keys().cloned().collect()
    }

    /// The controller's report last sent.
    pub fn pad(&self) -> Pad {
        self.pad_sent
    }

    /// Lets go of everything at once.
    pub fn release_all(&mut self, sink: &mut dyn Sink) {
        for code in std::mem::take(&mut self.held).into_keys() {
            out(sink, &code, false);
        }
        self.pressed_by.clear();
        self.select = None;
        self.stick_on = [false; 4];
        self.stick = (0, 0);
        self.stick_mode = self.profile.stick;
        self.prev = 0;
        self.mouse_rest = (0.0, 0.0);
        self.flush_pad(sink);
    }

    fn press(&mut self, code: &str, source: Source, now: u64, sink: &mut dyn Sink) {
        if code.is_empty() {
            return;
        }
        match self.held.get_mut(code) {
            Some(h) => {
                // Held by another button, or still held from a short press: stays down.
                h.sources |= source;
                h.release_at = None;
            }
            None => {
                out(sink, code, true);
                let repeat_at = is_wheel(code).then_some(now + WHEEL_DELAY);
                self.held.insert(code.to_string(), Held { sources: source, since: now, release_at: None, repeat_at });
            }
        }
    }

    fn release(&mut self, code: &str, source: Source, now: u64, sink: &mut dyn Sink) {
        let min_hold = self.profile.min_hold_ms as u64;
        let Some(h) = self.held.get_mut(code) else { return };
        h.sources &= !source;
        if h.sources != 0 {
            return;
        }
        if now >= h.since + min_hold {
            self.held.remove(code);
            out(sink, code, false);
        } else {
            h.release_at = Some(h.since + min_hold);
        }
    }

    fn select_key(&self) -> String {
        self.profile.key_for("select").to_string()
    }

    /// SELECT held alone turns into its own after a while, unless the stick does something
    /// else with SELECT held (then SELECT is held to move the stick, not for itself).
    fn select_can_hold(&self) -> bool {
        self.profile.select_stick.is_none()
    }

    /// SELECT was let go.
    fn finish_select(&mut self, now: u64, sink: &mut dyn Sink) {
        let Some(s) = self.select.take() else { return };
        let code = self.select_key();
        if s.long {
            self.release(&code, btn::SELECT as Source, now, sink);
        } else if !s.other {
            self.press(&code, btn::SELECT as Source, now, sink);
            self.release(&code, btn::SELECT as Source, now, sink);
        }
    }

    /// The PSP's controls as they are now.
    pub fn apply(&mut self, input: &Input, now: u64, sink: &mut dyn Sink) {
        if input.flags & INPUTF_MENU != 0 {
            // The PSP's own menu is open: the game gets nothing.
            if !self.menu {
                self.release_all(sink);
                self.menu = true;
            }
            return;
        }
        self.menu = false;
        let buttons = input.buttons & btn::ALL;
        let downs = input.downs & btn::ALL;
        let went_down = |bit: u32, prev: u32| downs & bit != 0 || (prev & bit == 0 && buttons & bit != 0);

        // SELECT down: from now on it may be a combination.
        if went_down(btn::SELECT, self.prev) {
            if self.select.is_some() {
                self.finish_select(now, sink); // let go and pressed again between two messages
            }
            self.select = Some(SelectHold { down_at: now, other: false, long: false });
        }

        for &(name, bit) in BUTTONS {
            if bit == btn::SELECT {
                continue;
            }
            let (was, is) = (self.prev & bit != 0, buttons & bit != 0);
            if went_down(bit, self.prev) {
                if let Some((code, source)) = self.pressed_by.remove(&bit) {
                    self.release(&code, source, now, sink);
                }
                let combo = self.select.is_some().then(|| self.profile.combos.get(name).cloned()).flatten();
                if let Some(s) = self.select.as_mut() {
                    s.other = true;
                }
                let (code, source) = match combo {
                    Some(code) => (code, combo_source(bit)),
                    None => (self.profile.key_for(name).to_string(), bit as Source),
                };
                self.press(&code, source, now, sink);
                if is {
                    self.pressed_by.insert(bit, (code, source));
                } else {
                    // Pressed and let go between two messages: one short press.
                    self.release(&code, source, now, sink);
                }
            } else if was && !is {
                if let Some((code, source)) = self.pressed_by.remove(&bit) {
                    self.release(&code, source, now, sink);
                }
            }
        }

        // Moving the stick with SELECT held, when that moves it otherwise, is not SELECT alone.
        self.stick = (input.lx as i32 - 128, input.ly as i32 - 128);
        if self.profile.select_stick.is_some() && self.analog() != (0.0, 0.0) {
            if let Some(s) = self.select.as_mut() {
                s.other = true;
            }
        }
        if buttons & btn::SELECT == 0 && self.select.is_some() {
            self.finish_select(now, sink);
        }
        self.prev = buttons;

        let mode = match (self.select.is_some(), self.profile.select_stick) {
            (true, Some(m)) => m,
            _ => self.profile.stick,
        };
        if mode != self.stick_mode {
            self.release_stick_keys(now, sink);
            self.stick_mode = mode;
            self.mouse_rest = (0.0, 0.0);
        }
        if self.stick_mode == StickMode::Keys {
            self.stick_keys(now, sink);
        }
        self.tick(now, sink);
    }

    fn stick_keys(&mut self, now: u64, sink: &mut dyn Sink) {
        let on = self.profile.dead_zone as i32 * 127 / 100;
        let off = on * 3 / 4;
        let (x, y) = self.stick;
        // up, down, left, right: how far the stick is pushed that way
        let push = [-y, y, -x, x];
        for dir in 0..4 {
            let now_on = if self.stick_on[dir] { push[dir] > off } else { push[dir] > on };
            if now_on != self.stick_on[dir] {
                self.stick_on[dir] = now_on;
                let code = self.profile.stick_keys[dir].clone();
                if now_on {
                    self.press(&code, STICK[dir], now, sink);
                } else {
                    self.release(&code, STICK[dir], now, sink);
                }
            }
        }
    }

    fn release_stick_keys(&mut self, now: u64, sink: &mut dyn Sink) {
        for dir in 0..4 {
            if std::mem::take(&mut self.stick_on[dir]) {
                let code = self.profile.stick_keys[dir].clone();
                self.release(&code, STICK[dir], now, sink);
            }
        }
    }

    /// The stick's push past its analog dead zone: x and y (-1..1, down above 0 as on the
    /// PSP), at most 1 long, all the way from a little short of the edge.
    fn analog(&self) -> (f64, f64) {
        let (x, y) = (self.stick.0 as f64 / 127.0, self.stick.1 as f64 / 127.0);
        let r = (x * x + y * y).sqrt();
        let dz = self.profile.analog_dead_zone as f64 / 100.0;
        if r <= dz {
            return (0.0, 0.0);
        }
        let m = ((r - dz) / (FULL - dz)).min(1.0);
        (x / r * m, y / r * m)
    }

    /// The controller's state from what is held and the stick.
    fn pad_now(&self) -> Pad {
        let mut p = Pad::default();
        let mut right = (0i32, 0i32);
        for code in self.held.keys().filter(|c| c.starts_with("Pad")) {
            if let Some(k) = keys::PAD.iter().find(|k| k.0 == code) {
                p.buttons |= k.2;
            }
            match code.as_str() {
                "PadLT" => p.lt = 255,
                "PadRT" => p.rt = 255,
                "PadRStickUp" => right.1 += 1,
                "PadRStickDown" => right.1 -= 1,
                "PadRStickLeft" => right.0 -= 1,
                "PadRStickRight" => right.0 += 1,
                _ => {}
            }
        }
        let axis = |v: f64| (v * 32767.0).round().clamp(-32767.0, 32767.0) as i16;
        let (x, y) = self.analog();
        match self.stick_mode {
            StickMode::PadLeft => (p.lx, p.ly) = (axis(x), axis(-y)),
            StickMode::PadRight => (p.rx, p.ry) = (axis(x), axis(-y)),
            _ => {}
        }
        // Buttons on the right stick's ways push it all the way, over the stick.
        if right != (0, 0) {
            (p.rx, p.ry) = (axis(right.0 as f64), axis(right.1 as f64));
        }
        p
    }

    fn flush_pad(&mut self, sink: &mut dyn Sink) {
        let p = self.pad_now();
        if p != self.pad_sent {
            self.pad_sent = p;
            sink.pad(&p);
        }
    }

    /// When tick() next has something to do (a key to let go, SELECT turning into a hold, the
    /// wheel turning again).
    pub fn next_deadline(&self) -> Option<u64> {
        let releases = self.held.values().filter_map(|h| h.release_at);
        let repeats = self.held.values().filter(|h| h.sources != 0).filter_map(|h| h.repeat_at);
        let select =
            self.select.filter(|s| !s.other && !s.long && self.select_can_hold()).map(|s| s.down_at + self.profile.select_hold_ms as u64);
        releases.chain(repeats).chain(select).min()
    }

    /// Time passing: short presses let go, SELECT held turning into its own, the wheel turning,
    /// the mouse moving. Call it often (every few ms) while anything is held or the stick moves
    /// the mouse.
    pub fn tick(&mut self, now: u64, sink: &mut dyn Sink) {
        let due: Vec<String> = self.held.iter().filter(|(_, h)| h.release_at.is_some_and(|t| t <= now)).map(|(c, _)| c.clone()).collect();
        for code in due {
            self.held.remove(&code);
            out(sink, &code, false);
        }
        let turns: Vec<String> =
            self.held.iter().filter(|(_, h)| h.sources != 0 && h.repeat_at.is_some_and(|t| t <= now)).map(|(c, _)| c.clone()).collect();
        for code in turns {
            out(sink, &code, true);
            if let Some(h) = self.held.get_mut(&code) {
                h.repeat_at = Some(now + WHEEL_EVERY);
            }
        }
        if let Some(s) = self.select {
            if !s.other && !s.long && self.select_can_hold() && now >= s.down_at + self.profile.select_hold_ms as u64 {
                let code = self.select_key();
                self.press(&code, btn::SELECT as Source, now, sink);
                if let Some(s) = self.select.as_mut() {
                    s.long = true;
                }
            }
        }
        let dt = self.last_tick.map(|t| now.saturating_sub(t)).unwrap_or(0).min(100);
        self.last_tick = Some(now);
        if self.stick_mode == StickMode::Mouse && dt > 0 {
            let (x, y) = self.analog();
            let m = (x * x + y * y).sqrt();
            if m > 0.0 {
                // A small push moves slowly (fine aiming), a full one at the profile's speed.
                let curve = 1.0 + self.profile.mouse_accel as f64 / 50.0;
                let step = self.profile.mouse_speed as f64 * m.powf(curve) * dt as f64 / 1000.0;
                self.mouse_rest.0 += x / m * step;
                self.mouse_rest.1 += y / m * step;
                let (mx, my) = (self.mouse_rest.0.trunc(), self.mouse_rest.1.trunc());
                if mx != 0.0 || my != 0.0 {
                    self.mouse_rest.0 -= mx;
                    self.mouse_rest.1 -= my;
                    sink.mouse_move(mx as i32, my as i32);
                }
            } else {
                self.mouse_rest = (0.0, 0.0);
            }
        }
        self.flush_pad(sink);
    }

    /// Whether tick() is needed regularly (the mouse moves).
    pub fn wants_ticks(&self) -> bool {
        self.stick_mode == StickMode::Mouse && self.analog() != (0.0, 0.0)
    }
}

/// A sink that writes down what it is told ("KeyW down", "move 10,0", "wheel +1",
/// "pad A+LB"), for the tests and the demo.
#[derive(Debug, Default)]
pub struct Recorder {
    pub events: Vec<String>,
}

impl Sink for Recorder {
    fn key(&mut self, code: &str, down: bool) {
        self.events.push(format!("{code} {}", if down { "down" } else { "up" }));
    }
    fn mouse_move(&mut self, dx: i32, dy: i32) {
        self.events.push(format!("move {dx},{dy}"));
    }
    fn wheel(&mut self, notches: i32) {
        self.events.push(format!("wheel {notches:+}"));
    }
    fn pad(&mut self, pad: &Pad) {
        self.events.push(format!("pad {}", pad.describe()));
    }
}

impl Recorder {
    pub fn take(&mut self) -> Vec<String> {
        std::mem::take(&mut self.events)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::profiles::{gamepad, keyboard_arrows, keyboard_wasd, mouse, mouse_wasd};

    fn input(buttons: u32, downs: u32) -> Input {
        Input { buttons, downs, ..Input::idle() }
    }
    fn stick(lx: u8, ly: u8) -> Input {
        Input { lx, ly, ..Input::idle() }
    }

    #[test]
    fn a_button_holds_its_key() {
        let (mut m, mut r) = (Mapper::new(keyboard_wasd()), Recorder::default());
        m.apply(&input(btn::CROSS, btn::CROSS), 0, &mut r);
        assert_eq!(r.take(), ["Space down"]);
        m.apply(&input(btn::CROSS, 0), 50, &mut r);
        assert!(r.take().is_empty(), "held, nothing new");
        assert_eq!(m.held_keys(), ["Space"]);
        m.apply(&input(0, 0), 400, &mut r);
        assert_eq!(r.take(), ["Space up"]);
    }

    #[test]
    fn short_presses_are_held_long_enough_for_the_game() {
        let (mut m, mut r) = (Mapper::new(keyboard_wasd()), Recorder::default());
        m.apply(&input(btn::CIRCLE, btn::CIRCLE), 1000, &mut r);
        m.apply(&input(0, 0), 1010, &mut r);
        assert_eq!(r.take(), ["Escape down"], "not let go after 10 ms");
        assert_eq!(m.next_deadline(), Some(1034));
        m.tick(1030, &mut r);
        assert!(r.take().is_empty());
        m.tick(1034, &mut r);
        assert_eq!(r.take(), ["Escape up"]);

        // Down and up between two messages: still one press, held 34 ms.
        m.apply(&input(0, btn::TRIANGLE), 2000, &mut r);
        assert_eq!(r.take(), ["Tab down"]);
        m.tick(2034, &mut r);
        assert_eq!(r.take(), ["Tab up"]);
    }

    #[test]
    fn a_key_held_by_two_buttons_waits_for_both() {
        let (mut m, mut r) = (Mapper::new(keyboard_wasd()), Recorder::default());
        m.apply(&input(btn::UP, btn::UP), 0, &mut r);
        m.apply(&Input { buttons: btn::UP, lx: 128, ly: 0, ..Input::idle() }, 100, &mut r);
        assert_eq!(r.take(), ["KeyW down"]);
        m.apply(&stick(128, 0), 200, &mut r);
        assert!(r.take().is_empty(), "the stick still holds W");
        m.apply(&stick(128, 128), 300, &mut r);
        assert_eq!(r.take(), ["KeyW up"]);
    }

    #[test]
    fn the_stick_has_a_dead_zone_that_does_not_chatter() {
        let (mut m, mut r) = (Mapper::new(keyboard_wasd()), Recorder::default()); // dead zone 45 %
        m.apply(&stick(128 + 50, 128), 0, &mut r); // 39 %
        assert!(r.take().is_empty());
        m.apply(&stick(128 + 70, 128), 10, &mut r); // 55 %
        assert_eq!(r.take(), ["KeyD down"]);
        m.apply(&stick(128 + 50, 128), 100, &mut r); // 39 %: above the let-go line (34 %)
        assert!(r.take().is_empty());
        m.apply(&stick(128 + 30, 128), 200, &mut r); // 24 %
        assert_eq!(r.take(), ["KeyD up"]);
        // Diagonals press two keys; up is a low y on the PSP.
        m.apply(&stick(10, 10), 300, &mut r);
        assert_eq!(r.take(), ["KeyW down", "KeyA down"]);
        m.apply(&stick(128, 128), 400, &mut r);
        assert_eq!(r.take(), ["KeyW up", "KeyA up"]);
    }

    #[test]
    fn select_is_a_tap_a_hold_or_a_modifier() {
        let (mut m, mut r) = (Mapper::new(keyboard_wasd()), Recorder::default());
        // Alone and short: M when let go.
        m.apply(&input(btn::SELECT, btn::SELECT), 0, &mut r);
        assert!(r.take().is_empty());
        m.apply(&input(0, 0), 120, &mut r);
        assert_eq!(r.take(), ["KeyM down"]);
        m.tick(154, &mut r);
        assert_eq!(r.take(), ["KeyM up"]);

        // With L: its combination (R), and no M.
        m.apply(&input(btn::SELECT, btn::SELECT), 1000, &mut r);
        m.apply(&input(btn::SELECT | btn::L, btn::L), 1050, &mut r);
        assert_eq!(r.take(), ["KeyR down"]);
        m.apply(&input(btn::L, 0), 1100, &mut r);
        assert!(r.take().is_empty(), "SELECT let go first: R still held, no M");
        m.apply(&input(0, 0), 1200, &mut r);
        assert_eq!(r.take(), ["KeyR up"]);
        // L alone is Q again.
        m.apply(&input(btn::L, btn::L), 1300, &mut r);
        assert_eq!(r.take(), ["KeyQ down"]);
        m.apply(&input(0, 0), 1400, &mut r);
        r.take();

        // Held: M goes down after 400 ms and stays until SELECT is let go.
        m.apply(&input(btn::SELECT, btn::SELECT), 2000, &mut r);
        assert_eq!(m.next_deadline(), Some(2400));
        m.tick(2399, &mut r);
        assert!(r.take().is_empty());
        m.tick(2400, &mut r);
        assert_eq!(r.take(), ["KeyM down"]);
        m.apply(&input(btn::SELECT, 0), 3000, &mut r);
        m.apply(&input(0, 0), 3500, &mut r);
        assert_eq!(r.take(), ["KeyM up"]);

        // With a button that has no combination: that button's key, and no M.
        m.apply(&input(btn::SELECT, btn::SELECT), 4000, &mut r);
        m.apply(&input(btn::SELECT | btn::CROSS, btn::CROSS), 4050, &mut r);
        m.apply(&input(0, 0), 4100, &mut r);
        assert_eq!(r.take(), ["Space down", "Space up"]);
    }

    #[test]
    fn the_psp_menu_and_disconnects_let_go_of_everything() {
        let (mut m, mut r) = (Mapper::new(keyboard_wasd()), Recorder::default());
        m.apply(&Input { buttons: btn::CROSS | btn::R, downs: btn::CROSS | btn::R, lx: 255, ..Input::idle() }, 0, &mut r);
        assert_eq!(r.take(), ["Space down", "KeyE down", "KeyD down"]);
        m.apply(&Input { flags: INPUTF_MENU, ..Input::idle() }, 5, &mut r);
        let mut up = r.take();
        up.sort();
        assert_eq!(up, ["KeyD up", "KeyE up", "Space up"], "at once, even before 34 ms");
        assert!(m.held_keys().is_empty());
        // Back from the menu with CROSS still down: pressed again.
        m.apply(&input(btn::CROSS, 0), 500, &mut r);
        assert_eq!(r.take(), ["Space down"]);
        // The PSP goes: let go.
        m.release_all(&mut r);
        assert_eq!(r.take(), ["Space up"]);
        assert!(m.next_deadline().is_none());
    }

    #[test]
    fn switching_profiles_lets_go_and_uses_the_new_keys() {
        let (mut m, mut r) = (Mapper::new(keyboard_wasd()), Recorder::default());
        m.apply(&input(btn::CROSS | btn::UP, btn::CROSS | btn::UP), 0, &mut r);
        assert_eq!(r.take(), ["KeyW down", "Space down"]);
        m.set_profile(keyboard_arrows(), &mut r);
        let mut up = r.take();
        up.sort();
        assert_eq!(up, ["KeyW up", "Space up"]);
        // Still held on the PSP: the new profile presses its own keys.
        m.apply(&input(btn::CROSS | btn::UP, 0), 100, &mut r);
        assert_eq!(r.take(), ["ArrowUp down", "KeyZ down"]);
        assert_eq!(m.profile().id, "keyboard-arrows");
    }

    #[test]
    fn a_button_let_go_and_pressed_again_between_messages_presses_again() {
        let (mut m, mut r) = (Mapper::new(keyboard_arrows()), Recorder::default());
        m.apply(&input(btn::CROSS, btn::CROSS), 0, &mut r);
        m.apply(&input(btn::CROSS, btn::CROSS), 50, &mut r);
        m.apply(&input(0, 0), 100, &mut r);
        assert_eq!(r.take(), ["KeyZ down", "KeyZ up", "KeyZ down", "KeyZ up"]);
        // Faster than the shortest hold: the key just stays down.
        m.apply(&input(btn::CROSS, btn::CROSS), 200, &mut r);
        m.apply(&input(btn::CROSS, btn::CROSS), 210, &mut r);
        m.apply(&input(0, 0), 300, &mut r);
        assert_eq!(r.take(), ["KeyZ down", "KeyZ up"]);
    }

    #[test]
    fn the_stick_can_move_the_mouse() {
        let mut p = mouse();
        p.mouse_speed = 1000;
        let (mut m, mut r) = (Mapper::new(p), Recorder::default());
        m.apply(&stick(255, 128), 0, &mut r);
        assert!(m.wants_ticks());
        m.tick(10, &mut r);
        // full push right: 1000 px/s, 10 ms: 10 px
        assert_eq!(r.take(), ["move 10,0"]);
        m.apply(&stick(128, 128), 20, &mut r);
        m.tick(30, &mut r);
        assert!(r.take().is_empty());
        assert!(!m.wants_ticks());
    }

    /// How far the pointer goes in 100 ms with the stick at `lx`, for an acceleration.
    fn moved(accel: u8, lx: u8) -> i32 {
        let mut p = mouse();
        (p.mouse_speed, p.mouse_accel) = (1000, accel);
        let (mut m, mut r) = (Mapper::new(p), Recorder::default());
        m.apply(&stick(lx, 128), 0, &mut r);
        m.tick(100, &mut r);
        r.take().iter().map(|e| e.trim_start_matches("move ").split(',').next().unwrap().parse::<i32>().unwrap()).sum()
    }

    #[test]
    fn the_mouse_has_a_dead_zone_and_speeds_up_the_further_the_stick_goes() {
        // A stick resting a little off the middle moves nothing.
        assert_eq!(moved(25, 128 + 15), 0);
        // All the way: the profile's speed whatever the acceleration (1000 px/s: 100 px).
        for accel in [0, 25, 100] {
            assert_eq!(moved(accel, 255), 100, "acceleration {accel}");
            assert_eq!(moved(accel, 250), 100, "a little short of the edge counts as all the way");
        }
        // Half way: the more acceleration, the slower (finer) it goes.
        let (even, some, strong) = (moved(0, 128 + 70), moved(25, 128 + 70), moved(100, 128 + 70));
        assert_eq!(even, 50, "no acceleration: half the speed");
        assert!(even > some && some > strong && strong > 0, "{even} {some} {strong}");
        // Left goes left.
        assert_eq!(moved(25, 0), -100);
    }

    #[test]
    fn mouse_buttons_click_and_the_wheel_turns_while_held() {
        let (mut m, mut r) = (Mapper::new(mouse()), Recorder::default());
        m.apply(&input(btn::CROSS, btn::CROSS), 0, &mut r);
        m.apply(&input(0, 0), 100, &mut r);
        assert_eq!(r.take(), ["MouseLeft down", "MouseLeft up"]);

        m.apply(&input(btn::L, btn::L), 1000, &mut r);
        assert_eq!(r.take(), ["wheel +1"], "a notch at once");
        assert_eq!(m.next_deadline(), Some(1400));
        m.tick(1399, &mut r);
        assert!(r.take().is_empty());
        m.tick(1400, &mut r);
        m.tick(1500, &mut r);
        assert_eq!(r.take(), ["wheel +1", "wheel +1"], "then on while held");
        m.apply(&input(0, 0), 1550, &mut r);
        m.tick(2000, &mut r);
        assert!(r.take().is_empty(), "let go: no more, and nothing to let go");
        assert!(m.next_deadline().is_none());

        // A tap between two messages is one notch.
        m.apply(&input(0, btn::R), 3000, &mut r);
        m.tick(3500, &mut r);
        assert_eq!(r.take(), ["wheel -1"]);
    }

    #[test]
    fn the_3d_games_profile_walks_looks_and_clicks_at_once() {
        let mut p = mouse_wasd();
        p.mouse_speed = 1000;
        let (mut m, mut r) = (Mapper::new(p), Recorder::default());
        // Walking forward with R held: W and the left click.
        let walking = btn::UP | btn::R;
        m.apply(&input(walking, walking), 0, &mut r);
        assert_eq!(r.take(), ["KeyW down", "MouseLeft down"]);
        // The stick turns the view meanwhile (all the way right: 1000 px/s, 10 ms).
        m.apply(&Input { lx: 255, buttons: walking, ..Input::idle() }, 10, &mut r);
        assert_eq!(r.take(), ["move 10,0"], "W and the click stay down");
        // A stick that rests a little off its middle turns nothing (its dead zone is 20 %).
        m.apply(&Input { lx: 128 + 22, buttons: walking, ..Input::idle() }, 20, &mut r);
        m.tick(120, &mut r);
        assert!(r.take().is_empty());
        m.apply(&input(0, 0), 200, &mut r);
        assert_eq!(r.take(), ["KeyW up", "MouseLeft up"]);

        // Triangle is the next item: the wheel, a notch down.
        m.apply(&input(0, btn::TRIANGLE), 1000, &mut r);
        m.tick(1500, &mut r);
        assert_eq!(r.take(), ["wheel -1"]);

        // With SELECT held, L and R turn the wheel and the D-pad is four more keys; SELECT's own
        // key (Tab) is not pressed.
        m.apply(&input(btn::SELECT, btn::SELECT), 2000, &mut r);
        m.apply(&input(btn::SELECT | btn::L, btn::L), 2050, &mut r);
        assert_eq!(r.take(), ["wheel +1"]);
        m.apply(&input(btn::SELECT, 0), 2100, &mut r);
        m.apply(&input(btn::SELECT | btn::LEFT, btn::LEFT), 2150, &mut r);
        assert_eq!(r.take(), ["KeyR down"], "R, not A");
        m.apply(&input(0, 0), 2300, &mut r);
        assert_eq!(r.take(), ["KeyR up"]);
        m.tick(3000, &mut r);
        assert!(r.take().is_empty(), "no Tab after a combination");

        // Alone again, L is the right click and SELECT is Tab.
        m.apply(&input(btn::L, btn::L), 4000, &mut r);
        m.apply(&input(0, 0), 4100, &mut r);
        assert_eq!(r.take(), ["MouseRight down", "MouseRight up"]);
        m.apply(&input(btn::SELECT, btn::SELECT), 5000, &mut r);
        m.apply(&input(0, 0), 5100, &mut r);
        m.tick(5200, &mut r);
        assert_eq!(r.take(), ["Tab down", "Tab up"]);
    }

    #[test]
    fn the_gamepad_gets_its_buttons_triggers_and_both_sticks() {
        let (mut m, mut r) = (Mapper::new(gamepad()), Recorder::default());
        m.apply(&input(btn::CROSS | btn::L | btn::UP, btn::CROSS | btn::L | btn::UP), 0, &mut r);
        assert_eq!(r.take(), ["pad A+LB+Up"], "one report for all three");
        assert_eq!(m.pad().buttons, 0x1000 | 0x0100 | 0x0001);
        m.apply(&input(0, 0), 100, &mut r);
        assert_eq!(r.take(), ["pad rest"]);

        // The stick is the left stick, past a small dead zone, up above 0.
        m.apply(&stick(128 + 10, 128), 200, &mut r);
        assert!(r.take().is_empty(), "inside the dead zone");
        m.apply(&stick(255, 128), 210, &mut r);
        assert_eq!(r.take(), ["pad L(100,0)"]);
        m.apply(&stick(128 + 70, 128), 220, &mut r);
        assert_eq!(r.take(), ["pad L(50,0)"]);
        m.apply(&stick(128, 0), 230, &mut r);
        assert_eq!(r.take(), ["pad L(0,100)"]);
        assert_eq!(m.pad().ly, 32767);

        // With SELECT held it is the right stick, and SELECT is not Back then.
        m.apply(&Input { buttons: btn::SELECT, downs: btn::SELECT, lx: 128, ly: 128, ..Input::idle() }, 1000, &mut r);
        assert_eq!(r.take(), ["pad rest"]);
        m.apply(&Input { buttons: btn::SELECT, lx: 255, ly: 128, ..Input::idle() }, 1050, &mut r);
        assert_eq!(r.take(), ["pad R(100,0)"]);
        m.apply(&Input { buttons: 0, lx: 255, ly: 128, ..Input::idle() }, 1100, &mut r);
        assert_eq!(r.take(), ["pad L(100,0)"], "SELECT let go: the left stick again, and no Back");
        m.apply(&stick(128, 128), 1200, &mut r);
        r.take();

        // SELECT + R pulls the right trigger, SELECT + L the left.
        m.apply(&input(btn::SELECT, btn::SELECT), 2000, &mut r);
        m.apply(&input(btn::SELECT | btn::R, btn::R), 2050, &mut r);
        assert_eq!(r.take(), ["pad RT"]);
        assert_eq!(m.pad().rt, 255);
        m.apply(&input(btn::SELECT | btn::R | btn::L, btn::L), 2060, &mut r);
        assert_eq!(r.take(), ["pad LT RT"]);
        m.apply(&input(0, 0), 2200, &mut r);
        assert_eq!(r.take(), ["pad rest"]);

        // SELECT tapped is Back, held for its shortest time; held long, still nothing until let go.
        m.apply(&input(btn::SELECT, btn::SELECT), 3000, &mut r);
        m.apply(&input(0, 0), 3100, &mut r);
        assert_eq!(r.take(), ["pad Back"]);
        m.tick(3134, &mut r);
        assert_eq!(r.take(), ["pad rest"]);
        m.apply(&input(btn::SELECT, btn::SELECT), 4000, &mut r);
        assert!(m.next_deadline().is_none(), "SELECT does not turn into Back while held");
        m.tick(5000, &mut r);
        assert!(r.take().is_empty());
    }

    #[test]
    fn buttons_can_push_the_right_stick_and_keys_and_pad_mix() {
        let mut p = keyboard_arrows();
        p.buttons.insert("triangle".into(), "PadRStickUp".into());
        p.buttons.insert("square".into(), "PadRStickLeft".into());
        let (mut m, mut r) = (Mapper::new(p), Recorder::default());
        m.apply(&input(btn::TRIANGLE | btn::CROSS, btn::TRIANGLE | btn::CROSS), 0, &mut r);
        assert_eq!(r.take(), ["KeyZ down", "pad R(0,100)"]);
        m.apply(&input(btn::TRIANGLE | btn::SQUARE | btn::CROSS, btn::SQUARE), 50, &mut r);
        assert_eq!(r.take(), ["pad R(-100,100)"]);
        m.apply(&input(0, 0), 100, &mut r);
        assert_eq!(r.take(), ["KeyZ up", "pad rest"]);
    }

    #[test]
    fn the_gamepad_is_let_go_like_the_keys_and_keyboards_never_touch_it() {
        let (mut m, mut r) = (Mapper::new(gamepad()), Recorder::default());
        m.apply(&Input { buttons: btn::CROSS, downs: btn::CROSS, lx: 255, ..Input::idle() }, 0, &mut r);
        assert_eq!(r.take(), ["pad A L(100,0)"]);
        m.apply(&Input { flags: INPUTF_MENU, ..Input::idle() }, 5, &mut r);
        assert_eq!(r.take(), ["pad rest"], "the PSP's menu: at once");
        m.apply(&input(btn::CROSS, 0), 500, &mut r);
        assert_eq!(r.take(), ["pad A"]);
        m.set_profile(keyboard_wasd(), &mut r);
        assert_eq!(r.take(), ["pad rest"]);

        // A keyboard profile sends no reports at all.
        m.apply(&Input { buttons: btn::CROSS | btn::SELECT, downs: btn::CROSS | btn::SELECT, lx: 0, ly: 255, ..Input::idle() }, 1000, &mut r);
        m.apply(&input(0, 0), 1100, &mut r);
        m.tick(2000, &mut r);
        let events = r.take();
        assert!(!events.is_empty() && events.iter().all(|e| !e.starts_with("pad")), "{events:?}");
    }
}
