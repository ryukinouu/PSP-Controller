//! A pretend PSP, for trying the app without one (`--demo`) and for the tests: it takes the
//! messages the PC sends as the PSP app does, decoding each picture with the PSP's own frame
//! decoder (psp.rs) and keeping its sound in the PSP's own ring, and it sends controls (from
//! the window's drawing of the PSP, or from a test) and once a second what it saw.

use std::collections::VecDeque;
use std::sync::{Arc, Condvar, Mutex};
use std::time::{Duration, Instant};

use crate::proto::{self, psp_side, HelloReply, Input, Outgoing, Stats, PIC_H, PIC_W};
use crate::psp::{apply_frame, Filter, Ring};
use crate::usb::{LinkRead, LinkWrite};

pub struct PspState {
    pub picture: Vec<u16>,
    pub frames: u32,
    pub frame_errors: u32,
    pub bytes: u64,
    pub state: proto::State,
    pub audio: Ring,
    pub audio_messages: u32,
    pub session: Option<u32>,
    pub said_bye: Option<u32>,
    /// The buttons held on the pretend PSP (before its filter), and its stick.
    pub raw: u32,
    pub stick: (u8, u8),
    pub menu: bool,
    filter: Filter,
    input_seq: u32,
    to_pc: VecDeque<Vec<u8>>,
    last_input: Option<Input>,
    last_input_at: Option<Instant>,
    last_stats_at: Option<Instant>,
    started: Instant,
    pending_downs: u32,
    frames_at_stats: u32,
    pub closed: bool,
}

pub type Shared = Arc<(Mutex<PspState>, Condvar)>;

/// The two ends the engine talks to, and the pretend PSP's state.
pub fn pair() -> (PretendReader, PretendWriter, Shared) {
    let shared: Shared = Arc::new((
        Mutex::new(PspState {
            picture: vec![0; PIC_W * PIC_H],
            frames: 0,
            frame_errors: 0,
            bytes: 0,
            state: proto::State::default(),
            audio: Ring::new(16384, 1536, 6144),
            audio_messages: 0,
            session: None,
            said_bye: None,
            raw: 0,
            stick: (128, 128),
            menu: false,
            filter: Filter::new(),
            input_seq: 0,
            to_pc: VecDeque::new(),
            last_input: None,
            last_input_at: None,
            last_stats_at: None,
            started: Instant::now(),
            pending_downs: 0,
            frames_at_stats: 0,
            closed: false,
        }),
        Condvar::new(),
    ));
    (PretendReader(shared.clone()), PretendWriter(shared.clone()), shared)
}

impl PspState {
    fn now_us(&self) -> u32 {
        self.started.elapsed().as_micros() as u32
    }

    /// The controls as the PSP app sends them: filtered (SELECT + START opens its menu), at once
    /// when they change, and every 50 ms anyway.
    fn poll_input(&mut self, force: bool) {
        if self.session.is_none() {
            return;
        }
        let f = self.filter.step(self.raw);
        if f.menu_changed != 0 {
            self.menu = self.filter.menu();
        }
        let mut msg = Input { psp_time_us: self.now_us(), frame_shown: self.frames, ..Input::idle() };
        if self.menu {
            msg.flags |= proto::INPUTF_MENU;
        } else {
            msg.buttons = f.buttons;
            msg.downs = f.downs | self.pending_downs;
            msg.lx = self.stick.0;
            msg.ly = self.stick.1;
        }
        self.pending_downs = 0;
        let changed = self.last_input.is_none_or(|l| l.buttons != msg.buttons || l.flags != msg.flags || l.lx != msg.lx || l.ly != msg.ly) || msg.downs != 0;
        let due = self.last_input_at.is_none_or(|t| t.elapsed() >= Duration::from_millis(50));
        if !(changed || due || force) {
            return;
        }
        if !changed {
            msg.flags |= proto::INPUTF_HEARTBEAT;
        }
        self.input_seq += 1;
        msg.seq = self.input_seq;
        self.to_pc.push_back(psp_side::input(&msg));
        self.last_input = Some(msg);
        self.last_input_at = Some(Instant::now());
    }

    fn poll_stats(&mut self) {
        if self.session.is_none() || self.last_stats_at.is_some_and(|t| t.elapsed() < Duration::from_secs(1)) {
            return;
        }
        let secs = self.last_stats_at.map_or(1.0, |t| t.elapsed().as_secs_f32());
        let fps_x10 = ((self.frames - self.frames_at_stats) as f32 * 10.0 / secs.max(0.1)).round() as u16;
        self.frames_at_stats = self.frames;
        self.last_stats_at = Some(Instant::now());
        let s = Stats {
            psp_time_us: self.now_us(),
            frames_received: self.frames,
            frames_shown: self.frames,
            fps_x10,
            bytes_received: self.bytes as u32,
            audio_ms: (self.audio.level() * 1000 / 44100) as u16,
            audio_underruns: self.audio.underruns(),
            audio_dropped: self.audio.dropped() + self.audio.overflowed(),
            battery: Some(84),
            rx_chunk: 32768,
            rx_errors: self.frame_errors,
            ..Default::default()
        };
        self.to_pc.push_back(psp_side::stats(&s));
    }

    /// Plays the sound that waits, as the PSP's audio thread would.
    pub fn play(&mut self, frames: usize) -> u32 {
        let mut out = vec![0u32; frames];
        self.audio.read(&mut out)
    }

    /// Presses or lets go of a button on the pretend PSP.
    pub fn set_button(&mut self, bit: u32, down: bool) {
        if down {
            self.raw |= bit;
        } else {
            self.raw &= !bit;
        }
    }
}

pub struct PretendReader(Shared);
pub struct PretendWriter(Shared);

impl LinkRead for PretendReader {
    fn recv(&mut self, timeout: Duration) -> Result<Option<Vec<u8>>, String> {
        let (lock, wake) = &*self.0;
        let deadline = Instant::now() + timeout;
        let mut s = lock.lock().unwrap();
        loop {
            if s.closed {
                return Err("The pretend PSP was unplugged.".into());
            }
            s.poll_input(false);
            s.poll_stats();
            if let Some(m) = s.to_pc.pop_front() {
                return Ok(Some(m));
            }
            let now = Instant::now();
            if now >= deadline {
                return Ok(None);
            }
            s = wake.wait_timeout(s, (deadline - now).min(Duration::from_millis(5))).unwrap().0;
        }
    }
}

impl LinkWrite for PretendWriter {
    fn send(&mut self, message: Vec<u8>) -> Result<(), String> {
        let (lock, wake) = &*self.0;
        let mut s = lock.lock().unwrap();
        if s.closed {
            return Err("The pretend PSP was unplugged.".into());
        }
        s.bytes += message.len() as u64;
        match proto::decode_outgoing(&message) {
            Ok(Outgoing::Hello { session }) => {
                s.session = Some(session);
                s.said_bye = None;
                s.audio.clear();
                let reply = HelloReply {
                    version: proto::PROTO_VERSION,
                    usb_speed: proto::SPEED_HIGH,
                    model: 2,
                    session,
                    app_version: 0x000100,
                    max_message: proto::MAX_MESSAGE as u32,
                    width: PIC_W as u16,
                    height: PIC_H as u16,
                    pixel_format: proto::PIXEL_PSP5650,
                    audio: true,
                    takeover: 0,
                };
                s.to_pc.push_back(psp_side::hello_reply(&reply));
                s.poll_input(true);
            }
            Ok(Outgoing::State(st)) => s.state = st,
            Ok(Outgoing::Frame(payload)) => {
                let mut picture = std::mem::take(&mut s.picture);
                match apply_frame(&mut picture, payload) {
                    Ok(_) => s.frames += 1,
                    Err(_) => s.frame_errors += 1,
                }
                s.picture = picture;
            }
            Ok(Outgoing::Audio { samples, .. }) => {
                let frames: Vec<u32> = samples.as_chunks::<2>().0.iter().map(|c| (c[0] as u16 as u32) | ((c[1] as u16 as u32) << 16)).collect();
                s.audio.write(&frames);
                s.audio_messages += 1;
            }
            Ok(Outgoing::Ping { id, pc_time_ms }) => {
                let pong = proto::Pong { id, pc_time_ms, psp_time_us: s.now_us() };
                s.to_pc.push_back(psp_side::pong(&pong));
            }
            Ok(Outgoing::Bye { reason }) => {
                s.said_bye = Some(reason);
                s.session = None;
            }
            Err(_) => s.frame_errors += 1,
        }
        wake.notify_all();
        Ok(())
    }
}
