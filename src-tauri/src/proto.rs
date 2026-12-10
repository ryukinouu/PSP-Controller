//! The messages between the PC and the PSP over USB, byte for byte as psp/common/pctl_proto.h
//! has them (docs/protocol.md explains them). Each message is one USB transfer: an 8-byte
//! header (magic, type, flags, payload length), then the payload, all little endian.

pub const USB_VID: u16 = 0x054C;
pub const USB_PID: u16 = 0xC0C1;
pub const EP_IN: u8 = 0x81;
pub const EP_OUT: u8 = 0x02;
/// The other Raven Suite apps' USB product IDs on the PSP (PSP-Projector, PSP-Connect).
pub const PID_PROJECTOR: u16 = 0x01C9;
pub const PID_CONNECT: [u16; 3] = [0xC0DE, 0xC0DF, 0xC0E0];
/// The PSP's own USB modes: memory stick (USB mode) and the system's others.
pub const PID_PSP_SYSTEM: [u16; 2] = [0x01C8, 0x02D2];

pub const PROTO_VERSION: u16 = 1;
pub const MAGIC: u16 = 0x4350;
pub const HELLO_MAGIC: u32 = 0x4C54_4350;
pub const HDR_SIZE: usize = 8;
pub const MAX_MESSAGE: usize = 288 * 1024;

pub const PIC_W: usize = 480;
pub const PIC_H: usize = 272;

pub mod msg {
    pub const HELLO: u8 = 0x01;
    pub const STATE: u8 = 0x02;
    pub const FRAME: u8 = 0x03;
    pub const AUDIO: u8 = 0x04;
    pub const PING: u8 = 0x05;
    pub const BYE: u8 = 0x06;
    pub const HELLO_REPLY: u8 = 0x41;
    pub const INPUT: u8 = 0x42;
    pub const STATS: u8 = 0x43;
    pub const PONG: u8 = 0x44;
}

pub const HELLO_SIZE: usize = 16;
pub const HELLO_REPLY_SIZE: usize = 28;
pub const STATE_SIZE: usize = 164;
pub const FRAME_HDR_SIZE: usize = 24;
pub const AUDIO_HDR_SIZE: usize = 12;
pub const PING_SIZE: usize = 12;
pub const BYE_SIZE: usize = 4;
pub const INPUT_SIZE: usize = 24;
pub const STATS_SIZE: usize = 44;

/// What the PC is doing, for the PSP's screen.
pub mod state {
    pub const STOPPED: u8 = 0;
    pub const CONTROLS: u8 = 1;
    pub const PICTURE: u8 = 2;
    pub const NO_WINDOW: u8 = 3;
    pub const REFUSED: u8 = 4;
    pub const F_SOUND: u8 = 1;
    pub const F_IN_FRONT: u8 = 2;
    pub const F_LATENCY: u8 = 4;
}

pub const SPEED_FULL: u8 = 1;
pub const SPEED_HIGH: u8 = 2;
pub const TAKEOVER_PROJECTOR: u8 = 1;
pub const TAKEOVER_CONNECT: u8 = 2;

pub mod tile {
    pub const SIZE: usize = 16;
    pub const X: usize = 30;
    pub const Y: usize = 17;
    pub const COUNT: usize = X * Y;
    pub const FILL: u8 = 0;
    pub const RAW: u8 = 1;
    pub const RLE: u8 = 2;
    pub const PAL4: u8 = 3;
    pub const PAL8: u8 = 4;
}
pub const FRAMEF_KEY: u8 = 1;
pub const PIXEL_PSP5650: u8 = 1;
pub const BYE_CLOSED: u32 = 0;
pub const BYE_REFUSED: u32 = 1;

/// The PSP's buttons (pspctrl's bits).
pub mod btn {
    pub const SELECT: u32 = 0x0001;
    pub const START: u32 = 0x0008;
    pub const UP: u32 = 0x0010;
    pub const RIGHT: u32 = 0x0020;
    pub const DOWN: u32 = 0x0040;
    pub const LEFT: u32 = 0x0080;
    pub const L: u32 = 0x0100;
    pub const R: u32 = 0x0200;
    pub const TRIANGLE: u32 = 0x1000;
    pub const CIRCLE: u32 = 0x2000;
    pub const CROSS: u32 = 0x4000;
    pub const SQUARE: u32 = 0x8000;
    pub const ALL: u32 = 0xF3F9;
}

pub const INPUTF_HEARTBEAT: u8 = 1;
pub const INPUTF_MENU: u8 = 2;
pub const INPUTF_KEYFRAME: u8 = 4;
pub const STATSF_BACKLIGHT_OFF: u8 = 1;
pub const STATSF_CHARGING: u8 = 2;
pub const STATSF_MENU: u8 = 4;

/// The length a message is sent with: one more byte when it would end exactly on a USB packet,
/// so the transfer always ends with a short packet (the PSP reads until one).
pub fn wire_length(n: usize) -> usize {
    if n.is_multiple_of(64) {
        n + 1
    } else {
        n
    }
}

/// A message being built: header space first, then the payload.
pub fn begin(kind: u8, capacity: usize) -> Vec<u8> {
    let mut v = Vec::with_capacity(HDR_SIZE + capacity + 1);
    v.extend_from_slice(&MAGIC.to_le_bytes());
    v.push(kind);
    v.push(0);
    v.extend_from_slice(&[0; 4]);
    v
}

/// Writes the header's length and pads the message for the wire.
pub fn finish(mut v: Vec<u8>) -> Vec<u8> {
    let length = (v.len() - HDR_SIZE) as u32;
    v[4..8].copy_from_slice(&length.to_le_bytes());
    if wire_length(v.len()) != v.len() {
        v.push(0);
    }
    v
}

pub fn message(kind: u8, payload: &[u8]) -> Vec<u8> {
    let mut v = begin(kind, payload.len());
    v.extend_from_slice(payload);
    finish(v)
}

pub fn hello(session: u32) -> Vec<u8> {
    let mut p = Vec::with_capacity(HELLO_SIZE);
    p.extend_from_slice(&HELLO_MAGIC.to_le_bytes());
    p.extend_from_slice(&PROTO_VERSION.to_le_bytes());
    p.extend_from_slice(&0u16.to_le_bytes());
    p.extend_from_slice(&session.to_le_bytes());
    p.extend_from_slice(&0u32.to_le_bytes());
    message(msg::HELLO, &p)
}

/// What the PC tells the PSP to show.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct State {
    pub state: u8,
    pub flags: u8,
    pub profile: String,
    pub target: String,
    pub note: String,
}

/// `text` in at most `room - 1` bytes of UTF-8, cut at a character, then zeros.
fn put_text(out: &mut Vec<u8>, text: &str, room: usize) {
    let mut end = text.len().min(room - 1);
    while !text.is_char_boundary(end) {
        end -= 1;
    }
    out.extend_from_slice(&text.as_bytes()[..end]);
    out.resize(out.len() + room - end, 0);
}

pub fn state(s: &State) -> Vec<u8> {
    let mut p = Vec::with_capacity(STATE_SIZE);
    p.push(s.state);
    p.push(s.flags);
    p.extend_from_slice(&[0, 0]);
    put_text(&mut p, &s.profile, 40);
    put_text(&mut p, &s.target, 40);
    put_text(&mut p, &s.note, 80);
    message(msg::STATE, &p)
}

/// A FRAME's header (the tiles follow it).
pub fn frame_header(out: &mut Vec<u8>, frame: u32, input_seq: u32, pc_time_ms: u32, tiles: u16, key: bool) {
    out.extend_from_slice(&frame.to_le_bytes());
    out.extend_from_slice(&input_seq.to_le_bytes());
    out.extend_from_slice(&pc_time_ms.to_le_bytes());
    out.extend_from_slice(&(PIC_W as u16).to_le_bytes());
    out.extend_from_slice(&(PIC_H as u16).to_le_bytes());
    out.extend_from_slice(&tiles.to_le_bytes());
    out.push(PIXEL_PSP5650);
    out.push(if key { FRAMEF_KEY } else { 0 });
    out.extend_from_slice(&[0; 4]);
}

/// Sound: 16-bit stereo at 44.1 kHz, `samples` interleaved left, right.
pub fn audio(seq: u32, samples: &[i16]) -> Vec<u8> {
    let frames = samples.len() / 2;
    let mut v = begin(msg::AUDIO, AUDIO_HDR_SIZE + frames * 4);
    v.extend_from_slice(&seq.to_le_bytes());
    v.extend_from_slice(&44100u32.to_le_bytes());
    v.extend_from_slice(&(frames as u16).to_le_bytes());
    v.push(2);
    v.push(1);
    for s in &samples[..frames * 2] {
        v.extend_from_slice(&s.to_le_bytes());
    }
    finish(v)
}

pub fn ping(id: u32, pc_time_ms: u32) -> Vec<u8> {
    let mut p = Vec::with_capacity(PING_SIZE);
    p.extend_from_slice(&id.to_le_bytes());
    p.extend_from_slice(&pc_time_ms.to_le_bytes());
    p.extend_from_slice(&0u32.to_le_bytes());
    message(msg::PING, &p)
}

pub fn bye(reason: u32) -> Vec<u8> {
    message(msg::BYE, &reason.to_le_bytes())
}

/// The PSP's answer to HELLO.
#[derive(Debug, Clone, Default, PartialEq, Eq, serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub struct HelloReply {
    pub version: u16,
    pub usb_speed: u8,
    pub model: u8,
    pub session: u32,
    pub app_version: u32,
    pub max_message: u32,
    pub width: u16,
    pub height: u16,
    pub pixel_format: u8,
    pub audio: bool,
    pub takeover: u8,
}

/// The PSP's controls.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Input {
    pub seq: u32,
    pub psp_time_us: u32,
    pub buttons: u32,
    pub downs: u32,
    pub lx: u8,
    pub ly: u8,
    pub flags: u8,
    pub frame_shown: u32,
}

impl Input {
    /// Nothing held, the stick in the middle.
    pub fn idle() -> Self {
        Input { lx: 128, ly: 128, ..Default::default() }
    }
}

/// What the PSP saw, once a second.
#[derive(Debug, Clone, Default, PartialEq, Eq, serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Stats {
    pub psp_time_us: u32,
    pub frames_received: u32,
    pub frames_shown: u32,
    pub bytes_received: u32,
    pub fps_x10: u16,
    pub decode_us: u16,
    pub draw_us: u16,
    pub audio_ms: u16,
    pub audio_underruns: u32,
    pub audio_dropped: u32,
    pub latency_ms: u16,
    pub latency_samples: u16,
    /// Percent; None when the PSP does not know (no battery).
    pub battery: Option<u8>,
    pub flags: u8,
    pub rx_chunk: u32,
    pub rx_errors: u32,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Pong {
    pub id: u32,
    pub pc_time_ms: u32,
    pub psp_time_us: u32,
}

/// A message from the PSP.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Incoming {
    HelloReply(HelloReply),
    Input(Input),
    Stats(Stats),
    Pong(Pong),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum DecodeError {
    Short,
    Magic,
    Unknown(u8),
}

struct Reader<'a> {
    p: &'a [u8],
    at: usize,
}

impl Reader<'_> {
    fn u8(&mut self) -> u8 {
        self.at += 1;
        self.p[self.at - 1]
    }
    fn u16(&mut self) -> u16 {
        self.at += 2;
        u16::from_le_bytes([self.p[self.at - 2], self.p[self.at - 1]])
    }
    fn u32(&mut self) -> u32 {
        self.at += 4;
        u32::from_le_bytes(self.p[self.at - 4..self.at].try_into().unwrap())
    }
}

/// One message from the PSP (one USB transfer, perhaps with its padding byte).
pub fn decode(bytes: &[u8]) -> Result<Incoming, DecodeError> {
    if bytes.len() < HDR_SIZE {
        return Err(DecodeError::Short);
    }
    if u16::from_le_bytes([bytes[0], bytes[1]]) != MAGIC {
        return Err(DecodeError::Magic);
    }
    let kind = bytes[2];
    let length = u32::from_le_bytes(bytes[4..8].try_into().unwrap()) as usize;
    if bytes.len() < HDR_SIZE + length {
        return Err(DecodeError::Short);
    }
    let p = &bytes[HDR_SIZE..HDR_SIZE + length];
    let need = match kind {
        msg::HELLO_REPLY => HELLO_REPLY_SIZE,
        msg::INPUT => INPUT_SIZE,
        msg::STATS => STATS_SIZE,
        msg::PONG => PING_SIZE,
        other => return Err(DecodeError::Unknown(other)),
    };
    if p.len() < need {
        return Err(DecodeError::Short);
    }
    let mut r = Reader { p, at: 0 };
    Ok(match kind {
        msg::HELLO_REPLY => {
            if r.u32() != HELLO_MAGIC {
                return Err(DecodeError::Magic);
            }
            let reply = HelloReply {
                version: r.u16(),
                usb_speed: r.u8(),
                model: r.u8(),
                session: r.u32(),
                app_version: r.u32(),
                max_message: r.u32(),
                width: r.u16(),
                height: r.u16(),
                pixel_format: r.u8(),
                audio: r.u8() != 0,
                takeover: r.u8(),
            };
            Incoming::HelloReply(reply)
        }
        msg::INPUT => {
            let seq = r.u32();
            let psp_time_us = r.u32();
            let buttons = r.u32() & btn::ALL;
            let downs = r.u32() & btn::ALL;
            let lx = r.u8();
            let ly = r.u8();
            let flags = r.u8();
            r.u8();
            let frame_shown = r.u32();
            Incoming::Input(Input { seq, psp_time_us, buttons, downs, lx, ly, flags, frame_shown })
        }
        msg::STATS => {
            let mut s = Stats {
                psp_time_us: r.u32(),
                frames_received: r.u32(),
                frames_shown: r.u32(),
                bytes_received: r.u32(),
                fps_x10: r.u16(),
                decode_us: r.u16(),
                draw_us: r.u16(),
                audio_ms: r.u16(),
                audio_underruns: r.u32(),
                audio_dropped: r.u32(),
                latency_ms: r.u16(),
                latency_samples: r.u16(),
                ..Default::default()
            };
            let battery = r.u8();
            s.battery = (battery <= 100).then_some(battery);
            s.flags = r.u8();
            s.rx_chunk = r.u16() as u32 * 64;
            s.rx_errors = r.u32();
            Incoming::Stats(s)
        }
        _ => Incoming::Pong(Pong { id: r.u32(), pc_time_ms: r.u32(), psp_time_us: r.u32() }),
    })
}

/// The messages the PSP sends, for the pretend PSP and the tests.
pub mod psp_side {
    use super::*;

    pub fn hello_reply(h: &HelloReply) -> Vec<u8> {
        let mut p = Vec::with_capacity(HELLO_REPLY_SIZE);
        p.extend_from_slice(&HELLO_MAGIC.to_le_bytes());
        p.extend_from_slice(&h.version.to_le_bytes());
        p.push(h.usb_speed);
        p.push(h.model);
        p.extend_from_slice(&h.session.to_le_bytes());
        p.extend_from_slice(&h.app_version.to_le_bytes());
        p.extend_from_slice(&h.max_message.to_le_bytes());
        p.extend_from_slice(&h.width.to_le_bytes());
        p.extend_from_slice(&h.height.to_le_bytes());
        p.push(h.pixel_format);
        p.push(h.audio as u8);
        p.push(h.takeover);
        p.push(0);
        message(msg::HELLO_REPLY, &p)
    }

    pub fn input(i: &Input) -> Vec<u8> {
        let mut p = Vec::with_capacity(INPUT_SIZE);
        p.extend_from_slice(&i.seq.to_le_bytes());
        p.extend_from_slice(&i.psp_time_us.to_le_bytes());
        p.extend_from_slice(&i.buttons.to_le_bytes());
        p.extend_from_slice(&i.downs.to_le_bytes());
        p.extend_from_slice(&[i.lx, i.ly, i.flags, 0]);
        p.extend_from_slice(&i.frame_shown.to_le_bytes());
        message(msg::INPUT, &p)
    }

    pub fn stats(s: &Stats) -> Vec<u8> {
        let mut p = Vec::with_capacity(STATS_SIZE);
        for v in [s.psp_time_us, s.frames_received, s.frames_shown, s.bytes_received] {
            p.extend_from_slice(&v.to_le_bytes());
        }
        for v in [s.fps_x10, s.decode_us, s.draw_us, s.audio_ms] {
            p.extend_from_slice(&v.to_le_bytes());
        }
        p.extend_from_slice(&s.audio_underruns.to_le_bytes());
        p.extend_from_slice(&s.audio_dropped.to_le_bytes());
        p.extend_from_slice(&s.latency_ms.to_le_bytes());
        p.extend_from_slice(&s.latency_samples.to_le_bytes());
        p.push(s.battery.unwrap_or(255));
        p.push(s.flags);
        p.extend_from_slice(&((s.rx_chunk / 64) as u16).to_le_bytes());
        p.extend_from_slice(&s.rx_errors.to_le_bytes());
        message(msg::STATS, &p)
    }

    pub fn pong(p: &Pong) -> Vec<u8> {
        let mut v = Vec::with_capacity(PING_SIZE);
        for x in [p.id, p.pc_time_ms, p.psp_time_us] {
            v.extend_from_slice(&x.to_le_bytes());
        }
        message(msg::PONG, &v)
    }
}

/// A message from the PC as the PSP reads it (for the pretend PSP and the tests).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Outgoing<'a> {
    Hello { session: u32 },
    State(State),
    Frame(&'a [u8]),
    Audio { seq: u32, samples: Vec<i16> },
    Ping { id: u32, pc_time_ms: u32 },
    Bye { reason: u32 },
}

fn text(bytes: &[u8]) -> String {
    let end = bytes.iter().position(|&b| b == 0).unwrap_or(bytes.len());
    String::from_utf8_lossy(&bytes[..end]).into_owned()
}

pub fn decode_outgoing(bytes: &[u8]) -> Result<Outgoing<'_>, DecodeError> {
    if bytes.len() < HDR_SIZE {
        return Err(DecodeError::Short);
    }
    if u16::from_le_bytes([bytes[0], bytes[1]]) != MAGIC {
        return Err(DecodeError::Magic);
    }
    let kind = bytes[2];
    let length = u32::from_le_bytes(bytes[4..8].try_into().unwrap()) as usize;
    if bytes.len() < HDR_SIZE + length {
        return Err(DecodeError::Short);
    }
    let p = &bytes[HDR_SIZE..HDR_SIZE + length];
    let need = match kind {
        msg::HELLO => HELLO_SIZE,
        msg::STATE => STATE_SIZE,
        msg::FRAME => FRAME_HDR_SIZE,
        msg::AUDIO => AUDIO_HDR_SIZE,
        msg::PING => PING_SIZE,
        msg::BYE => BYE_SIZE,
        other => return Err(DecodeError::Unknown(other)),
    };
    if p.len() < need {
        return Err(DecodeError::Short);
    }
    let mut r = Reader { p, at: 0 };
    Ok(match kind {
        msg::HELLO => {
            if r.u32() != HELLO_MAGIC {
                return Err(DecodeError::Magic);
            }
            r.u16();
            r.u16();
            Outgoing::Hello { session: r.u32() }
        }
        msg::STATE => Outgoing::State(State {
            state: p[0],
            flags: p[1],
            profile: text(&p[4..44]),
            target: text(&p[44..84]),
            note: text(&p[84..164]),
        }),
        msg::FRAME => Outgoing::Frame(p),
        msg::AUDIO => {
            let seq = r.u32();
            r.u32();
            let frames = r.u16() as usize;
            if p.len() < AUDIO_HDR_SIZE + frames * 4 {
                return Err(DecodeError::Short);
            }
            let samples = p[AUDIO_HDR_SIZE..AUDIO_HDR_SIZE + frames * 4]
                .as_chunks::<2>().0.iter()
                .map(|c| i16::from_le_bytes([c[0], c[1]]))
                .collect();
            Outgoing::Audio { seq, samples }
        }
        msg::PING => Outgoing::Ping { id: r.u32(), pc_time_ms: r.u32() },
        _ => Outgoing::Bye { reason: r.u32() },
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sizes_and_fields_match_the_c_header() {
        let c = crate::psp::c_layout();
        let rust = [
            HDR_SIZE,
            HELLO_SIZE,
            HELLO_REPLY_SIZE,
            STATE_SIZE,
            FRAME_HDR_SIZE,
            AUDIO_HDR_SIZE,
            PING_SIZE,
            BYE_SIZE,
            INPUT_SIZE,
            STATS_SIZE,
            // offsets: hello_reply max_message, takeover; state target, note; frame tiles,
            // flags; input lx, frame_shown; stats fps_x10, audio_underruns, latency_ms,
            // battery, rx_chunk, rx_errors
            16,
            26,
            44,
            84,
            16,
            19,
            16,
            20,
            16,
            24,
            32,
            36,
            38,
            40,
        ];
        assert_eq!(c, rust.iter().map(|&v| v as u32).collect::<Vec<_>>());
        // The encoders write exactly those sizes.
        assert_eq!(hello(1).len(), HDR_SIZE + HELLO_SIZE);
        assert_eq!(state(&State::default()).len(), HDR_SIZE + STATE_SIZE);
        assert_eq!(ping(1, 2).len(), HDR_SIZE + PING_SIZE);
        assert_eq!(psp_side::input(&Input::idle()).len(), HDR_SIZE + INPUT_SIZE);
        assert_eq!(psp_side::stats(&Stats::default()).len(), HDR_SIZE + STATS_SIZE);
        assert_eq!(psp_side::hello_reply(&HelloReply::default()).len(), HDR_SIZE + HELLO_REPLY_SIZE);
    }

    #[test]
    fn a_message_that_would_end_on_a_packet_gets_one_more_byte() {
        assert_eq!(wire_length(63), 63);
        assert_eq!(wire_length(64), 65);
        assert_eq!(wire_length(512), 513);
        // 8 + 56 = 64 bytes: padded, and the header still says 56.
        let m = message(msg::PING, &[1; 56]);
        assert_eq!(m.len(), 65);
        assert_eq!(u32::from_le_bytes(m[4..8].try_into().unwrap()), 56);
        assert_eq!(*m.last().unwrap(), 0);
        // Sound of 13 frames: 8 + 12 + 52 = 72, not padded.
        assert_eq!(audio(1, &[0; 26]).len(), 72);
    }

    #[test]
    fn messages_from_the_psp_are_read_back() {
        let input = Input { seq: 9, psp_time_us: 123_456, buttons: btn::CROSS | btn::UP, downs: btn::CROSS, lx: 3, ly: 250, flags: INPUTF_KEYFRAME, frame_shown: 77 };
        assert_eq!(decode(&psp_side::input(&input)), Ok(Incoming::Input(input)));

        let stats = Stats {
            psp_time_us: 1,
            frames_received: 2,
            frames_shown: 3,
            bytes_received: 4,
            fps_x10: 598,
            decode_us: 900,
            draw_us: 1200,
            audio_ms: 40,
            audio_underruns: 5,
            audio_dropped: 6,
            latency_ms: 48,
            latency_samples: 8,
            battery: Some(84),
            flags: STATSF_CHARGING,
            rx_chunk: 32768,
            rx_errors: 7,
        };
        assert_eq!(decode(&psp_side::stats(&stats)), Ok(Incoming::Stats(stats.clone())));
        let unknown = Stats { battery: None, ..stats };
        assert_eq!(decode(&psp_side::stats(&unknown)), Ok(Incoming::Stats(unknown)));

        let reply = HelloReply {
            version: 1,
            usb_speed: SPEED_HIGH,
            model: 2,
            session: 0xABCD,
            app_version: 0x000100,
            max_message: 294_912,
            width: 480,
            height: 272,
            pixel_format: PIXEL_PSP5650,
            audio: true,
            takeover: TAKEOVER_CONNECT,
        };
        assert_eq!(decode(&psp_side::hello_reply(&reply)), Ok(Incoming::HelloReply(reply)));
        let pong = Pong { id: 5, pc_time_ms: 6, psp_time_us: 7 };
        assert_eq!(decode(&psp_side::pong(&pong)), Ok(Incoming::Pong(pong)));
    }

    #[test]
    fn broken_messages_are_refused() {
        let good = psp_side::input(&Input::idle());
        assert_eq!(decode(&good[..7]), Err(DecodeError::Short));
        assert_eq!(decode(&good[..20]), Err(DecodeError::Short));
        let mut bad = good.clone();
        bad[0] ^= 1;
        assert_eq!(decode(&bad), Err(DecodeError::Magic));
        let mut other = good.clone();
        other[2] = 0x7F;
        assert_eq!(decode(&other), Err(DecodeError::Unknown(0x7F)));
        // Bits that are not buttons are dropped.
        let mut noisy = good;
        noisy[HDR_SIZE + 8..HDR_SIZE + 12].copy_from_slice(&0xFFFF_FFFFu32.to_le_bytes());
        let Ok(Incoming::Input(i)) = decode(&noisy) else { panic!() };
        assert_eq!(i.buttons, btn::ALL);
    }

    #[test]
    fn messages_to_the_psp_are_read_back() {
        let s = State {
            state: state::PICTURE,
            flags: state::F_SOUND,
            profile: "Keyboard: arrow keys".into(),
            target: "Lantern Keep — a very long window title that does not fit".into(),
            note: String::new(),
        };
        let Ok(Outgoing::State(back)) = decode_outgoing(&state(&s)) else { panic!() };
        assert_eq!(back.profile, s.profile);
        assert_eq!(back.state, state::PICTURE);
        // Cut to 39 bytes at a character boundary.
        assert!(back.target.len() <= 39 && s.target.starts_with(&back.target));
        assert!(back.target.contains('—'));

        assert_eq!(decode_outgoing(&hello(42)), Ok(Outgoing::Hello { session: 42 }));
        assert_eq!(decode_outgoing(&ping(3, 4)), Ok(Outgoing::Ping { id: 3, pc_time_ms: 4 }));
        assert_eq!(decode_outgoing(&bye(BYE_REFUSED)), Ok(Outgoing::Bye { reason: BYE_REFUSED }));
        let samples: Vec<i16> = (0..882).map(|i| (i * 37 - 16000) as i16).collect();
        assert_eq!(decode_outgoing(&audio(8, &samples)), Ok(Outgoing::Audio { seq: 8, samples }));
    }

    /// The PSP's stereo sound (PSP_AUDIO_FORMAT_STEREO) is 16-bit samples, left then right, as
    /// Windows hands them over (WAVEFORMATEX stereo: front left first): they go as they come,
    /// so a frame read as a little-endian u32 on the PSP has left in its low half.
    #[test]
    fn sound_goes_left_first() {
        let left = 0x1234i16;
        let right = -2i16; // 0xFFFE
        let m = audio(1, &[left, right]);
        let body = &m[HDR_SIZE + AUDIO_HDR_SIZE..HDR_SIZE + AUDIO_HDR_SIZE + 4];
        assert_eq!(body, &[0x34, 0x12, 0xFE, 0xFF]);
        assert_eq!(u32::from_le_bytes(body.try_into().unwrap()) & 0xFFFF, 0x1234);
        assert_eq!(m[HDR_SIZE + 10], 2, "two channels");
    }
}
