//! Turning pictures into FRAME messages. The picture is cut into 510 tiles of 16x16; only the
//! tiles that changed since the last picture sent go (all of them in a key frame), each in the
//! smallest of five forms the PSP decodes (psp/common/pctl_frame.c): one colour, runs, a
//! palette of up to 16 or up to 256 colours, or plain pixels. Pixel art, with its flat areas
//! and few colours, mostly ends up in the first three.

use crate::proto::{self, tile, PIC_H, PIC_W};

const TILE_PX: usize = tile::SIZE * tile::SIZE;
const RAW_BYTES: usize = 4 + TILE_PX * 2;

/// How the tiles of the last frame were sent, for the measurements.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub struct TileCounts {
    pub fill: u32,
    pub rle: u32,
    pub pal4: u32,
    pub pal8: u32,
    pub raw: u32,
}

impl TileCounts {
    pub fn total(&self) -> u32 {
        self.fill + self.rle + self.pal4 + self.pal8 + self.raw
    }
}

pub struct Encoder {
    /// The picture as the PSP has it after the last frame sent.
    last: Vec<u16>,
    have_last: bool,
    frame: u32,
    pub counts: TileCounts,
    tile: [u16; TILE_PX],
    scratch: Vec<u8>,
}

impl Default for Encoder {
    fn default() -> Self {
        Self::new()
    }
}

impl Encoder {
    pub fn new() -> Self {
        Encoder {
            last: vec![0; PIC_W * PIC_H],
            have_last: false,
            frame: 0,
            counts: TileCounts::default(),
            tile: [0; TILE_PX],
            scratch: Vec::with_capacity(RAW_BYTES),
        }
    }

    /// The next frame is a key frame (a new session, or the PSP asked for one).
    pub fn reset(&mut self) {
        self.have_last = false;
    }

    pub fn frame_number(&self) -> u32 {
        self.frame
    }

    /// A FRAME message for `picture` (480x272 RGB565), or None when nothing changed since the
    /// last one sent and no key frame is wanted.
    pub fn encode(&mut self, picture: &[u16], key: bool, input_seq: u32, pc_time_ms: u32) -> Option<Vec<u8>> {
        assert_eq!(picture.len(), PIC_W * PIC_H);
        let key = key || !self.have_last;
        self.counts = TileCounts::default();
        let mut body = Vec::with_capacity(if key { 64 * 1024 } else { 8 * 1024 });
        let mut tiles = 0u16;
        for t in 0..tile::COUNT {
            let (tx, ty) = ((t % tile::X) * tile::SIZE, (t / tile::X) * tile::SIZE);
            let mut changed = key;
            for y in 0..tile::SIZE {
                let row = (ty + y) * PIC_W + tx;
                let src = &picture[row..row + tile::SIZE];
                if !changed && src != &self.last[row..row + tile::SIZE] {
                    changed = true;
                }
                self.tile[y * tile::SIZE..(y + 1) * tile::SIZE].copy_from_slice(src);
            }
            if !changed {
                continue;
            }
            self.put_tile(&mut body, t as u16);
            tiles += 1;
        }
        if tiles == 0 {
            return None;
        }
        self.last.copy_from_slice(picture);
        self.have_last = true;
        self.frame += 1;
        let mut out = proto::begin(proto::msg::FRAME, proto::FRAME_HDR_SIZE + body.len());
        proto::frame_header(&mut out, self.frame, input_seq, pc_time_ms, tiles, key);
        out.extend_from_slice(&body);
        Some(proto::finish(out))
    }

    /// Writes one tile (in self.tile) in its smallest form.
    fn put_tile(&mut self, out: &mut Vec<u8>, index: u16) {
        let px = &self.tile;
        let head = |out: &mut Vec<u8>, kind: u8, extra: u8| {
            out.extend_from_slice(&index.to_le_bytes());
            out.push(kind);
            out.push(extra);
        };
        if px.iter().all(|&p| p == px[0]) {
            head(out, tile::FILL, 0);
            out.extend_from_slice(&px[0].to_le_bytes());
            out.extend_from_slice(&[0, 0]);
            self.counts.fill += 1;
            return;
        }

        // The colours, up to 256 of them, in order of appearance.
        let mut colours: Vec<u16> = Vec::with_capacity(64);
        let mut index_of = [0u8; TILE_PX];
        let mut too_many = false;
        for (i, &p) in px.iter().enumerate() {
            match colours.iter().position(|&c| c == p) {
                Some(k) => index_of[i] = k as u8,
                None if colours.len() < 256 => {
                    index_of[i] = colours.len() as u8;
                    colours.push(p);
                }
                None => {
                    too_many = true;
                    break;
                }
            }
        }

        rle(px, &mut self.scratch);
        let rle_size = 6 + self.scratch.len().div_ceil(2) * 2;
        let pal_size = if too_many {
            usize::MAX
        } else if colours.len() <= 16 {
            4 + colours.len() * 2 + 128
        } else {
            4 + colours.len() * 2 + 256
        };

        if rle_size <= pal_size && rle_size < RAW_BYTES {
            head(out, tile::RLE, 0);
            out.extend_from_slice(&(self.scratch.len() as u16).to_le_bytes());
            out.extend_from_slice(&self.scratch);
            if self.scratch.len() % 2 == 1 {
                out.push(0);
            }
            self.counts.rle += 1;
        } else if pal_size < RAW_BYTES {
            let four = colours.len() <= 16;
            head(out, if four { tile::PAL4 } else { tile::PAL8 }, if four { colours.len() as u8 } else { (colours.len() - 1) as u8 });
            for c in &colours {
                out.extend_from_slice(&c.to_le_bytes());
            }
            if four {
                for pair in index_of.as_chunks::<2>().0 {
                    out.push(pair[0] | (pair[1] << 4));
                }
                self.counts.pal4 += 1;
            } else {
                out.extend_from_slice(&index_of);
                self.counts.pal8 += 1;
            }
        } else {
            head(out, tile::RAW, 0);
            for p in px {
                out.extend_from_slice(&p.to_le_bytes());
            }
            self.counts.raw += 1;
        }
    }
}

/// Runs for 256 pixels: repeats of 2 to 128 of one pixel, or 1 to 128 pixels as they are.
fn rle(px: &[u16; TILE_PX], out: &mut Vec<u8>) {
    out.clear();
    let mut i = 0;
    let n = px.len();
    let repeat = |at: usize| {
        let mut k = 1;
        while at + k < n && px[at + k] == px[at] && k < 128 {
            k += 1;
        }
        k
    };
    while i < n {
        let r = repeat(i);
        if r >= 2 {
            out.push((0x7F + r) as u8);
            out.extend_from_slice(&px[i].to_le_bytes());
            i += r;
            continue;
        }
        // Pixels as they are, until a repeat of 3 or more starts (a repeat of 2 is no cheaper
        // than two more plain pixels).
        let start = i;
        while i < n && i - start < 128 {
            if repeat(i) >= 3 {
                break;
            }
            i += 1;
        }
        if i == start {
            continue;
        }
        out.push((i - start - 1) as u8);
        for p in &px[start..i] {
            out.extend_from_slice(&p.to_le_bytes());
        }
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use crate::psp::apply_frame;

    /// A made-up pixel-art scene at 640x360, as many pixel-art games draw their picture: flat
    /// colours, a few dozen of them, in blocks; `shift` scrolls it to the left.
    pub fn pixel_art(shift: usize) -> Vec<u32> {
        let (w, h) = (640, 360);
        let mut px = vec![0u32; w * h];
        for y in 0..h {
            for x in 0..w {
                let wx = x + shift;
                let sky = 0x3a6ea5 + ((y / 24) as u32) * 0x030303;
                let ground = 200 + ((wx / 37) % 5) * 3;
                let mut c = if y < ground { sky } else if (wx / 8 + y / 8).is_multiple_of(7) { 0x4f8a3c } else { 0x3c6b2e };
                if (y / 6 + wx / 6).is_multiple_of(13) && y > ground + 10 {
                    c = 0x6fb24f;
                }
                // a house and a party
                if (120..200).contains(&wx) && (140..200).contains(&y) {
                    c = if (wx / 4 + y / 4).is_multiple_of(2) { 0x8c5a3c } else { 0x7a4c30 };
                }
                if (300..340).contains(&(wx % 700)) && (260..300).contains(&y) {
                    c = [0xe0b090, 0x2f5fa0, 0x9a3030, 0xd0d040][(y - 260) / 10];
                }
                // a text box with letters
                if (20..620).contains(&x) && (290..350).contains(&y) {
                    c = if (300..340).contains(&y) && (x / 2 % 5 != 0) && ((x / 2 * 7 + y / 2 * 3) % 4 == 0) { 0xffffff } else { 0x1a1f3a };
                }
                px[y * w + x] = c;
            }
        }
        px
    }

    fn picture(seed: u32) -> Vec<u16> {
        (0..PIC_W * PIC_H).map(|i| ((i as u32 / 7).wrapping_mul(seed) >> 3) as u16).collect()
    }

    fn psp_side(frames: &[Vec<u8>]) -> Vec<u16> {
        let mut shown = vec![0u16; PIC_W * PIC_H];
        for f in frames {
            let info = apply_frame(&mut shown, &f[proto::HDR_SIZE..]).expect("the PSP's decoder takes the frame");
            assert!(info.frame > 0);
        }
        shown
    }

    #[test]
    fn the_psp_decoder_rebuilds_every_kind_of_tile() {
        let mut pic = vec![0u16; PIC_W * PIC_H];
        for y in 0..PIC_H {
            for x in 0..PIC_W {
                let t = (y / 16) * 30 + x / 16;
                pic[y * PIC_W + x] = match t % 5 {
                    0 => 0x1234,                                          // one colour
                    1 => if x % 16 < 8 { 0xF800 } else { 0x07E0 },        // runs
                    2 => [0x1111, 0x2222, 0x3333][(x * 7 + y * 3) % 3],   // few colours
                    3 => (((x * 31 + y * 17) % 40) as u16) * 1500,        // many colours
                    _ => ((x * 7919 + y * 104_729) % 65_521) as u16,      // noise
                };
            }
        }
        let mut enc = Encoder::new();
        let f = enc.encode(&pic, false, 1, 2).unwrap();
        let c = enc.counts;
        assert_eq!(c.total(), 510);
        assert!(c.fill > 0 && c.rle > 0 && c.pal4 > 0 && c.pal8 > 0 && c.raw > 0, "{c:?}");
        assert_eq!(psp_side(&[f]), pic);
    }

    #[test]
    fn only_changed_tiles_are_sent_and_the_picture_stays_right() {
        let mut enc = Encoder::new();
        let a = picture(3);
        let first = enc.encode(&a, false, 1, 0).unwrap();
        assert_eq!(first[proto::HDR_SIZE + 19] & proto::FRAMEF_KEY, proto::FRAMEF_KEY);
        assert!(enc.encode(&a, false, 2, 0).is_none(), "nothing changed, nothing sent");

        let mut b = a.clone();
        b[100 * PIC_W + 200] ^= 0xFFFF;
        b[271 * PIC_W + 479] ^= 0xFFFF;
        let second = enc.encode(&b, false, 3, 0).unwrap();
        assert_eq!(enc.counts.total(), 2);
        assert_eq!(second[proto::HDR_SIZE + 19] & proto::FRAMEF_KEY, 0);
        assert_eq!(psp_side(&[first.clone(), second.clone()]), b);

        // A key frame sends everything again.
        enc.reset();
        let third = enc.encode(&b, false, 4, 0).unwrap();
        assert_eq!(enc.counts.total(), 510);
        assert_eq!(psp_side(&[third]), b);
        assert_eq!(enc.frame_number(), 3);
    }

    #[test]
    fn frames_fit_the_psp_and_follow_the_short_packet_rule() {
        let mut enc = Encoder::new();
        let noise: Vec<u16> = (0..PIC_W * PIC_H).map(|i| (i as u32).wrapping_mul(2_654_435_761) as u16).collect();
        let f = enc.encode(&noise, true, 0, 0).unwrap();
        assert!(f.len() <= proto::MAX_MESSAGE, "{} bytes", f.len());
        assert_ne!(f.len() % 64, 0);
        assert_eq!(enc.counts.raw, 510);
    }

    #[test]
    fn runs_cover_every_pattern() {
        let mut out = Vec::new();
        for pattern in 0..6u16 {
            let mut px = [0u16; TILE_PX];
            for (i, p) in px.iter_mut().enumerate() {
                *p = match pattern {
                    0 => 5,
                    1 => i as u16,
                    2 => (i / 3) as u16,
                    3 => (i / 2) as u16,
                    4 => if i % 130 < 129 { 9 } else { i as u16 },
                    _ => [1, 1, 2, 3, 3, 3, 4][i % 7],
                };
            }
            rle(&px, &mut out);
            // Decode them as the PSP does: through a frame with one RLE tile.
            let mut msg = proto::begin(proto::msg::FRAME, 0);
            proto::frame_header(&mut msg, 1, 0, 0, 1, true);
            msg.extend_from_slice(&[0, 0, tile::RLE, 0]);
            msg.extend_from_slice(&(out.len() as u16).to_le_bytes());
            msg.extend_from_slice(&out);
            if out.len() % 2 == 1 {
                msg.push(0);
            }
            let msg = proto::finish(msg);
            let mut shown = vec![0u16; PIC_W * PIC_H];
            apply_frame(&mut shown, &msg[proto::HDR_SIZE..]).unwrap_or_else(|e| panic!("pattern {pattern}: {e}"));
            for y in 0..16 {
                assert_eq!(&shown[y * PIC_W..y * PIC_W + 16], &px[y * 16..y * 16 + 16], "pattern {pattern}");
            }
        }
    }

    #[test]
    fn broken_frames_are_refused_by_the_psp() {
        let mut enc = Encoder::new();
        let f = enc.encode(&picture(5), true, 0, 0).unwrap();
        let payload = &f[proto::HDR_SIZE..];
        let mut shown = vec![0u16; PIC_W * PIC_H];
        assert!(apply_frame(&mut shown, &payload[..payload.len() / 2]).is_err());
        let mut bad = payload.to_vec();
        bad[proto::FRAME_HDR_SIZE] = 0xFF; // tile index 0x..FF
        bad[proto::FRAME_HDR_SIZE + 1] = 0xFF;
        assert_eq!(apply_frame(&mut shown, &bad), Err(-3));
        let mut wrong = payload.to_vec();
        wrong[12] = 0; // width
        assert_eq!(apply_frame(&mut shown, &wrong), Err(-2));
    }

    /// Prints what the frame formats cost on pixel art (cargo test -- --nocapture measure).
    #[test]
    fn measure_pixel_art() {
        use crate::scale::{Filter, Scaler};
        use std::time::Instant;
        let mut scaler = Scaler::default();
        let mut enc = Encoder::new();
        let mut out = vec![0u16; PIC_W * PIC_H];
        let mut sizes = Vec::new();
        for filter in [Filter::Area, Filter::Nearest] {
            let src = pixel_art(0);
            // the game's window at 1920x1080 (x3)
            let big: Vec<u32> = (0..1920 * 1080).map(|i| src[(i / 1920 / 3) * 640 + (i % 1920) / 3]).collect();
            let t = Instant::now();
            scaler.scale(&big, 1920, 1080, 1920, filter, true, &mut out);
            let scale_ms = t.elapsed().as_secs_f64() * 1000.0;
            enc.reset();
            let t = Instant::now();
            let key = enc.encode(&out, true, 0, 0).unwrap().len();
            let enc_ms = t.elapsed().as_secs_f64() * 1000.0;
            let key_counts = enc.counts;
            // scrolled by one game pixel
            let src2 = pixel_art(1);
            let big2: Vec<u32> = (0..1920 * 1080).map(|i| src2[(i / 1920 / 3) * 640 + (i % 1920) / 3]).collect();
            scaler.scale(&big2, 1920, 1080, 1920, filter, true, &mut out);
            let scroll = enc.encode(&out, false, 0, 0).map(|f| f.len()).unwrap_or(0);
            sizes.push((filter, key, scroll));
            println!(
                "measure {filter:?}: scale 1920x1080 {scale_ms:.1} ms, encode {enc_ms:.1} ms, key frame {key} bytes {key_counts:?}, one-pixel scroll {scroll} bytes {:?}, raw would be {}",
                enc.counts,
                510 * RAW_BYTES + 32
            );
        }
        // Pixel art must come out far smaller than plain pixels.
        assert!(sizes.iter().all(|&(_, key, _)| key < 510 * RAW_BYTES / 3), "{sizes:?}");
    }
}
