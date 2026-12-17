//! Profiles: what each PSP button presses (a key, a mouse button, a button of a virtual Xbox
//! controller), what the stick does, and whether the game's picture and sound go to the PSP.
//! Five starting points come with the app (keyboard with the arrow keys, keyboard with WASD, a
//! gamepad, the mouse, the mouse with WASD for 3D games), for any game; the player changes them
//! or makes their own from them (settings.rs keeps them, and which profile each game was played
//! with).

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};

use crate::keys;
use crate::proto::btn;
use crate::scale::Filter;

/// The PSP's buttons by name, as profiles and the window name them.
pub const BUTTONS: &[(&str, u32)] = &[
    ("up", btn::UP),
    ("down", btn::DOWN),
    ("left", btn::LEFT),
    ("right", btn::RIGHT),
    ("cross", btn::CROSS),
    ("circle", btn::CIRCLE),
    ("square", btn::SQUARE),
    ("triangle", btn::TRIANGLE),
    ("l", btn::L),
    ("r", btn::R),
    ("start", btn::START),
    ("select", btn::SELECT),
];

pub fn button_bit(name: &str) -> Option<u32> {
    BUTTONS.iter().find(|b| b.0 == name).map(|b| b.1)
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum StickMode {
    /// Four keys, like the D-pad.
    #[default]
    Keys,
    /// Moves the mouse pointer.
    Mouse,
    /// The virtual controller's left stick.
    PadLeft,
    /// The virtual controller's right stick.
    PadRight,
    Off,
}

impl StickMode {
    pub fn is_pad(self) -> bool {
        matches!(self, StickMode::PadLeft | StickMode::PadRight)
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct Profile {
    pub id: String,
    pub name: String,
    /// Came with the app (a player's changes are kept as a copy of it, under the same id).
    pub builtin: bool,
    /// Button name -> what it presses (keys.rs: a key, a mouse button, a controller button), ""
    /// for nothing.
    pub buttons: BTreeMap<String, String>,
    /// SELECT held + button name -> key name. Such a button presses this instead of its own key.
    pub combos: BTreeMap<String, String>,
    pub stick: StickMode,
    /// What the stick does while SELECT is held (None: the same as without). The gamepad's
    /// profile makes it the right stick, so one stick gives both.
    pub select_stick: Option<StickMode>,
    /// Up, down, left, right (StickMode::Keys).
    pub stick_keys: [String; 4],
    /// How far the stick must be pushed, in percent of the way, before its key goes down.
    pub dead_zone: u8,
    /// Where the stick starts to count for the mouse and the controller's sticks, in percent:
    /// the PSP's stick seldom rests exactly in the middle.
    pub analog_dead_zone: u8,
    /// Pixels a second at full push (StickMode::Mouse).
    pub mouse_speed: u32,
    /// How much faster the pointer goes the further the stick is pushed, 0..100: at 0 the
    /// speed follows the push evenly, at 100 a small push moves it very slowly (fine aiming)
    /// and a full one at full speed.
    pub mouse_accel: u8,
    /// The shortest a key is held, in ms: games that look at the keys once a frame miss a
    /// shorter press.
    pub min_hold_ms: u32,
    /// SELECT held this long (ms) with no other button presses its key until it is let go.
    pub select_hold_ms: u32,
    /// The game's picture goes to the PSP.
    pub picture: bool,
    /// The game's sound goes to the PSP.
    pub sound: bool,
    pub filter: Filter,
    /// A picture of about the PSP's shape fills its screen (else exact proportions).
    pub fill: bool,
    /// Pictures a second at most (the PSP shows up to 60).
    pub max_fps: u32,
    /// What to check in the game, shown in the window.
    pub notes: String,
}

impl Default for Profile {
    fn default() -> Self {
        Profile {
            id: String::new(),
            name: String::new(),
            builtin: false,
            buttons: BTreeMap::new(),
            combos: BTreeMap::new(),
            stick: StickMode::Keys,
            select_stick: None,
            stick_keys: ["ArrowUp".into(), "ArrowDown".into(), "ArrowLeft".into(), "ArrowRight".into()],
            dead_zone: 50,
            analog_dead_zone: 15,
            mouse_speed: 900,
            mouse_accel: 25,
            min_hold_ms: 34,
            select_hold_ms: 400,
            picture: true,
            sound: true,
            filter: Filter::Area,
            fill: true,
            max_fps: 60,
            notes: String::new(),
        }
    }
}

fn map(pairs: &[(&str, &str)]) -> BTreeMap<String, String> {
    pairs.iter().map(|(a, b)| (a.to_string(), b.to_string())).collect()
}

/// The profile a new player starts with, and the one used when a saved one is gone.
pub const DEFAULT_ID: &str = "keyboard-arrows";

/// The arrow keys, Z X C V, Shift, Space, Enter and Esc: what most retro games, RPG Maker
/// games and menus take.
pub fn keyboard_arrows() -> Profile {
    Profile {
        id: DEFAULT_ID.into(),
        name: "Keyboard: arrow keys".into(),
        builtin: true,
        buttons: map(&[
            ("up", "ArrowUp"),
            ("down", "ArrowDown"),
            ("left", "ArrowLeft"),
            ("right", "ArrowRight"),
            ("cross", "KeyZ"),
            ("circle", "KeyX"),
            ("square", "KeyC"),
            ("triangle", "KeyV"),
            ("l", "ShiftLeft"),
            ("r", "Space"),
            ("start", "Enter"),
            ("select", "Escape"),
        ]),
        combos: map(&[("l", "KeyQ"), ("r", "KeyW")]),
        notes: "The arrow keys move (the D-pad and the stick); Cross, Circle, Square and Triangle are Z, X, C and V, \
                L is Shift (run), R is Space, START is Enter and SELECT is Esc. SELECT + L and SELECT + R are Q and W \
                (the page keys of RPG Maker games). Change any of them to the game's keys."
            .into(),
        ..Profile::default()
    }
}

/// W A S D, Space, Esc, Shift, Tab, Q and E: what most PC games played with the keyboard take.
pub fn keyboard_wasd() -> Profile {
    Profile {
        id: "keyboard-wasd".into(),
        name: "Keyboard: WASD".into(),
        builtin: true,
        buttons: map(&[
            ("up", "KeyW"),
            ("down", "KeyS"),
            ("left", "KeyA"),
            ("right", "KeyD"),
            ("cross", "Space"),
            ("circle", "Escape"),
            ("square", "ShiftLeft"),
            ("triangle", "Tab"),
            ("l", "KeyQ"),
            ("r", "KeyE"),
            ("start", "Escape"),
            ("select", "KeyM"),
        ]),
        combos: map(&[("l", "KeyR"), ("r", "KeyF")]),
        stick_keys: ["KeyW".into(), "KeyS".into(), "KeyA".into(), "KeyD".into()],
        dead_zone: 45,
        notes: "W, A, S and D move (the D-pad and the stick); Cross is Space, Circle and START are Esc, Square is \
                Shift (run), Triangle is Tab, L and R are Q and E, SELECT is M. SELECT + L and SELECT + R are R and F. \
                Change any of them to the game's keys."
            .into(),
        ..Profile::default()
    }
}

/// A virtual Xbox controller, for games that read only a gamepad (input/: it needs the
/// ViGEmBus driver). The PSP's buttons sit where the controller's do (Cross is A, Circle B,
/// Square X, Triangle Y); the stick is the left stick, and with SELECT held the right one;
/// SELECT with L or R pulls the triggers.
pub fn gamepad() -> Profile {
    Profile {
        id: "gamepad".into(),
        name: "Gamepad: Xbox controller".into(),
        builtin: true,
        buttons: map(&[
            ("up", "PadUp"),
            ("down", "PadDown"),
            ("left", "PadLeft"),
            ("right", "PadRight"),
            ("cross", "PadA"),
            ("circle", "PadB"),
            ("square", "PadX"),
            ("triangle", "PadY"),
            ("l", "PadLB"),
            ("r", "PadRB"),
            ("start", "PadStart"),
            ("select", "PadBack"),
        ]),
        combos: map(&[("l", "PadLT"), ("r", "PadRT"), ("square", "PadLS"), ("triangle", "PadRS")]),
        stick: StickMode::PadLeft,
        select_stick: Some(StickMode::PadRight),
        notes: "A virtual Xbox controller, for games that read only a gamepad. The stick is the left stick, and with \
                SELECT held the right stick. L and R are LB and RB; SELECT + L and SELECT + R pull LT and RT; SELECT + \
                Square and SELECT + Triangle click the left and the right stick. SELECT tapped is Back."
            .into(),
        ..Profile::default()
    }
}

/// The stick moves the mouse pointer and the buttons click, for games and menus played with
/// the mouse.
pub fn mouse() -> Profile {
    Profile {
        id: "mouse".into(),
        name: "Mouse".into(),
        builtin: true,
        buttons: map(&[
            ("up", "ArrowUp"),
            ("down", "ArrowDown"),
            ("left", "ArrowLeft"),
            ("right", "ArrowRight"),
            ("cross", "MouseLeft"),
            ("circle", "MouseRight"),
            ("square", "Space"),
            ("triangle", "Enter"),
            ("l", "WheelUp"),
            ("r", "WheelDown"),
            ("start", "Escape"),
            ("select", "Tab"),
        ]),
        stick: StickMode::Mouse,
        notes: "The stick moves the pointer, slowly when pushed a little and fast when pushed all the way; Cross is the \
                left click, Circle the right click, L and R turn the wheel. The D-pad is the arrow keys, Square Space, \
                Triangle Enter, START Esc and SELECT Tab."
            .into(),
        ..Profile::default()
    }
}

/// The stick looks around (it moves the mouse) and the D-pad walks with W A S D, for 3D games
/// played with the mouse and the keyboard, such as Minecraft. The clicks are on the shoulders,
/// under a finger whatever the thumbs are doing: R the left click (attack, mine, shoot), L the
/// right click (use, place, aim). The rest are the keys such games mostly take: Space
/// jumps, Shift sneaks or runs, E opens the inventory or uses, the wheel changes what is held,
/// Esc is the menu. With SELECT held, L and R turn the wheel both ways and the D-pad gives four
/// more keys (F, Q, R, the middle click). The stick is faster than the pointer profile's, since
/// it turns a view instead of crossing a screen, with finer small pushes for aiming and a wider
/// dead zone, as a stick that rests a little off its middle would turn the view by itself.
pub fn mouse_wasd() -> Profile {
    Profile {
        id: "mouse-wasd".into(),
        name: "Mouse and WASD: 3D games".into(),
        builtin: true,
        buttons: map(&[
            ("up", "KeyW"),
            ("down", "KeyS"),
            ("left", "KeyA"),
            ("right", "KeyD"),
            ("cross", "Space"),
            ("circle", "ShiftLeft"),
            ("square", "KeyE"),
            ("triangle", "WheelDown"),
            ("l", "MouseRight"),
            ("r", "MouseLeft"),
            ("start", "Escape"),
            ("select", "Tab"),
        ]),
        combos: map(&[("l", "WheelUp"), ("r", "WheelDown"), ("up", "KeyF"), ("down", "KeyQ"), ("left", "KeyR"), ("right", "MouseMiddle")]),
        stick: StickMode::Mouse,
        stick_keys: ["KeyW".into(), "KeyS".into(), "KeyA".into(), "KeyD".into()],
        analog_dead_zone: 20,
        mouse_speed: 1400,
        mouse_accel: 40,
        notes: "For 3D games played with the mouse and W, A, S, D, such as Minecraft. The stick looks around (it moves \
                the mouse) and the D-pad walks; R is the left click and L the right click. Cross is Space (jump), Circle \
                Shift, Square E, Triangle the wheel down (the next item), START Esc and SELECT Tab. With SELECT held, L \
                and R turn the wheel up and down, and the D-pad's up, down, left and right are F, Q, R and the middle \
                click. If looking around is too fast or too slow, change Pointer speed, or the mouse sensitivity in \
                the game."
            .into(),
        ..Profile::default()
    }
}

pub fn builtins() -> Vec<Profile> {
    vec![keyboard_arrows(), keyboard_wasd(), gamepad(), mouse(), mouse_wasd()]
}

impl Profile {
    /// Mends what a hand-edited settings file may have broken: unknown button names and keys
    /// are dropped, numbers kept in range.
    pub fn sanitized(mut self) -> Profile {
        let keep = |m: &mut BTreeMap<String, String>| {
            m.retain(|b, k| button_bit(b).is_some() && keys::valid(k) && !keys::REFUSED.contains(&k.as_str()));
        };
        keep(&mut self.buttons);
        keep(&mut self.combos);
        self.combos.remove("select");
        self.combos.remove("start");
        for k in &mut self.stick_keys {
            if !keys::valid(k) {
                k.clear();
            }
        }
        self.dead_zone = self.dead_zone.clamp(10, 95);
        self.analog_dead_zone = self.analog_dead_zone.min(60);
        self.mouse_speed = self.mouse_speed.clamp(50, 5000);
        self.mouse_accel = self.mouse_accel.min(100);
        if self.select_stick == Some(self.stick) {
            self.select_stick = None;
        }
        self.min_hold_ms = self.min_hold_ms.clamp(0, 200);
        self.select_hold_ms = self.select_hold_ms.clamp(150, 2000);
        self.max_fps = self.max_fps.clamp(5, 60);
        if self.name.trim().is_empty() {
            self.name = "Untitled".into();
        }
        self
    }

    pub fn key_for(&self, button: &str) -> &str {
        self.buttons.get(button).map(String::as_str).unwrap_or("")
    }

    /// Whether anything in it uses the virtual controller (then one is plugged in while
    /// playing with it).
    pub fn uses_pad(&self) -> bool {
        self.stick.is_pad()
            || self.select_stick.is_some_and(StickMode::is_pad)
            || self.buttons.values().chain(self.combos.values()).chain(self.stick_keys.iter()).any(|k| keys::is_pad(k))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_builtin_profiles_are_whole_and_valid() {
        let all = builtins();
        assert_eq!(all[0].id, DEFAULT_ID, "the default comes first");
        for (i, p) in all.iter().enumerate() {
            assert!(all[i + 1..].iter().all(|o| o.id != p.id), "{} twice", p.id);
            assert_eq!(p.clone().sanitized(), *p, "{} changes when checked", p.id);
            assert!(p.builtin && !p.notes.is_empty());
            for (name, _) in BUTTONS {
                assert!(!p.key_for(name).is_empty(), "{}: {name} presses nothing", p.id);
            }
            // Never the keys that would leave or wreck the game.
            let all: Vec<&String> = p.buttons.values().chain(p.combos.values()).collect();
            for bad in ["AltLeft", "AltRight", "F4", "F12", "MetaLeft", "ControlLeft"] {
                assert!(!all.iter().any(|k| *k == bad), "{}: {bad}", p.id);
            }
            assert!(p.picture && p.sound && p.fill && p.filter == Filter::Area);
        }
    }

    #[test]
    fn the_starting_points_are_what_their_names_say() {
        let arrows = keyboard_arrows();
        assert_eq!((arrows.key_for("up"), arrows.key_for("cross"), arrows.key_for("circle")), ("ArrowUp", "KeyZ", "KeyX"));
        assert_eq!(arrows.stick, StickMode::Keys);
        let wasd = keyboard_wasd();
        assert_eq!((wasd.key_for("up"), wasd.key_for("cross"), wasd.key_for("circle")), ("KeyW", "Space", "Escape"));
        assert_eq!(wasd.stick_keys, ["KeyW", "KeyS", "KeyA", "KeyD"]);
        assert!(!arrows.uses_pad() && !wasd.uses_pad() && !mouse().uses_pad() && !mouse_wasd().uses_pad());

        let pad = gamepad();
        assert!(pad.uses_pad());
        assert_eq!((pad.stick, pad.select_stick), (StickMode::PadLeft, Some(StickMode::PadRight)));
        assert_eq!((pad.key_for("cross"), pad.key_for("circle"), pad.key_for("square"), pad.key_for("triangle")), ("PadA", "PadB", "PadX", "PadY"));
        assert_eq!((pad.key_for("l"), pad.key_for("r")), ("PadLB", "PadRB"));
        assert_eq!(pad.combos.get("l").map(String::as_str), Some("PadLT"));
        assert_eq!(pad.combos.get("r").map(String::as_str), Some("PadRT"));

        let m = mouse();
        assert_eq!(m.stick, StickMode::Mouse);
        assert_eq!((m.key_for("cross"), m.key_for("circle"), m.key_for("l")), ("MouseLeft", "MouseRight", "WheelUp"));

        // The 3D games' one: the mouse on the stick, W A S D on the D-pad, the clicks on R and L.
        let look = mouse_wasd();
        assert_eq!(look.stick, StickMode::Mouse);
        assert_eq!((look.key_for("up"), look.key_for("down"), look.key_for("left"), look.key_for("right")), ("KeyW", "KeyS", "KeyA", "KeyD"));
        assert_eq!((look.key_for("r"), look.key_for("l")), ("MouseLeft", "MouseRight"));
        assert_eq!((look.key_for("cross"), look.key_for("start")), ("Space", "Escape"));
        assert!(look.mouse_speed > m.mouse_speed, "a view is turned faster than a pointer is moved");

        // One controller button anywhere is enough to want the controller.
        let mut k = keyboard_arrows();
        k.combos.insert("cross".into(), "PadA".into());
        assert!(k.uses_pad());
    }

    #[test]
    fn broken_settings_are_mended() {
        let mut p = keyboard_arrows();
        p.buttons.insert("cross".into(), "MetaLeft".into());
        p.buttons.insert("home".into(), "KeyA".into());
        p.buttons.insert("circle".into(), "PadGuide".into());
        p.combos.clear();
        p.combos.insert("start".into(), "KeyB".into());
        p.dead_zone = 0;
        p.analog_dead_zone = 99;
        p.mouse_accel = 250;
        p.max_fps = 500;
        p.select_stick = Some(StickMode::Keys);
        let p = p.sanitized();
        assert!(!p.buttons.contains_key("cross") && !p.buttons.contains_key("home") && !p.buttons.contains_key("circle"));
        assert!(p.combos.is_empty());
        assert_eq!((p.dead_zone, p.analog_dead_zone, p.mouse_accel, p.max_fps), (10, 60, 100, 60));
        assert_eq!(p.select_stick, None, "the same as without SELECT");
    }

    #[test]
    fn profiles_saved_by_the_first_version_still_read() {
        // 0.1.0 as first tried had "programs"; such a file must still load.
        let p: Profile = serde_json::from_str(r#"{"id":"mine","name":"Mine","programs":["game.exe"],"stick":"mouse","deadZone":40}"#).unwrap();
        let p = p.sanitized();
        assert_eq!((p.id.as_str(), p.stick, p.dead_zone, p.analog_dead_zone, p.select_stick), ("mine", StickMode::Mouse, 40, 15, None));
    }
}
