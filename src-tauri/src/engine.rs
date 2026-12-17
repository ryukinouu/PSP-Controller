//! The app's engine: finds the PSP, talks to it, turns its controls into key presses, mouse
//! moves or a virtual controller's state, and sends it the game's picture and sound.
//!
//! Threads:
//! * the watcher (every 100 ms): the other apps (exclusive.rs), the PSP on the cable, the
//!   game's window, starting and stopping the picture and the sound, plugging the virtual
//!   controller in and out, what the PSP is to show;
//! * per connection, a reader (controls from the PSP become keys at once, on this thread) and
//!   a writer (to the PSP, most urgent first: what to show and pings, then sound, then the
//!   newest picture; a picture is taken only when the one before has arrived, so pictures are
//!   dropped, never queued);
//! * the picture's and the sound's own (capture/, sound/), which leave the newest picture and
//!   the sound for the writer.
//!
//! Everything shares one lock (`Inner::s`). The rule that keeps the app from hanging: nothing
//! holding it ever waits for another thread. Calls that can wait (window functions, which may
//! send a message to the window's thread and wait for the answer: the window's own thread can
//! be the one waiting for the lock; starting and stopping the picture and the sound, whose
//! threads take the lock; plugging the virtual controller in, which waits for Windows to set it
//! up) are made with the lock let go: what they need is read first, their results stored after. And the window's commands run off its main thread (commands.rs).

use std::collections::VecDeque;
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Condvar, Mutex, MutexGuard, Weak};
use std::thread::JoinHandle;
use std::time::{Duration, Instant};

use serde::Serialize;

use crate::access::{self, Need};
use crate::capture::{self, Capture, Target, WindowInfo};
use crate::codec::{Encoder, TileCounts};
use crate::edition::{Lookout, ProStatus};
use crate::input::{PadProblem, VirtualPad};
use crate::mapping::{Mapper, Pad, Recorder, Sink};
use crate::profiles::Profile;
use crate::proto::{self, btn, HelloReply, Incoming, Input, Stats, PIC_H, PIC_W};
use crate::scale::Scaler;
use crate::settings::{Choice, Settings};
use crate::sound::{self, SoundCapture};
use crate::usb::{self, Found, LinkRead, LinkWrite};
use crate::psp_app::{self, Seen};
use crate::{exclusive, input, pretend, testpic};

/// Where the keys and the mouse go.
enum KeyOut {
    System(Box<dyn Sink + Send>),
    /// Written down, never pressed: the demo and the tests.
    Recorder(Recorder),
    None,
}

/// What the mapper's output goes to: the keys and the mouse, and the virtual controller while
/// one is plugged in.
struct Keys {
    out: KeyOut,
    pad: Option<Box<dyn VirtualPad>>,
    /// The controller's state last given: sent to a controller as soon as it is plugged in.
    pad_state: Pad,
    /// Why the controller stopped taking its state.
    pad_error: Option<String>,
}

impl Sink for Keys {
    fn key(&mut self, code: &str, down: bool) {
        match &mut self.out {
            KeyOut::System(s) => s.key(code, down),
            KeyOut::Recorder(r) => r.key(code, down),
            KeyOut::None => {}
        }
    }
    fn mouse_move(&mut self, dx: i32, dy: i32) {
        match &mut self.out {
            KeyOut::System(s) => s.mouse_move(dx, dy),
            KeyOut::Recorder(r) => r.mouse_move(dx, dy),
            KeyOut::None => {}
        }
    }
    fn wheel(&mut self, notches: i32) {
        match &mut self.out {
            KeyOut::System(s) => s.wheel(notches),
            KeyOut::Recorder(r) => r.wheel(notches),
            KeyOut::None => {}
        }
    }
    fn pad(&mut self, pad: &Pad) {
        self.pad_state = *pad;
        if let KeyOut::Recorder(r) = &mut self.out {
            r.pad(pad);
        }
        if let Some(device) = self.pad.as_mut() {
            match device.update(pad) {
                Ok(()) => self.pad_error = None,
                Err(e) => {
                    if self.pad_error.is_none() {
                        crate::log!("error: {e}");
                    }
                    self.pad_error = Some(e);
                }
            }
        }
    }
}

/// Makes the virtual controller: the system's (input/), or a stand-in in the tests. The demo
/// has none.
#[derive(Clone, Copy)]
struct PadMaker {
    check: fn() -> Result<(), PadProblem>,
    plug_in: fn() -> Result<Box<dyn VirtualPad>, PadProblem>,
}

/// The PC's side of the picture, for the window.
#[derive(Debug, Clone, Default, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PcStats {
    /// Pictures taken from the game, per second.
    pub capture_fps: f32,
    /// Pictures sent to the PSP, per second.
    pub sent_fps: f32,
    /// The game's picture as captured.
    pub source_width: u32,
    pub source_height: u32,
    pub scale_ms: f32,
    pub encode_ms: f32,
    /// Average size of a picture sent, in KB.
    pub frame_kb: f32,
    /// To the PSP, in all, MB a second.
    pub mb_per_s: f32,
    pub tiles: TileCounts,
    /// Sound messages sent per second.
    pub sound_per_s: f32,
}

#[derive(Default)]
struct Counters {
    captured: u32,
    sent: u32,
    bytes: u64,
    frame_bytes: u64,
    sound: u32,
    scale_us: u64,
    encode_us: u64,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Status {
    /// "searching", "noDriver", "noAccess" (Linux: the PSP is there, but this user may not
    /// open it yet: see `needs`), "otherMode", "connecting", "connected", "refused"
    pub connection: &'static str,
    pub message: String,
    pub demo: bool,
    pub others: Vec<String>,
    pub psp: Option<HelloReply>,
    pub psp_stats: Option<Stats>,
    pub ping_ms: Option<f32>,
    pub playing: bool,
    pub profile_id: String,
    pub choice: Option<Choice>,
    pub target: Option<WindowInfo>,
    pub target_note: String,
    pub in_front: bool,
    pub keys_allowed: bool,
    /// The virtual controller: "unused" (the profile has none of its buttons), "checking",
    /// "missing" (no ViGEmBus), "unsupported" (not on this system), "ready" (plugged in while
    /// playing), "on", "error", "demo".
    pub pad: &'static str,
    pub pad_message: String,
    pub input: Input,
    pub held_keys: Vec<String>,
    pub picture_on: bool,
    pub picture_error: String,
    pub sound_on: bool,
    pub sound_error: String,
    /// Where the sound sent is not the game's own alone: what it is instead (Linux: everything
    /// the computer plays). Empty otherwise.
    pub sound_note: String,
    /// What the system has to allow before the PSP, the keys or the picture work (access.rs):
    /// the window shows each with its button. Always empty on Windows.
    pub needs: Vec<Need>,
    pub pc: PcStats,
    pub preview_seq: u64,
    pub key_log: Vec<String>,
    pub driver_busy: bool,
    /// The ViGEmBus setup the window started: "", "downloading" or "installing".
    pub vigem_setup: &'static str,
    /// Raven Suite Pro on this PC.
    pub pro: ProStatus,
    /// While connected: the PSP's PSP-Controller is older than the one this program brings,
    /// and how to update it. Empty otherwise.
    pub psp_app_note: String,
    /// The PSP is in USB mode and its memory stick has no PSP-Controller: the window offers to
    /// copy it there.
    pub can_copy_psp_app: bool,
}

struct Session {
    id: u64,
    reply: Option<HelloReply>,
    closing: bool,
}

/// The picture source running: what, its size limits, and the profile's way of scaling.
#[derive(Debug, Clone, PartialEq)]
struct SourceKey {
    target: Target,
    max_fps: u32,
    filter: crate::scale::Filter,
    fill: bool,
}

struct St {
    settings: Settings,
    profile: Profile,
    mapper: Mapper,
    keys: Keys,
    key_log: VecDeque<String>,
    playing: bool,
    others: Vec<&'static str>,
    found: Found,
    message: String,
    session: Option<Session>,
    sessions: u64,
    stats: Option<Stats>,
    ping_ms: Option<f32>,
    input: Input,
    keys_allowed: bool,
    in_front: bool,
    target: Option<WindowInfo>,
    target_note: String,
    elevated_pid: Option<(u32, bool)>,
    control: VecDeque<Vec<u8>>,
    audio: VecDeque<Vec<u8>>,
    latest: Vec<u16>,
    latest_seq: u64,
    sent_seq: u64,
    want_key: bool,
    last_key_ms: u64,
    preview: Vec<u16>,
    preview_seq: u64,
    source: Option<SourceKey>,
    capture: Option<Capture>,
    picture_error: String,
    /// The picture that would not start, and when: tried again after a while.
    picture_failed: Option<(SourceKey, u64)>,
    /// The size of the game's picture last written in the log.
    logged_size: (u32, u32),
    sound: Option<(u32, SoundCapture)>,
    sound_error: String,
    sound_failed_pid: Option<u32>,
    /// Whether a virtual controller can be made, as last looked (every few seconds while the
    /// profile wants one and none is plugged in), and when.
    pad_found: Option<Result<(), PadProblem>>,
    pad_checked_at: Option<u64>,
    /// When plugging the controller in last failed: tried again after a while.
    pad_failed_at: Option<u64>,
    pad_plugging: bool,
    last_state: Option<proto::State>,
    pretend: Option<pretend::Shared>,
    counters: Counters,
    pc: PcStats,
    tiles: TileCounts,
    our_window: Option<u64>,
    /// PSP-Controller's own window has the keyboard, as the window itself tells it (Linux and
    /// macOS; on Windows the system is asked through `our_window`).
    our_focus: bool,
    /// What the system has not allowed yet (access.rs), as last looked.
    needs: Vec<Need>,
    driver_busy: bool,
    vigem_setup: &'static str,
    /// Raven Suite Pro, as last looked (edition.rs; once a second).
    pro: ProStatus,
    windows_at: Option<u64>,
    /// PSP-Controller's app on the memory stick while the PSP is in USB mode (psp_app.rs), and
    /// when the program last looked for the stick.
    stick: Seen,
    stick_at: Option<u64>,
    /// Counts changes made from the window (settings, playing), so the watcher knows when
    /// what it looked up with the lock let go is out of date.
    changes: u64,
}

struct Inner {
    s: Mutex<St>,
    wake: Condvar,
    stop: AtomicBool,
    clock: Instant,
    demo: bool,
    settings_path: Option<PathBuf>,
    /// The windows a game could be in (capture::list_windows; none in the demo).
    list_windows: fn() -> Vec<WindowInfo>,
    pad_maker: Option<PadMaker>,
    /// The look at Raven Suite Pro (edition.rs), taken without the state's lock.
    pro: Mutex<Lookout>,
}

impl Inner {
    fn now(&self) -> u64 {
        self.clock.elapsed().as_millis() as u64
    }
    fn lock(&self) -> MutexGuard<'_, St> {
        self.s.lock().unwrap_or_else(|e| e.into_inner())
    }
}

#[derive(Clone)]
pub struct Engine(Arc<Inner>);

pub struct EngineThreads(Vec<JoinHandle<()>>);

impl Engine {
    /// `demo`: a pretend PSP and written-down keys instead of the USB cable and real keys.
    pub fn new(settings_path: Option<PathBuf>, demo: bool) -> Engine {
        let settings = settings_path.as_deref().map(Settings::load).unwrap_or_default();
        let profile = settings.current_profile();
        let out = if demo {
            KeyOut::Recorder(Recorder::default())
        } else {
            input::system_sink().map(KeyOut::System).unwrap_or(KeyOut::None)
        };
        let keys = Keys { out, pad: None, pad_state: Pad::default(), pad_error: None };
        let st = St {
            mapper: Mapper::new(profile.clone()),
            profile,
            settings,
            keys,
            key_log: VecDeque::new(),
            playing: false,
            others: Vec::new(),
            found: Found::Nothing,
            message: String::new(),
            session: None,
            sessions: 0,
            stats: None,
            ping_ms: None,
            input: Input::idle(),
            keys_allowed: false,
            in_front: false,
            target: None,
            target_note: String::new(),
            elevated_pid: None,
            control: VecDeque::new(),
            audio: VecDeque::new(),
            latest: vec![0; PIC_W * PIC_H],
            latest_seq: 0,
            sent_seq: 0,
            want_key: true,
            last_key_ms: 0,
            preview: vec![0; PIC_W * PIC_H],
            preview_seq: 0,
            source: None,
            capture: None,
            picture_error: String::new(),
            picture_failed: None,
            logged_size: (0, 0),
            sound: None,
            sound_error: String::new(),
            sound_failed_pid: None,
            pad_found: None,
            pad_checked_at: None,
            pad_failed_at: None,
            pad_plugging: false,
            last_state: None,
            pretend: None,
            counters: Counters::default(),
            pc: PcStats::default(),
            tiles: TileCounts::default(),
            our_window: None,
            our_focus: false,
            needs: Vec::new(),
            driver_busy: false,
            vigem_setup: "",
            pro: ProStatus::default(),
            windows_at: None,
            stick: Seen::Nothing,
            stick_at: None,
            changes: 0,
        };
        let list_windows = if demo { Vec::new } else { capture::list_windows };
        let pad_maker = (!demo).then_some(PadMaker { check: input::pad_check, plug_in: input::plug_in_pad });
        Engine(Arc::new(Inner {
            s: Mutex::new(st),
            wake: Condvar::new(),
            stop: AtomicBool::new(false),
            clock: Instant::now(),
            demo,
            settings_path,
            list_windows,
            pad_maker,
            pro: Mutex::new(Lookout::new()),
        }))
    }

    pub fn demo(&self) -> bool {
        self.0.demo
    }

    /// Starts the watcher.
    pub fn start(&self) -> EngineThreads {
        let inner = self.0.clone();
        let t = std::thread::Builder::new().name("watcher".into()).spawn(move || watcher(inner)).expect("thread");
        EngineThreads(vec![t])
    }

    /// Lets go of every key, says goodbye to the PSP and lets go of the USB connection.
    pub fn shutdown(&self, threads: Option<EngineThreads>) {
        let inner = &self.0;
        crate::log!("closing");
        let stopped = {
            let mut st = inner.lock();
            let st = &mut *st;
            st.mapper.release_all(&mut st.keys);
            st.playing = false;
            if let Some(s) = st.session.as_mut() {
                s.closing = true;
                st.control.clear();
                st.control.push_back(proto::bye(proto::BYE_CLOSED));
            }
            inner.wake.notify_all();
            stop_media(st)
        };
        drop(stopped);
        // The writer sends the goodbye, then everything stops.
        std::thread::sleep(Duration::from_millis(150));
        inner.stop.store(true, Ordering::SeqCst);
        inner.wake.notify_all();
        if let Some(EngineThreads(threads)) = threads {
            for t in threads {
                let _ = t.join();
            }
        }
        let mut st = inner.lock();
        st.session = None;
        if let Some(p) = &st.pretend {
            p.0.lock().unwrap().closed = true;
        }
    }

    pub fn set_our_window(&self, id: u64) {
        self.0.lock().our_window = Some(id);
    }

    /// PSP-Controller's own window got or lost the keyboard (Linux and macOS, where the
    /// window says so itself): while it has it, no key is pressed.
    #[cfg_attr(windows, allow(dead_code))]
    pub fn set_our_focus(&self, focused: bool) {
        self.0.lock().our_focus = focused;
    }

    /// Asks the system for what `id` names (access.rs); the sentence to show. This may wait
    /// for the person at a password prompt, so the lock is not held.
    pub fn allow(&self, id: &str) -> Result<String, String> {
        let said = access::allow(id);
        // Looked at again at once, so the window's notice goes as soon as it may.
        self.0.lock().windows_at = None;
        said
    }

    pub fn status(&self) -> Status {
        let inner = &self.0;
        let st = inner.lock();
        let connection = if !st.others.is_empty() {
            "refused"
        } else if let Some(s) = &st.session {
            if s.reply.is_some() {
                "connected"
            } else {
                "connecting"
            }
        } else {
            match st.found {
                Found::NoDriver => "noDriver",
                Found::Refused => "noAccess",
                Found::OtherMode(_) => "otherMode",
                _ => "searching",
            }
        };
        let message = if !st.others.is_empty() {
            exclusive::refusal(&st.others)
        } else if let (None, Found::OtherMode(pid)) = (&st.session, &st.found) {
            match *pid {
                proto::PID_PROJECTOR => "The PSP is running PSP-Projector's plugin, not PSP-Controller. Start PSP-Controller on the PSP.".into(),
                p if proto::PID_CONNECT.contains(&p) => "The PSP is running PSP-Connect's plugin, not PSP-Controller. Start PSP-Controller on the PSP.".into(),
                _ => stick_message(&st.stick),
            }
        } else {
            st.message.clone()
        };
        let (pad, pad_message) = pad_state(inner, &st);
        Status {
            connection,
            message,
            demo: inner.demo,
            others: st.others.iter().map(|s| s.to_string()).collect(),
            psp: st.session.as_ref().and_then(|s| s.reply.clone()),
            psp_stats: st.session.as_ref().and(st.stats.clone()),
            ping_ms: st.session.as_ref().and(st.ping_ms),
            playing: st.playing,
            profile_id: st.profile.id.clone(),
            choice: st.settings.choice.clone(),
            target: st.target.clone(),
            target_note: st.target_note.clone(),
            in_front: st.in_front,
            keys_allowed: st.keys_allowed,
            pad,
            pad_message,
            input: st.input,
            held_keys: st.mapper.held_keys(),
            picture_on: st.source.is_some(),
            picture_error: st.picture_error.clone(),
            sound_on: st.sound.is_some(),
            sound_error: st.sound_error.clone(),
            sound_note: st.sound.as_ref().map(|s| s.1.note()).unwrap_or_default(),
            needs: st.needs.clone(),
            pc: st.pc.clone(),
            preview_seq: st.preview_seq,
            key_log: st.key_log.iter().cloned().collect(),
            driver_busy: st.driver_busy,
            vigem_setup: st.vigem_setup,
            pro: st.pro.clone(),
            // The demo's pretend PSP runs no app of its own.
            psp_app_note: st
                .session
                .as_ref()
                .and_then(|s| s.reply.as_ref())
                .filter(|_| !inner.demo)
                .map(|reply| psp_app_note(reply.app_version, psp_app::built_in()))
                .unwrap_or_default(),
            can_copy_psp_app: st.session.is_none() && in_usb_mode(&st.found) && matches!(st.stick, Seen::Missing(_)) && psp_app::built_in().is_some(),
        }
    }

    /// Copies PSP-Controller to the memory stick of the PSP in USB mode, when it has none (the
    /// window's button). The sentence to show.
    pub fn copy_psp_app(&self) -> Result<String, String> {
        let inner = &self.0;
        let root = match &inner.lock().stick {
            Seen::Missing(root) => root.clone(),
            _ => return Err("The PSP's memory stick is not there any more: turn on USB mode on the PSP again.".into()),
        };
        let version = psp_app::built_in().ok_or("This build of PSP-Controller has no PSP app to copy.")?;
        crate::log!("copying PSP-Controller {} to the PSP at {}", psp_app::text(version), root.display());
        let seen = match psp_app::copy(&root, &psp_app::FILES) {
            Ok(()) => Seen::Copied { root, to: version },
            Err(e) => Seen::Failed { root, error: e.to_string() },
        };
        crate::log!("{}", stick_message(&seen));
        let result = match &seen {
            Seen::Failed { .. } => Err(stick_message(&seen)),
            _ => Ok(format!("PSP-Controller {} is on the PSP now.", psp_app::text(version))),
        };
        inner.lock().stick = seen;
        result
    }

    /// The picture last sent to the PSP (or, in the demo, what the pretend PSP shows), as
    /// 480x272 in the PSP's 16-bit colours (scale::psp_colour), little endian.
    pub fn preview(&self) -> Vec<u8> {
        let st = self.0.lock();
        let px: Vec<u16> = match &st.pretend {
            Some(p) => p.0.lock().unwrap().picture.clone(),
            None => st.preview.clone(),
        };
        px.iter().flat_map(|p| p.to_le_bytes()).collect()
    }

    pub fn settings(&self) -> Settings {
        self.0.lock().settings.clone()
    }

    fn save(&self, st: &St) {
        if let Some(path) = &self.0.settings_path {
            let _ = st.settings.save(path);
        }
    }

    /// Changes something in the settings and applies it (the profile in use may have changed).
    pub fn update_settings(&self, change: impl FnOnce(&mut Settings)) -> Settings {
        let mut guard = self.0.lock();
        let st = &mut *guard;
        let before = (st.settings.choice.clone(), st.settings.keys_only_to_game);
        change(&mut st.settings);
        let profile = st.settings.current_profile();
        if profile.id != st.profile.id {
            crate::log!("profile: {}", profile.name);
        } else if profile != st.profile {
            crate::log!("profile: {} changed", profile.name);
        }
        if profile != st.profile {
            st.mapper.set_profile(profile.clone(), &mut st.keys);
            st.profile = profile;
        }
        if st.settings.choice != before.0 {
            crate::log!("the picture: {}", describe_choice(&st.settings.choice));
        }
        if st.settings.keys_only_to_game != before.1 {
            crate::log!("keys only to the game's window: {}", if st.settings.keys_only_to_game { "on" } else { "off" });
        }
        self.save(st);
        st.last_state = None;
        st.windows_at = None;
        st.changes += 1;
        st.settings.clone()
    }

    pub fn set_playing(&self, on: bool) {
        let front = {
            let mut guard = self.0.lock();
            let st = &mut *guard;
            if st.playing != on {
                crate::log!("{}", if on { "playing" } else { "stopped playing" });
            }
            st.playing = on;
            if !on {
                st.mapper.release_all(&mut st.keys);
            }
            st.windows_at = None;
            st.last_state = None;
            st.changes += 1;
            st.target.as_ref().filter(|_| on).map(|t| t.id)
        };
        if on {
            // In a Wayland session: the desktop's dialog may be shown again if it was closed.
            capture::ask_again(false);
        }
        // With the lock let go: Windows may wait for the game's window here.
        if let Some(id) = front {
            capture::bring_to_front(id);
        }
    }

    pub fn set_driver_busy(&self, busy: bool) {
        self.0.lock().driver_busy = busy;
    }

    /// Where the ViGEmBus setup is ("" when none runs). When it ends, the driver is looked for
    /// again at once.
    pub fn set_vigem_setup(&self, phase: &'static str) {
        let mut st = self.0.lock();
        st.vigem_setup = phase;
        if phase.is_empty() {
            st.pad_checked_at = None;
        }
    }

    /// The window's drawing of the PSP, pressed with the mouse (demo only).
    pub fn demo_button(&self, bit: u32, down: bool) {
        if let Some(p) = &self.0.lock().pretend {
            let (lock, wake) = &**p;
            lock.lock().unwrap().set_button(bit, down);
            wake.notify_all();
        }
    }

    pub fn demo_stick(&self, x: u8, y: u8) {
        if let Some(p) = &self.0.lock().pretend {
            let (lock, wake) = &**p;
            lock.lock().unwrap().stick = (x, y);
            wake.notify_all();
        }
    }

    /// The pretend PSP (demo and tests).
    pub fn pretend(&self) -> Option<pretend::Shared> {
        self.0.lock().pretend.clone()
    }

    #[cfg(test)]
    fn take_keys(&self) -> Vec<String> {
        let mut st = self.0.lock();
        match &mut st.keys.out {
            KeyOut::Recorder(r) => r.take(),
            _ => Vec::new(),
        }
    }
}

// ---- the watcher ----------------------------------------------------------------------------

/// The picture, the sound and the virtual controller taken out of the state: stopped once the
/// lock is let go, since the picture's and the sound's threads may be waiting for it, and
/// unplugging the controller waits for Windows.
type Stopped = (Option<Capture>, Option<(u32, SoundCapture)>, Option<Box<dyn VirtualPad>>);

fn stop_media(st: &mut St) -> Stopped {
    let pad = st.keys.pad.take();
    if pad.is_some() {
        crate::log!("the virtual controller: unplugged");
    }
    st.keys.pad_error = None;
    (st.capture.take(), st.sound.take(), pad)
}

/// The virtual controller's state for the window, and what to say about it.
fn pad_state(inner: &Inner, st: &St) -> (&'static str, String) {
    if !st.profile.uses_pad() {
        return ("unused", String::new());
    }
    if inner.pad_maker.is_none() {
        return ("demo", String::new());
    }
    if st.keys.pad.is_some() {
        return match &st.keys.pad_error {
            Some(e) => ("error", e.clone()),
            None => ("on", String::new()),
        };
    }
    match &st.pad_found {
        None => ("checking", String::new()),
        Some(Ok(())) => ("ready", String::new()),
        Some(Err(p @ PadProblem::Missing)) => ("missing", p.text()),
        Some(Err(p @ PadProblem::Unsupported)) => ("unsupported", p.text()),
        Some(Err(p)) => ("error", p.text()),
    }
}

fn found_text(f: &Found) -> String {
    match f {
        Found::Nothing => "no PSP on the cable".into(),
        Found::Ready => "the PSP is on the cable with PSP-Controller started".into(),
        Found::NoDriver => "the PSP is on the cable, but Windows has no driver for it (WinUSB)".into(),
        Found::Refused => "the PSP is on the cable, but the system does not let this user open it (no udev rule for it yet)".into(),
        Found::OtherMode(pid) => format!("the PSP is on the cable in another mode (USB ID 054C:{pid:04X})"),
    }
}

/// The PSP is on the cable in one of its own USB modes: its memory stick is (or is about to be)
/// a drive.
fn in_usb_mode(found: &Found) -> bool {
    matches!(found, Found::OtherMode(pid) if proto::PID_PSP_SYSTEM.contains(pid))
}

/// While the PSP is in USB mode: looks for its memory stick every two seconds until there is one
/// (Windows gives it a drive a moment after the PSP turns USB mode on), then replaces an older
/// PSP-Controller on it (psp_app.rs). Forgets the stick when the PSP leaves USB mode. The files
/// are read and written without the lock.
fn tend_stick(inner: &Inner, usb_mode: bool, now: u64) {
    if !usb_mode {
        let mut st = inner.lock();
        st.stick = Seen::Nothing;
        st.stick_at = None;
        return;
    }
    {
        let mut st = inner.lock();
        if st.stick != Seen::Nothing || st.stick_at.is_some_and(|t| now < t + 2000) {
            return;
        }
        st.stick_at = Some(now);
    }
    let Some(ours) = psp_app::built_in() else { return };
    let Some(root) = psp_app::pick(psp_app::sticks()) else { return };
    let seen = psp_app::tend(&root, ours, &psp_app::FILES);
    match &seen {
        Seen::Missing(root) => crate::log!("the PSP's memory stick ({}) has no PSP-Controller", root.display()),
        Seen::LeftAlone(root) => crate::log!("the PSP's memory stick ({}): {}", root.display(), match psp_app::look(root) {
            psp_app::There::Version(v) => format!("PSP-Controller {} on it", psp_app::text(v)),
            _ => format!("another program in {}", psp_app::APP_DIR),
        }),
        _ => crate::log!("{}", stick_message(&seen)),
    }
    inner.lock().stick = seen;
}

/// The connection's message while the PSP is in USB mode.
fn stick_message(seen: &Seen) -> String {
    match seen {
        Seen::Updated { from, to, .. } => format!(
            "PSP-Controller on the PSP is updated from {} to {}. Leave USB mode, then start it on the PSP.",
            psp_app::text(*from),
            psp_app::text(*to)
        ),
        Seen::Copied { to, .. } => format!("PSP-Controller {} is on the PSP now, under Game. Leave USB mode, then start it on the PSP.", psp_app::text(*to)),
        Seen::Missing(root) => format!(
            "PSP-Controller is not on the PSP's memory stick ({}) yet. Copy it there, then leave USB mode and start it on the PSP.",
            psp_app::place(root)
        ),
        Seen::Failed { root, error } => format!(
            "PSP-Controller could not be copied to the PSP's memory stick ({}): {}. Leave USB mode and turn it on again to try once more.",
            psp_app::place(root),
            error.trim_end_matches('.')
        ),
        Seen::Nothing | Seen::LeftAlone(_) => "The PSP is in USB mode. Leave it, then start PSP-Controller on the PSP.".into(),
    }
}

/// While connected: what to say when the PSP's PSP-Controller (`theirs`) is older than the one
/// this program brings (`ours`).
fn psp_app_note(theirs: u32, ours: Option<u32>) -> String {
    match ours {
        Some(ours) if theirs < ours => format!(
            "The PSP has PSP-Controller {}, and this program brings {}. To update it, quit PSP-Controller on the PSP and turn on USB mode: the new one is copied over by itself.",
            psp_app::text(theirs),
            psp_app::text(ours)
        ),
        _ => String::new(),
    }
}

fn model_name(model: u8) -> String {
    match model {
        0 => "PSP-1000".into(),
        1 => "PSP-2000".into(),
        2 | 3 | 5 | 6 | 8 => "PSP-3000".into(),
        4 => "PSP Go".into(),
        10 => "PSP Street".into(),
        m => format!("PSP (model {m})"),
    }
}

fn describe_choice(c: &Option<Choice>) -> String {
    match c {
        Some(Choice::Window { program, title, .. }) => format!("the window \"{title}\" ({program})"),
        Some(Choice::Screen) => "the whole screen".into(),
        Some(Choice::Test) => "the test picture".into(),
        None => "none chosen".into(),
    }
}

fn watcher(inner: Arc<Inner>) {
    let mut last_look = None::<u64>;
    let mut last_ping = 0u64;
    let mut ping_id = 0u32;
    let mut sessions: Vec<JoinHandle<()>> = Vec::new();
    let mut last_rates = inner.now();
    let mut last_summary = inner.now();
    let mut last_found: Option<Found> = None;
    let mut last_open_error = String::new();
    while !inner.stop.load(Ordering::SeqCst) {
        let now = inner.now();
        // The other apps, once a second.
        if !inner.demo && last_look.is_none_or(|t| now >= t + 1000) {
            let others = exclusive::check();
            let mut st = inner.lock();
            if others != st.others {
                if others.is_empty() {
                    crate::log!("the other apps closed: PSP-Controller can use the PSP again");
                } else {
                    crate::log!("{}", exclusive::refusal(&others));
                }
            }
            if !others.is_empty() && st.others.is_empty() {
                refuse(&inner, &mut st, &others);
            }
            st.others = others;
        }
        // Raven Suite Pro, once a second (in the Pro version; the base version has nothing to look at).
        if last_look.is_none_or(|t| now >= t + 1000) {
            look_at_pro(&inner);
        }
        // What the system has not allowed yet, once a second (never anything on Windows; the
        // demo presses no keys and takes no picture).
        if !inner.demo && last_look.is_none_or(|t| now >= t + 1000) {
            look_at_needs(&inner);
        }
        let refused = !inner.lock().others.is_empty();

        // The PSP.
        if !refused && inner.lock().session.is_none() && last_look.is_none_or(|t| now >= t + 1000) {
            sessions.retain(|t| !t.is_finished());
            if inner.demo {
                let (r, w, shared) = pretend::pair();
                inner.lock().pretend = Some(shared);
                sessions.extend(start_session(&inner, Box::new(r), Box::new(w)));
            } else {
                let found = usb::look();
                if last_found.as_ref() != Some(&found) {
                    crate::log!("{}", found_text(&found));
                    last_found = Some(found.clone());
                }
                let ready = found == Found::Ready;
                let usb_mode = in_usb_mode(&found);
                inner.lock().found = found;
                tend_stick(&inner, usb_mode, now);
                if ready {
                    match usb::open() {
                        Ok((r, w)) => {
                            last_open_error.clear();
                            sessions.extend(start_session(&inner, Box::new(r), Box::new(w)));
                        }
                        Err(e) => {
                            if e != last_open_error {
                                crate::log!("error: the PSP could not be opened: {e}");
                                last_open_error = e.clone();
                            }
                            inner.lock().message = e;
                        }
                    }
                }
            }
        }
        if last_look.is_none_or(|t| now >= t + 1000) {
            last_look = Some(now);
        }

        if !refused && inner.lock().session.is_some() {
            if now >= last_ping + 1000 {
                last_ping = now;
                ping_id += 1;
                let mut st = inner.lock();
                st.control.push_back(proto::ping(ping_id, now as u32));
                inner.wake.notify_all();
            }
            follow_game(&inner, now);
        } else {
            let stopped = {
                let mut st = inner.lock();
                st.source = None;
                stop_media(&mut st)
            };
            drop(stopped);
        }

        if now >= last_rates + 1000 {
            let summary = now >= last_summary + 60_000;
            if summary {
                last_summary = now;
            }
            rates(&inner, now - last_rates, summary);
            last_rates = now;
        }
        std::thread::sleep(Duration::from_millis(100));
    }
    for t in sessions {
        let _ = t.join();
    }
}

/// What the system has to allow first (access.rs), looked at without the lock.
fn look_at_needs(inner: &Inner) {
    let wanted = {
        let st = inner.lock();
        let from_the_pc = matches!(st.settings.choice, Some(Choice::Window { .. } | Choice::Screen));
        access::Wanted { usb_refused: st.session.is_none() && st.found == Found::Refused, picture_or_sound: from_the_pc && (st.profile.picture || st.profile.sound) }
    };
    let needs = access::needs(wanted);
    let mut st = inner.lock();
    if st.needs != needs {
        for need in &needs {
            crate::log!("to be allowed first: {}", need.text);
        }
        if needs.is_empty() {
            crate::log!("what the system had to allow is allowed");
        }
        st.needs = needs;
    }
}

/// Raven Suite Pro may have been switched on or off, or renewed, or have expired: the picture
/// restarts with the right filter when what it unlocks changes (see `filter_for`).
fn look_at_pro(inner: &Inner) {
    let pro = inner.pro.lock().unwrap_or_else(|e| e.into_inner()).look();
    let mut st = inner.lock();
    if st.pro != pro {
        st.pro = pro;
    }
}

/// The filter the picture is scaled with: the profile's, but Downscaling only while Raven Suite
/// Pro unlocks it (else the area filter).
fn filter_for(st: &St) -> crate::scale::Filter {
    match st.profile.filter {
        crate::scale::Filter::Downscaling if !st.pro.downscaling => crate::scale::Filter::Area,
        f => f,
    }
}

/// Another app started: the PSP is told and let go.
fn refuse(inner: &Inner, st: &mut St, others: &[&str]) {
    st.mapper.release_all(&mut st.keys);
    if let Some(s) = st.session.as_mut() {
        s.closing = true;
        let note = exclusive::refusal(others);
        st.control.clear();
        st.control.push_back(proto::state(&proto::State { state: proto::state::REFUSED, note, ..Default::default() }));
        st.control.push_back(proto::bye(proto::BYE_REFUSED));
        inner.wake.notify_all();
    }
}

/// The rates for the window, once a second; with `summary`, a line in the log too.
fn rates(inner: &Inner, ms: u64, summary: bool) {
    let mut st = inner.lock();
    let c = std::mem::take(&mut st.counters);
    let per_s = 1000.0 / ms.max(1) as f32;
    st.pc.capture_fps = c.captured as f32 * per_s;
    st.pc.sent_fps = c.sent as f32 * per_s;
    st.pc.mb_per_s = c.bytes as f32 * per_s / 1_000_000.0;
    st.pc.frame_kb = if c.sent > 0 { c.frame_bytes as f32 / c.sent as f32 / 1000.0 } else { 0.0 };
    st.pc.scale_ms = if c.captured > 0 { c.scale_us as f32 / c.captured as f32 / 1000.0 } else { 0.0 };
    st.pc.encode_ms = if c.sent > 0 { c.encode_us as f32 / c.sent as f32 / 1000.0 } else { 0.0 };
    st.pc.sound_per_s = c.sound as f32 * per_s;
    st.pc.tiles = st.tiles;
    let size = (st.pc.source_width, st.pc.source_height);
    if st.source.is_some() && c.captured > 0 && size != st.logged_size {
        crate::log!("the picture: the source is {}x{}", size.0, size.1);
        st.logged_size = size;
    }
    let connected = st.session.as_ref().is_some_and(|s| s.reply.is_some());
    if summary && connected {
        let pc = &st.pc;
        let ping = st.ping_ms.map(|p| format!("{p:.0} ms")).unwrap_or_else(|| "none".into());
        let psp = st
            .stats
            .as_ref()
            .map(|s| {
                let delay = if s.latency_samples > 0 { format!(", button to screen {} ms", s.latency_ms) } else { String::new() };
                format!("; the PSP shows {:.1}/s, sound buffer {} ms, {} gaps{delay}", s.fps_x10 as f32 / 10.0, s.audio_ms, s.audio_underruns)
            })
            .unwrap_or_default();
        crate::log!(
            "rates: taken {:.1}/s, sent {:.1}/s, {:.2} MB/s, {:.1} KB a picture, scaling {:.1} ms, packing {:.1} ms, sound {:.0}/s, ping {ping}{psp}",
            pc.capture_fps,
            pc.sent_fps,
            pc.mb_per_s,
            pc.frame_kb,
            pc.scale_ms,
            pc.encode_ms,
            pc.sound_per_s
        );
    }
}

/// The game's window, the picture and the sound, the keys' destination, what the PSP shows.
///
/// In steps, so that the lock is never held during a window function or while the picture or
/// the sound starts or stops: what is wanted is read with the lock, the windows are looked at
/// without it, decisions are stored with it, the picture and the sound are started and
/// stopped without it, and what started is stored with it.
fn follow_game(inner: &Arc<Inner>, now: u64) {
    // 1. What is wanted.
    let (changes, choice, look, target, our_window, our_focus, elevated_pid, check_pad) = {
        let mut st = inner.lock();
        let look = st.windows_at.is_none_or(|t| now >= t + 1000);
        if look {
            st.windows_at = Some(now);
        }
        // Whether a virtual controller can be made: looked at every few seconds while the
        // profile wants one and none is plugged in (so a driver installed meanwhile is found).
        let check_pad = st.profile.uses_pad() && st.keys.pad.is_none() && !st.pad_plugging && st.pad_checked_at.is_none_or(|t| now >= t + 5000);
        if check_pad {
            st.pad_checked_at = Some(now);
        }
        (st.changes, st.settings.choice.clone(), look, st.target.clone(), st.our_window, st.our_focus, st.elevated_pid, check_pad)
    };

    // 2. The windows, without the lock. The game's window is found again now and then by its
    // program and title.
    let mut looked = None;
    if look {
        let windows = (inner.list_windows)();
        let found = match &choice {
            Some(Choice::Window { program, title, folder }) => {
                let same = |w: &&WindowInfo| w.program.eq_ignore_ascii_case(program) && (folder.is_empty() || w.folder.eq_ignore_ascii_case(folder));
                windows.iter().filter(same).find(|w| w.title == *title).or_else(|| windows.iter().find(same)).cloned()
            }
            _ => None,
        };
        let mut note = match (&choice, &found) {
            (Some(Choice::Window { title, .. }), None) => format!("{title} is not open."),
            _ => String::new(),
        };
        let mut elevated = elevated_pid;
        if let Some(t) = &found {
            let e = match elevated_pid {
                Some((pid, e)) if pid == t.pid => e,
                _ => input::is_elevated_above_us(t.pid).unwrap_or(false),
            };
            elevated = Some((t.pid, e));
            if e {
                note = "The game runs as administrator: start PSP-Controller as administrator too, or the keys do not reach it.".into();
            }
        }
        looked = Some((found, note, elevated));
    }
    let pad_check = check_pad.then(|| inner.pad_maker.map(|m| (m.check)())).flatten();
    let mut target = match &looked {
        Some((found, ..)) => found.clone(),
        None => target,
    };
    let gone = target.as_ref().is_some_and(|t| !inner.demo && !capture::window_exists(t.id));
    if gone {
        target = None;
    }
    // Where the keys go: to the game's window while it is in front (else nowhere, so a PSP
    // button never types into another program), never into PSP-Controller's own window.
    let fg_ours = our_window.is_some_and(capture::is_foreground) || our_focus;
    let in_front = target.as_ref().is_some_and(|t| capture::is_foreground(t.id));

    // 3. Decide, with the lock.
    let mut stopped: Stopped = (None, None, None);
    let mut start_picture = None;
    let mut start_sound = None;
    let mut plug_pad = None;
    {
        let mut guard = inner.lock();
        let st = &mut *guard;
        if st.changes != changes {
            // The player changed something meanwhile: look again next time round.
            st.windows_at = None;
            return;
        }
        if let Some((_, note, elevated)) = looked {
            if elevated.is_some_and(|(_, e)| e) && st.elevated_pid != elevated {
                crate::log!("the game runs as administrator: the keys reach it only if PSP-Controller does too");
            }
            st.target_note = note;
            st.elevated_pid = elevated;
        }
        if gone {
            st.windows_at = None;
        }
        if target.as_ref().map(|t| t.id) != st.target.as_ref().map(|t| t.id) {
            match &target {
                Some(t) => crate::log!("the game's window: \"{}\" ({}, {}x{}{})", t.title, t.program, t.width, t.height, if t.minimized { ", minimized" } else { "" }),
                None if st.target_note.is_empty() => crate::log!("the game's window: closed"),
                None => crate::log!("the game's window: none ({})", st.target_note),
            }
        }
        st.target = target;
        st.in_front = in_front;

        if let Some(found) = pad_check {
            if st.pad_found.as_ref() != Some(&found) {
                match &found {
                    Ok(()) => crate::log!("the virtual controller: {}", input::PAD_READY),
                    Err(p) => crate::log!("the virtual controller: {}", p.text()),
                }
            }
            st.pad_found = Some(found);
        }
        let connected = st.session.as_ref().is_some_and(|s| s.reply.is_some() && !s.closing);
        let window_chosen = matches!(choice, Some(Choice::Window { .. }));
        let allowed = st.playing && connected && (inner.demo || (!fg_ours && (!window_chosen || !st.settings.keys_only_to_game || st.in_front)));
        if allowed != st.keys_allowed {
            let why = if !st.playing {
                "not playing"
            } else if !connected {
                "no PSP"
            } else if fg_ours {
                "PSP-Controller's window is in front"
            } else {
                "the game's window is not in front"
            };
            if allowed {
                crate::log!("keys: go to the game");
            } else {
                crate::log!("keys: held back ({why})");
            }
        }
        if !allowed && st.keys_allowed {
            st.mapper.release_all(&mut st.keys);
        }
        st.keys_allowed = allowed;

        // A capture that stopped by itself (Linux and macOS: its window went away, nothing
        // was picked in the desktop's dialog): as one that would not start.
        if let Some(e) = st.capture.as_ref().and_then(|c| c.error()) {
            if st.picture_error != e {
                crate::log!("error: {e}");
            }
            stopped.0 = st.capture.take();
            if let Some(key) = st.source.take() {
                st.picture_failed = Some((key, now));
            }
            st.picture_error = e;
            st.last_state = None;
        }

        // The picture.
        let want_source = if st.playing && connected && st.profile.picture {
            let target = match &choice {
                Some(Choice::Screen) => Some(Target::Screen),
                Some(Choice::Test) => Some(TEST),
                _ => st.target.as_ref().map(|t| Target::Window(t.id)),
            };
            target.map(|target| SourceKey { target, max_fps: st.profile.max_fps, filter: filter_for(st), fill: st.profile.fill })
        } else {
            None
        };
        // A picture that would not start is tried again after a while, not at every round.
        let wait = st.picture_failed.as_ref().is_some_and(|(k, at)| want_source.as_ref() == Some(k) && now < at + 3000);
        if want_source.is_none() {
            st.picture_failed = None;
        }
        if want_source != st.source && !wait {
            if st.source.is_some() && want_source.is_none() {
                crate::log!("the picture stopped");
            }
            stopped.0 = st.capture.take();
            // Trying the picture that failed again leaves what was said about it standing
            // until it is known how this try went.
            if st.picture_failed.as_ref().is_none_or(|(k, _)| want_source.as_ref() != Some(k)) {
                st.picture_error.clear();
            }
            st.source = want_source.clone();
            st.want_key = true;
            st.logged_size = (0, 0);
            if let Some(key) = want_source {
                if key.target == TEST {
                    crate::log!("the picture: the test picture, {} a second", key.max_fps);
                    let weak = Arc::downgrade(inner);
                    std::thread::Builder::new().name("test picture".into()).spawn(move || test_picture(weak, key)).ok();
                } else if inner.demo {
                    st.picture_error = "The demo sends only the test picture.".into();
                } else {
                    start_picture = Some(key);
                }
            }
            st.last_state = None;
        }

        // The sound: of the game's program, when the PSP plays sound.
        let psp_audio = st.session.as_ref().and_then(|s| s.reply.as_ref()).is_some_and(|r| r.audio);
        // Of the game's program; for the whole screen, where the system can give that, of
        // everything the computer plays (the program "0").
        let want_pid = (st.playing && connected && psp_audio && st.profile.sound)
            .then(|| match st.source.as_ref().map(|s| s.target) {
                Some(Target::Window(_)) => st.target.as_ref().map(|t| t.pid),
                Some(Target::Screen) if sound::WHOLE_COMPUTER => Some(0),
                _ => None,
            })
            .flatten();
        if want_pid != st.sound.as_ref().map(|s| s.0) && want_pid != st.sound_failed_pid.filter(|_| want_pid.is_some()) {
            if st.sound.is_some() {
                crate::log!("the sound stopped");
            }
            stopped.1 = st.sound.take();
            st.sound_error.clear();
            st.sound_failed_pid = None;
            start_sound = want_pid;
            st.last_state = None;
        } else if want_pid.is_none() {
            st.sound_failed_pid = None;
        }

        // The virtual controller: plugged in while playing with a profile that uses it.
        let want_pad = st.playing && connected && st.profile.uses_pad();
        if !want_pad && st.keys.pad.is_some() {
            stopped.2 = st.keys.pad.take();
            st.keys.pad_error = None;
            crate::log!("the virtual controller: unplugged");
            st.last_state = None;
        }
        let missing = matches!(st.pad_found, Some(Err(PadProblem::Missing | PadProblem::Unsupported)));
        if want_pad && st.keys.pad.is_none() && !st.pad_plugging && !missing && st.pad_failed_at.is_none_or(|t| now >= t + 5000) {
            if let Some(maker) = inner.pad_maker {
                st.pad_plugging = true;
                plug_pad = Some(maker.plug_in);
            }
        }
    }

    // 4. Stop and start, without the lock.
    drop(stopped);
    let pad = plug_pad.map(|plug_in| plug_in());
    let picture = start_picture.map(|key| {
        let r = capture::start(key.target, key.max_fps, on_frame(Arc::downgrade(inner), key.filter, key.fill));
        (key, r)
    });
    let sound = start_sound.map(|pid| (pid, sound::start(pid, on_sound(Arc::downgrade(inner)))));

    // 5. Store what started, and tell the PSP what it shows.
    let mut late: Stopped = (None, None, None);
    {
        let mut guard = inner.lock();
        let st = &mut *guard;
        if let Some(r) = pad {
            st.pad_plugging = false;
            let connected = st.session.as_ref().is_some_and(|s| s.reply.is_some() && !s.closing);
            match r {
                Ok(mut device) if st.playing && connected && st.profile.uses_pad() => {
                    crate::log!("the virtual controller: an Xbox 360 controller plugged in");
                    let _ = device.update(&st.keys.pad_state);
                    st.keys.pad = Some(device);
                    st.keys.pad_error = None;
                    st.pad_found = Some(Ok(()));
                    st.pad_failed_at = None;
                }
                Ok(device) => late.2 = Some(device),
                Err(p) => {
                    if st.pad_found.as_ref() != Some(&Err(p.clone())) {
                        crate::log!("error: the virtual controller: {}", p.text());
                    }
                    st.pad_found = Some(Err(p));
                    st.pad_failed_at = Some(now);
                }
            }
            st.last_state = None;
        }
        if let Some((key, r)) = picture {
            let wanted = st.source.as_ref() == Some(&key);
            match r {
                Ok(c) if wanted => {
                    st.picture_error.clear();
                    let what = match key.target {
                        Target::Screen if capture::wayland_session() => "what is picked in the desktop's dialog",
                        Target::Screen => "the main screen",
                        _ => "the game's window",
                    };
                    let filter = match key.filter {
                        crate::scale::Filter::Area if st.profile.filter == crate::scale::Filter::Downscaling => {
                            "exact averages (the profile's Downscaling needs Raven Suite Pro)"
                        }
                        crate::scale::Filter::Area => "exact averages",
                        crate::scale::Filter::Nearest => "nearest pixel",
                        crate::scale::Filter::Downscaling => "Downscaling",
                    };
                    let fill = if key.fill { "filling the screen when the shape is close" } else { "keeping its shape" };
                    crate::log!("the picture: capturing {what}, up to {} a second, {filter}, {fill}", key.max_fps);
                    st.capture = Some(c);
                    st.picture_failed = None;
                }
                Ok(c) => late.0 = Some(c),
                Err(e) => {
                    if st.picture_failed.as_ref().is_none_or(|(k, _)| *k != key) || st.picture_error != e {
                        crate::log!("error: {e}");
                    }
                    if wanted {
                        st.picture_error = e;
                        st.source = None;
                        st.picture_failed = Some((key, now));
                    }
                }
            }
            st.last_state = None;
        }
        if let Some((pid, r)) = sound {
            match r {
                Ok(s) if st.sound.is_none() => {
                    crate::log!("the sound: {}", if pid == 0 { "everything this computer plays" } else { "the game's program's own" });
                    st.sound = Some((pid, s));
                }
                Ok(s) => late.1 = Some((pid, s)),
                Err(e) => {
                    crate::log!("error: {e}");
                    st.sound_error = e;
                    st.sound_failed_pid = Some(pid);
                }
            }
            st.last_state = None;
        }
        let connected = st.session.as_ref().is_some_and(|s| s.reply.is_some() && !s.closing);
        if connected {
            let choice = st.settings.choice.clone();
            let state = psp_state(st, &choice);
            if st.last_state.as_ref() != Some(&state) {
                st.control.push_back(proto::state(&state));
                st.last_state = Some(state);
                inner.wake.notify_all();
            }
        }
    }
    drop(late);
}

/// The test picture's stand-in target.
const TEST: Target = Target::Window(u64::MAX);

fn psp_state(st: &St, choice: &Option<Choice>) -> proto::State {
    let mut s = proto::State { profile: st.profile.name.clone(), ..Default::default() };
    s.state = if !st.playing {
        proto::state::STOPPED
    } else if !st.profile.picture {
        proto::state::CONTROLS
    } else if st.source.is_some() {
        proto::state::PICTURE
    } else {
        proto::state::NO_WINDOW
    };
    if st.sound.is_some() {
        s.flags |= proto::state::F_SOUND;
    }
    if st.in_front {
        s.flags |= proto::state::F_IN_FRONT;
    }
    s.target = match choice {
        Some(Choice::Screen) if capture::wayland_session() => "Picked on the computer".into(),
        Some(Choice::Screen) => "The whole screen".into(),
        Some(Choice::Test) => {
            s.flags |= proto::state::F_LATENCY;
            "Test picture: hold \u{d7} to time it".into()
        }
        _ => st.target.as_ref().map(|t| t.title.clone()).unwrap_or_default(),
    };
    let pad_problem = st.playing && st.profile.uses_pad() && st.keys.pad.is_none() && matches!(st.pad_found, Some(Err(_)));
    s.note = if !st.target_note.is_empty() {
        st.target_note.clone()
    } else if pad_problem {
        match st.pad_found {
            Some(Err(PadProblem::Missing)) => "No virtual gamepad: ViGEmBus is not on the PC. See PSP-Controller there.".into(),
            _ => "The virtual gamepad did not start: see PSP-Controller on the PC.".into(),
        }
    } else if st.playing && !st.keys_allowed && st.target.is_some() {
        "Click the game's window on the PC: the keys go to it only while it is in front.".into()
    } else {
        st.picture_error.clone()
    };
    s
}

/// Scales each picture of the game for the PSP and leaves it for the writer.
fn on_frame(weak: Weak<Inner>, filter: crate::scale::Filter, fill: bool) -> capture::OnFrame {
    let mut scaler = Scaler::default();
    let mut buf = vec![0u16; PIC_W * PIC_H];
    Box::new(move |px, w, h, stride| {
        let t0 = Instant::now();
        scaler.scale(px, w, h, stride, filter, fill, &mut buf);
        let us = t0.elapsed().as_micros() as u64;
        let Some(inner) = weak.upgrade() else { return };
        let mut st = inner.lock();
        std::mem::swap(&mut st.latest, &mut buf);
        st.latest_seq += 1;
        st.counters.captured += 1;
        st.counters.scale_us += us;
        st.pc.source_width = w as u32;
        st.pc.source_height = h as u32;
        inner.wake.notify_all();
    })
}

/// Cuts the game's sound into messages of 10 ms for the writer, keeping at most 120 ms waiting.
fn on_sound(weak: Weak<Inner>) -> sound::OnSamples {
    let mut pending: Vec<i16> = Vec::with_capacity(4096);
    let mut seq = 0u32;
    Box::new(move |samples| {
        pending.extend_from_slice(samples);
        let Some(inner) = weak.upgrade() else { return };
        let mut st = inner.lock();
        while pending.len() >= 441 * 2 {
            seq += 1;
            let msg = proto::audio(seq, &pending[..441 * 2]);
            pending.drain(..441 * 2);
            st.audio.push_back(msg);
            while st.audio.len() > 12 {
                st.audio.pop_front();
            }
        }
        inner.wake.notify_all();
    })
}

/// The test picture, drawn at the profile's rate while it is the source.
fn test_picture(weak: Weak<Inner>, key: SourceKey) {
    let every = Duration::from_micros(1_000_000 / key.max_fps.max(1) as u64);
    let mut buf = vec![0u16; PIC_W * PIC_H];
    loop {
        let Some(inner) = weak.upgrade() else { return };
        if inner.stop.load(Ordering::SeqCst) {
            return;
        }
        {
            let mut st = inner.lock();
            if st.source.as_ref() != Some(&key) {
                return;
            }
            let cross = st.input.buttons & btn::CROSS != 0;
            testpic::draw(&mut buf, inner.now(), cross);
            std::mem::swap(&mut st.latest, &mut buf);
            st.latest_seq += 1;
            st.counters.captured += 1;
            st.pc.source_width = PIC_W as u32;
            st.pc.source_height = PIC_H as u32;
            inner.wake.notify_all();
        }
        drop(inner);
        std::thread::sleep(every);
    }
}

// ---- a connection -----------------------------------------------------------------------------

fn start_session(inner: &Arc<Inner>, reader: Box<dyn LinkRead>, writer: Box<dyn LinkWrite>) -> Vec<JoinHandle<()>> {
    let id = {
        let mut st = inner.lock();
        st.sessions += 1;
        let id = st.sessions;
        st.session = Some(Session { id, reply: None, closing: false });
        st.control.clear();
        st.audio.clear();
        st.stats = None;
        st.ping_ms = None;
        st.message.clear();
        st.want_key = true;
        st.last_state = None;
        st.control.push_back(proto::hello(id as u32 ^ 0x5043_0000));
        id
    };
    let (a, b) = (inner.clone(), inner.clone());
    let r = std::thread::Builder::new().name("from the PSP".into()).spawn(move || read_loop(a, id, reader)).expect("thread");
    let w = std::thread::Builder::new().name("to the PSP".into()).spawn(move || write_loop(b, id, writer)).expect("thread");
    vec![r, w]
}

/// The connection ended: keys let go, the picture and the sound stopped.
fn end_session(inner: &Inner, id: u64, why: Option<String>) {
    let stopped = {
        let mut guard = inner.lock();
        let st = &mut *guard;
        if st.session.as_ref().is_none_or(|s| s.id != id) {
            return;
        }
        st.session = None;
        st.mapper.release_all(&mut st.keys);
        st.keys_allowed = false;
        st.input = Input::idle();
        st.control.clear();
        st.audio.clear();
        st.source = None;
        match why {
            Some(why) => {
                crate::log!("the connection ended: {why}");
                st.message = why;
            }
            None => crate::log!("the connection ended"),
        }
        inner.wake.notify_all();
        stop_media(st)
    };
    // With the lock let go: the picture's and the sound's threads may be waiting for it.
    drop(stopped);
}

fn read_loop(inner: Arc<Inner>, id: u64, mut reader: Box<dyn LinkRead>) {
    loop {
        if inner.stop.load(Ordering::SeqCst) || inner.lock().session.as_ref().is_none_or(|s| s.id != id) {
            return;
        }
        let wait = {
            let st = inner.lock();
            match st.mapper.next_deadline() {
                _ if st.mapper.wants_ticks() => Duration::from_millis(4),
                Some(t) => Duration::from_millis(t.saturating_sub(inner.now()).clamp(1, 50)),
                None => Duration::from_millis(50),
            }
        };
        let got = reader.recv(wait);
        let now = inner.now();
        let mut guard = inner.lock();
        let st = &mut *guard;
        match got {
            Ok(Some(bytes)) => match proto::decode(&bytes) {
                Ok(Incoming::HelloReply(reply)) => {
                    if let Some(s) = st.session.as_mut().filter(|s| s.id == id) {
                        let v = reply.app_version;
                        let takeover = match reply.takeover {
                            proto::TAKEOVER_PROJECTOR => ", after letting go of PSP-Projector's plugin",
                            proto::TAKEOVER_CONNECT => ", after letting go of PSP-Connect's plugin",
                            _ => "",
                        };
                        crate::log!(
                            "connected: {}, PSP-Controller {}.{}.{} on it, protocol {}, USB {}, its sound {}{takeover}",
                            model_name(reply.model),
                            (v >> 16) & 0xFF,
                            (v >> 8) & 0xFF,
                            v & 0xFF,
                            reply.version,
                            if reply.usb_speed == proto::SPEED_HIGH { "high speed" } else { "full speed (slow)" },
                            if reply.audio { "on" } else { "off" }
                        );
                        s.reply = Some(reply);
                        st.want_key = true;
                        st.last_state = None;
                    }
                }
                Ok(Incoming::Input(i)) => {
                    let cross_changed = (i.buttons ^ st.input.buttons) & btn::CROSS != 0;
                    st.input = i;
                    if i.flags & proto::INPUTF_KEYFRAME != 0 && now >= st.last_key_ms + 300 {
                        st.want_key = true;
                        st.last_key_ms = now;
                        inner.wake.notify_all();
                    }
                    if st.keys_allowed {
                        st.mapper.apply(&i, now, &mut st.keys);
                    }
                    // The test picture answers CROSS at once (that is what it times).
                    if cross_changed && st.source.as_ref().is_some_and(|s| s.target == TEST) {
                        testpic::draw(&mut st.latest, now, i.buttons & btn::CROSS != 0);
                        st.latest_seq += 1;
                        inner.wake.notify_all();
                    }
                }
                Ok(Incoming::Stats(s)) => st.stats = Some(s),
                Ok(Incoming::Pong(p)) => st.ping_ms = Some(now.saturating_sub(p.pc_time_ms as u64) as f32),
                Err(_) => {}
            },
            Ok(None) => {}
            Err(e) => {
                drop(guard);
                end_session(&inner, id, Some(if inner.demo { e } else { "The PSP was disconnected.".into() }));
                return;
            }
        }
        st.mapper.tick(now, &mut st.keys);
        if let KeyOut::Recorder(r) = &mut st.keys.out {
            for e in r.take() {
                st.key_log.push_back(e);
            }
            while st.key_log.len() > 12 {
                st.key_log.pop_front();
            }
        }
    }
}

fn write_loop(inner: Arc<Inner>, id: u64, mut writer: Box<dyn LinkWrite>) {
    let mut encoder = Encoder::new();
    let mut picture = vec![0u16; PIC_W * PIC_H];
    loop {
        enum Job {
            Send(Vec<u8>, bool),
            Frame(u64, bool, u32),
            Quit,
        }
        let job = {
            let mut st = inner.lock();
            loop {
                let mine = st.session.as_ref().is_some_and(|s| s.id == id);
                if !mine || (inner.stop.load(Ordering::SeqCst) && st.control.is_empty()) {
                    break Job::Quit;
                }
                if let Some(m) = st.control.pop_front() {
                    break Job::Send(m, false);
                }
                let closing = st.session.as_ref().is_some_and(|s| s.closing);
                if closing {
                    break Job::Quit;
                }
                let ready = st.session.as_ref().is_some_and(|s| s.reply.is_some());
                if ready {
                    if let Some(m) = st.audio.pop_front() {
                        break Job::Send(m, true);
                    }
                    if st.source.is_some() && (st.latest_seq != st.sent_seq || st.want_key) && st.latest_seq > 0 {
                        let key = std::mem::take(&mut st.want_key);
                        let seq = st.latest_seq;
                        picture.copy_from_slice(&st.latest);
                        break Job::Frame(seq, key, st.input.seq);
                    }
                }
                st = inner.wake.wait_timeout(st, Duration::from_millis(100)).unwrap().0;
            }
        };
        let result = match job {
            Job::Quit => {
                let _ = writer.idle();
                if inner.lock().session.as_ref().is_some_and(|s| s.id == id && s.closing) {
                    end_session(&inner, id, None);
                }
                return;
            }
            Job::Send(m, sound) => {
                let n = m.len();
                let r = writer.send(m);
                let mut st = inner.lock();
                st.counters.bytes += n as u64;
                if sound {
                    st.counters.sound += 1;
                }
                r
            }
            Job::Frame(seq, key, input_seq) => {
                // The picture before has arrived: this one is as new as it can be.
                let r = writer.idle();
                let t0 = Instant::now();
                let frame = encoder.encode(&picture, key, input_seq, inner.now() as u32);
                let us = t0.elapsed().as_micros() as u64;
                let mut st = inner.lock();
                st.sent_seq = seq;
                match (r, frame) {
                    (Err(e), _) => Err(e),
                    (Ok(()), None) => Ok(()),
                    (Ok(()), Some(f)) => {
                        let n = f.len() as u64;
                        st.counters.sent += 1;
                        st.counters.bytes += n;
                        st.counters.frame_bytes += n;
                        st.counters.encode_us += us;
                        st.tiles = encoder.counts;
                        std::mem::swap(&mut st.preview, &mut picture);
                        picture.copy_from_slice(&st.preview);
                        st.preview_seq += 1;
                        drop(st);
                        writer.send(f)
                    }
                }
            }
        };
        if let Err(e) = result {
            end_session(&inner, id, Some(if inner.demo { e } else { "The PSP was disconnected.".into() }));
            return;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::profiles;

    #[test]
    fn the_psp_app_on_the_memory_stick_is_explained() {
        let d = PathBuf::from("D:\\");
        assert_eq!(
            stick_message(&Seen::Updated { root: d.clone(), from: 0x000100, to: 0x000201 }),
            "PSP-Controller on the PSP is updated from 0.1.0 to 0.2.1. Leave USB mode, then start it on the PSP."
        );
        assert!(stick_message(&Seen::Missing(d.clone())).starts_with("PSP-Controller is not on the PSP's memory stick (D:) yet."));
        assert!(stick_message(&Seen::Failed { root: d.clone(), error: "Access is denied. (os error 5)".into() }).contains("(D:): Access is denied. (os error 5). Leave USB mode"));
        assert!(stick_message(&Seen::Failed { root: d.clone(), error: "The device is not ready.".into() }).contains("not ready. Leave"));
        assert_eq!(stick_message(&Seen::Nothing), stick_message(&Seen::LeftAlone(d)));
        // While connected: only an older app on the PSP is mentioned.
        assert!(psp_app_note(0x000100, Some(0x000200)).starts_with("The PSP has PSP-Controller 0.1.0, and this program brings 0.2.0."));
        assert_eq!(psp_app_note(0x000200, Some(0x000200)), "");
        assert_eq!(psp_app_note(0x000300, Some(0x000200)), "");
        assert_eq!(psp_app_note(0x000100, None), "");
        assert!(in_usb_mode(&Found::OtherMode(0x01C8)));
        assert!(!in_usb_mode(&Found::OtherMode(proto::PID_PROJECTOR)));
        assert!(!in_usb_mode(&Found::Ready));
    }

    #[test]
    fn the_demo_says_nothing_about_the_psp_app() {
        let engine = Engine::new(None, true);
        let threads = engine.start();
        wait_for("the pretend PSP", || engine.status().connection == "connected");
        let status = engine.status();
        assert_eq!(status.psp_app_note, "");
        assert!(!status.can_copy_psp_app);
        assert!(engine.copy_psp_app().is_err());
        engine.shutdown(Some(threads));
    }

    /// A button on the pretend PSP, held long enough for the PSP app to see it.
    fn press(engine: &Engine, bit: u32, down: bool) {
        engine.demo_button(bit, down);
        std::thread::sleep(Duration::from_millis(25));
    }

    fn wait_for(what: &str, mut ok: impl FnMut() -> bool) {
        let t = Instant::now();
        while !ok() {
            assert!(t.elapsed() < Duration::from_secs(5), "timed out waiting for {what}");
            std::thread::sleep(Duration::from_millis(10));
        }
    }

    /// The hang of the first round on a real PSP: the window's main thread waited for the lock
    /// in a command while the watcher, holding it, listed the windows and asked one of the
    /// app's own for its title, which waits for that same main thread. Here the watcher lists
    /// the real windows while another thread, which owns a window the listing would consider,
    /// hammers the lock through the window's commands and answers its messages in between, as
    /// a window's thread does. Both must keep going.
    #[cfg(windows)]
    #[test]
    fn the_watcher_never_waits_for_a_thread_that_waits_for_the_lock() {
        use std::sync::atomic::AtomicU32;
        static LISTED: AtomicU32 = AtomicU32::new(0);
        fn counted() -> Vec<WindowInfo> {
            LISTED.fetch_add(1, Ordering::SeqCst);
            capture::list_windows()
        }
        let mut engine = Engine::new(None, true);
        Arc::get_mut(&mut engine.0).unwrap().list_windows = counted;
        // No window chosen, so none on the desktop is taken for the game.
        engine.update_settings(|s| s.select_profile(profiles::DEFAULT_ID));
        let threads = engine.start();
        let commands = engine.clone();
        let (done, finished) = std::sync::mpsc::channel();
        std::thread::spawn(move || {
            let window = capture::TestWindow::listed();
            let t = Instant::now();
            let mut rounds = 0u32;
            while t.elapsed() < Duration::from_millis(2500) {
                commands.update_settings(|s| s.keys_only_to_game = !s.keys_only_to_game);
                commands.set_playing(rounds.is_multiple_of(2));
                let _ = commands.status();
                window.pump();
                rounds += 1;
            }
            drop(window);
            let _ = done.send(rounds);
        });
        let rounds = finished.recv_timeout(Duration::from_secs(20)).expect("stuck: the watcher waited for the window's thread while holding the lock");
        let listed = LISTED.load(Ordering::SeqCst);
        engine.shutdown(Some(threads));
        assert!(listed >= 5, "the windows were listed {listed} times");
        assert!(rounds > 100, "{rounds} rounds of commands");
    }

    /// The whole way with the pretend PSP: it connects, its buttons become (written-down) key
    /// presses, the test picture reaches its screen through the PSP's own decoder, and
    /// closing lets go of everything and says goodbye.
    #[test]
    fn the_pretend_psp_plays_the_test_picture() {
        let engine = Engine::new(None, true);
        engine.update_settings(|s| {
            s.select_profile("keyboard-wasd");
            s.choose(Some(Choice::Test));
        });
        let threads = engine.start();
        wait_for("the pretend PSP", || engine.status().connection == "connected");
        let psp = engine.pretend().unwrap();
        assert_eq!(psp.0.lock().unwrap().state.state, proto::state::STOPPED);

        engine.set_playing(true);
        wait_for("pictures on the pretend PSP", || psp.0.lock().unwrap().frames >= 3);
        let st = psp.0.lock().unwrap().state.clone();
        assert_eq!(st.state, proto::state::PICTURE);
        assert_eq!(st.profile, "Keyboard: WASD");
        assert!(st.flags & proto::state::F_LATENCY != 0);

        // CROSS on the PSP: Space on the PC, and the test picture's square turns white on the PSP.
        engine.demo_button(btn::CROSS, true);
        wait_for("Space", || engine.status().held_keys == ["Space"]);
        wait_for("the white square", || {
            let p = psp.0.lock().unwrap();
            p.picture[136 * PIC_W + 240] == 0xFFFF
        });
        engine.demo_button(btn::CROSS, false);
        wait_for("Space let go", || engine.status().held_keys.is_empty());
        let keys = engine.take_keys();
        assert_eq!(keys.iter().filter(|k| k.starts_with("Space")).count(), 0, "already moved to the log");
        let log = engine.status().key_log;
        assert_eq!(log, ["Space down", "Space up"]);

        // The pretend PSP's picture is the one the PC sent.
        let shown = psp.0.lock().unwrap().picture.clone();
        assert_eq!(engine.preview().len(), PIC_W * PIC_H * 2);
        assert!(shown.iter().any(|&p| p != 0));

        // Stopping lets go and tells the PSP.
        engine.demo_button(btn::UP, true);
        wait_for("W", || engine.status().held_keys == ["KeyW"]);
        engine.set_playing(false);
        assert!(engine.status().held_keys.is_empty());
        wait_for("the PSP told", || psp.0.lock().unwrap().state.state == proto::state::STOPPED);

        engine.shutdown(Some(threads));
        assert_eq!(psp.0.lock().unwrap().said_bye, Some(proto::BYE_CLOSED));
    }

    #[test]
    fn the_psp_menu_and_profile_changes_let_go_of_keys() {
        let engine = Engine::new(None, true);
        let threads = engine.start();
        wait_for("the pretend PSP", || engine.status().connection == "connected");
        engine.update_settings(|s| s.select_profile("keyboard-wasd"));
        engine.set_playing(true);
        wait_for("keys allowed", || engine.status().keys_allowed);
        press(&engine, btn::SQUARE, true);
        wait_for("Shift", || engine.status().held_keys == ["ShiftLeft"]);
        // SELECT + START opens the PSP's menu: Shift is let go though Square is still held.
        press(&engine, btn::SELECT, true);
        press(&engine, btn::START, true);
        wait_for("let go for the menu", || engine.status().held_keys.is_empty());
        press(&engine, btn::START, false);
        press(&engine, btn::SELECT, false);
        press(&engine, btn::SQUARE, false);
        // Changing the profile while a key is held lets go of it.
        press(&engine, btn::SELECT, true);
        press(&engine, btn::START, true); // closes the menu
        press(&engine, btn::START, false);
        press(&engine, btn::SELECT, false);
        press(&engine, btn::CROSS, true);
        wait_for("Space", || engine.status().held_keys == ["Space"]);
        engine.update_settings(|s| s.select_profile(profiles::DEFAULT_ID));
        assert!(engine.status().held_keys.is_empty());
        engine.shutdown(Some(threads));
    }

    /// The gamepad's profile in the demo: its state is written down like the keys, nothing is
    /// plugged in, and changing the profile puts the controller at rest.
    #[test]
    fn the_gamepads_state_is_written_down_in_the_demo() {
        let engine = Engine::new(None, true);
        let threads = engine.start();
        wait_for("the pretend PSP", || engine.status().connection == "connected");
        engine.update_settings(|s| s.select_profile("gamepad"));
        assert_eq!(engine.status().pad, "demo");
        engine.set_playing(true);
        wait_for("keys allowed", || engine.status().keys_allowed);
        press(&engine, btn::CROSS, true);
        wait_for("A", || engine.status().key_log.last().map(String::as_str) == Some("pad A"));
        assert_eq!(engine.status().held_keys, ["PadA"]);
        engine.update_settings(|s| s.select_profile("keyboard-wasd"));
        assert_eq!(engine.status().pad, "unused");
        // Cross is still held: the new profile presses its own key for it.
        wait_for("at rest", || engine.status().key_log.ends_with(&["pad rest".to_string(), "Space down".to_string()]));
        press(&engine, btn::CROSS, false);
        engine.shutdown(Some(threads));
    }

    mod stand_in {
        //! A stand-in for the virtual controller: counts the ones plugged in and writes down
        //! their states. No controller is ever made on the PC in the tests.
        use super::*;
        use std::sync::atomic::AtomicI32;

        pub static PLUGGED: AtomicI32 = AtomicI32::new(0);
        pub static STATES: Mutex<Vec<String>> = Mutex::new(Vec::new());

        struct StandIn;
        impl VirtualPad for StandIn {
            fn update(&mut self, pad: &Pad) -> Result<(), String> {
                STATES.lock().unwrap().push(pad.describe());
                Ok(())
            }
        }
        impl Drop for StandIn {
            fn drop(&mut self) {
                PLUGGED.fetch_sub(1, Ordering::SeqCst);
            }
        }
        pub fn check() -> Result<(), PadProblem> {
            Ok(())
        }
        pub fn plug_in() -> Result<Box<dyn VirtualPad>, PadProblem> {
            PLUGGED.fetch_add(1, Ordering::SeqCst);
            Ok(Box::new(StandIn))
        }
        pub fn missing() -> Result<(), PadProblem> {
            Err(PadProblem::Missing)
        }
        pub fn never() -> Result<Box<dyn VirtualPad>, PadProblem> {
            panic!("plugged in without the driver")
        }
    }

    #[test]
    fn the_virtual_controller_is_plugged_in_only_while_playing_with_a_profile_that_uses_it() {
        use stand_in::{PLUGGED, STATES};
        let plugged = || PLUGGED.load(Ordering::SeqCst);
        let mut engine = Engine::new(None, true);
        Arc::get_mut(&mut engine.0).unwrap().pad_maker = Some(PadMaker { check: stand_in::check, plug_in: stand_in::plug_in });
        let threads = engine.start();
        wait_for("the pretend PSP", || engine.status().connection == "connected");
        engine.set_playing(true);
        std::thread::sleep(Duration::from_millis(300));
        assert_eq!((plugged(), engine.status().pad), (0, "unused"), "a keyboard profile wants none");

        engine.update_settings(|s| s.select_profile("gamepad"));
        wait_for("plugged in", || plugged() == 1 && engine.status().pad == "on");
        press(&engine, btn::CROSS, true);
        wait_for("A on the controller", || STATES.lock().unwrap().last().map(String::as_str) == Some("A"));
        press(&engine, btn::CROSS, false);

        engine.set_playing(false);
        wait_for("unplugged when stopped", || plugged() == 0);
        assert_eq!(engine.status().pad, "ready");
        engine.set_playing(true);
        wait_for("plugged in again", || plugged() == 1);
        engine.update_settings(|s| s.select_profile("mouse"));
        wait_for("unplugged for a profile without it", || plugged() == 0);
        engine.update_settings(|s| s.select_profile("gamepad"));
        wait_for("and back", || plugged() == 1);
        engine.shutdown(Some(threads));
        assert_eq!(plugged(), 0, "closing unplugs it");
    }

    #[test]
    fn without_the_driver_the_window_and_the_psp_say_so() {
        let mut engine = Engine::new(None, true);
        Arc::get_mut(&mut engine.0).unwrap().pad_maker = Some(PadMaker { check: stand_in::missing, plug_in: stand_in::never });
        engine.update_settings(|s| s.select_profile("gamepad"));
        let threads = engine.start();
        wait_for("the pretend PSP", || engine.status().connection == "connected");
        wait_for("missing", || engine.status().pad == "missing");
        assert!(engine.status().pad_message.contains("ViGEmBus"));
        engine.set_playing(true);
        let psp = engine.pretend().unwrap();
        wait_for("the PSP told", || psp.0.lock().unwrap().state.note.contains("ViGEmBus"));
        engine.shutdown(Some(threads));
    }
}
