//! Fitting the game's picture to the PSP's 480x272 screen, in the PSP's 16-bit colours.
//!
//! A picture of about the screen's shape (16:9 is 0.7 % wider than the PSP's 30:17) fills the
//! whole screen; any other shape keeps its proportions, with black bars. Two filters:
//!
//! * `Area` (the default): each PSP pixel is the average of exactly the part of the game's
//!   picture it covers. For pixel art this is the sharpest faithful choice: every game pixel
//!   counts in proportion, thin lines and lettering never vanish, flat areas stay exactly
//!   their colour, and only where a game pixel straddles two PSP pixels is the edge blended.
//!   It does not shimmer when the picture scrolls. A pixel-art game drawn at 640x360 and shown
//!   at 3x in 1920x1080 comes out at 1.33 game pixels per PSP pixel.
//! * `Nearest`: each PSP pixel takes the one game pixel at its centre. Hard edges everywhere,
//!   but at 1.33 game pixels per PSP pixel every fourth column and row of the game is dropped,
//!   so thin strokes come and go as the picture moves. Offered for games whose picture is a
//!   whole multiple of the PSP's.
//! * `Downscaling` (Raven Suite Pro): `Area`, then the small picture is sharpened where
//!   it has strong edges (see `sharpen`). A game drawn at 1920x1080 or 1280x720 is made four or
//!   nearly three times smaller, and its lettering, strokes of two or three pixels, comes out
//!   as faint grey smears: each stroke covers part of a PSP pixel and is averaged with the
//!   background around it. Sharpening gives those strokes back much of their contrast. Only
//!   where the picture changes strongly (lettering, outlines, the edges of text boxes): flat
//!   colours stay exactly as they are, and soft gradients and fine, faint texture (most of a
//!   3D scene) are left alone, so the picture does not turn grainy.

use crate::proto::{PIC_H, PIC_W};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub enum Filter {
    #[default]
    Area,
    Nearest,
    /// Downscaling: `Area`, then sharpened (a Raven Suite Pro feature: the engine uses it only
    /// while Pro unlocks it, and `Area` otherwise).
    Downscaling,
}

// Profiles keep the filter by name. One this version does not know (from a newer version) is
// read as `Area`, so the profile, and the settings file around it, still loads.
impl<'de> serde::Deserialize<'de> for Filter {
    fn deserialize<D: serde::Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
        let v = serde_json::Value::deserialize(d)?;
        Ok(match v.as_str() {
            Some("nearest") => Filter::Nearest,
            Some("downscaling") => Filter::Downscaling,
            _ => Filter::Area,
        })
    }
}

/// Where the picture goes on the PSP's screen: x, y, width, height.
pub fn placement(w: usize, h: usize) -> (usize, usize, usize, usize) {
    if w == 0 || h == 0 {
        return (0, 0, PIC_W, PIC_H);
    }
    let a = w as f64 / h as f64;
    let screen = PIC_W as f64 / PIC_H as f64;
    if (a / screen - 1.0).abs() <= 0.03 {
        (0, 0, PIC_W, PIC_H)
    } else if a > screen {
        let dh = ((PIC_W as f64 / a).round() as usize).clamp(1, PIC_H);
        (0, (PIC_H - dh) / 2, PIC_W, dh)
    } else {
        let dw = ((PIC_H as f64 * a).round() as usize).clamp(1, PIC_W);
        ((PIC_W - dw) / 2, 0, dw, PIC_H)
    }
}

const ONE: u32 = 1 << 12;

/// For each PSP pixel along one axis: the game pixels it covers and how much of each.
fn taps(src: usize, dst: usize, filter: Filter) -> Vec<Vec<(u32, u32)>> {
    let s = src as f64 / dst as f64;
    (0..dst)
        .map(|o| {
            if filter == Filter::Nearest {
                let at = (((o as f64 + 0.5) * s) as usize).min(src - 1);
                return vec![(at as u32, ONE)];
            }
            let (x0, x1) = (o as f64 * s, ((o + 1) as f64 * s).min(src as f64));
            let mut list: Vec<(u32, u32)> = Vec::new();
            let mut sx = x0.floor() as usize;
            while (sx as f64) < x1 && sx < src {
                let overlap = (x1.min(sx as f64 + 1.0) - x0.max(sx as f64)).max(0.0);
                let wgt = (overlap / (x1 - x0) * ONE as f64).round() as u32;
                if wgt > 0 {
                    list.push((sx as u32, wgt));
                }
                sx += 1;
            }
            // The weights add up to exactly ONE, so flat colours stay exact.
            let sum: u32 = list.iter().map(|t| t.1).sum();
            if sum != ONE {
                if let Some(big) = list.iter_mut().max_by_key(|t| t.1) {
                    big.1 = (big.1 as i64 + ONE as i64 - sum as i64) as u32;
                }
            }
            list
        })
        .collect()
}

/// The PSP's 16-bit colour from 8-bit channels, rounded. The PSP's 5650 layout (GU_PSM_5650 and
/// the screen's 16-bit mode) keeps red in the low five bits, green in the middle six and blue
/// in the high five: the reverse of the usual RGB565. The PC packs it, so the PSP copies the
/// picture to its screen as it comes.
pub fn psp_colour(r: u32, g: u32, b: u32) -> u16 {
    (((b * 31 + 127) / 255) << 11 | ((g * 63 + 127) / 255) << 5 | ((r * 31 + 127) / 255)) as u16
}

/// 8-bit channels (red, green, blue) back from the PSP's 16-bit colour.
pub fn rgb_of(p: u16) -> (u8, u8, u8) {
    let five = |v: u16| ((v as u32 * 527 + 23) >> 6) as u8;
    let six = |v: u16| ((v as u32 * 259 + 33) >> 6) as u8;
    (five(p & 31), six((p >> 5) & 63), five(p >> 11))
}

/// Keeps the taps between pictures of the same size.
#[derive(Default)]
pub struct Scaler {
    key: (usize, usize, Filter, bool),
    xs: Vec<Vec<(u32, u32)>>,
    ys: Vec<Vec<(u32, u32)>>,
    place: (usize, usize, usize, usize),
    acc: Vec<u32>,
    /// `Downscaling`: the area filter's result, before it is sharpened (8-bit channels, unrounded).
    work: Vec<f32>,
}

impl Scaler {
    /// Scales a `w` x `h` picture (`src`: 0x00RRGGBB per pixel, `stride` pixels a row, as
    /// Windows' BGRA bytes read as little-endian u32) into `out` (480x272, the PSP's 16-bit colours: see `psp_colour`). With
    /// `fill` false the picture always keeps its proportions exactly.
    #[allow(clippy::too_many_arguments)] // the picture and its layout, how to scale it, where to put it
    pub fn scale(&mut self, src: &[u32], w: usize, h: usize, stride: usize, filter: Filter, fill: bool, out: &mut [u16]) {
        assert!(out.len() >= PIC_W * PIC_H);
        if w == 0 || h == 0 || src.len() < (h - 1) * stride + w {
            out[..PIC_W * PIC_H].fill(0);
            return;
        }
        if self.key != (w, h, filter, fill) {
            self.key = (w, h, filter, fill);
            self.place = if fill {
                placement(w, h)
            } else {
                let (x, y, pw, ph) = placement(w, h);
                if (pw, ph) == (PIC_W, PIC_H) && w * PIC_H != h * PIC_W {
                    // exact proportions: bars of a pixel or two
                    let a = w as f64 / h as f64;
                    if a > PIC_W as f64 / PIC_H as f64 {
                        let dh = (PIC_W as f64 / a).round() as usize;
                        (0, (PIC_H - dh) / 2, PIC_W, dh)
                    } else {
                        let dw = (PIC_H as f64 * a).round() as usize;
                        ((PIC_W - dw) / 2, 0, dw, PIC_H)
                    }
                } else {
                    (x, y, pw, ph)
                }
            };
            let (_, _, pw, ph) = self.place;
            self.xs = taps(w, pw, filter);
            self.ys = taps(h, ph, filter);
            self.acc = vec![0; pw * 3];
            self.work = if filter == Filter::Downscaling { vec![0.0; pw * ph * 3] } else { Vec::new() };
        }
        let (px, py, pw, ph) = self.place;
        out[..PIC_W * PIC_H].fill(0);
        for (oy, row_taps) in self.ys.iter().enumerate() {
            self.acc.fill(0);
            for &(sy, wy) in row_taps {
                let row = &src[sy as usize * stride..sy as usize * stride + w];
                for (ox, col_taps) in self.xs.iter().enumerate() {
                    let (mut r, mut g, mut b) = (0u32, 0u32, 0u32);
                    for &(sx, wx) in col_taps {
                        let p = row[sx as usize];
                        r += ((p >> 16) & 0xFF) * wx;
                        g += ((p >> 8) & 0xFF) * wx;
                        b += (p & 0xFF) * wx;
                    }
                    // 8 + 12 + 12 bits at most: fits.
                    let a = &mut self.acc[ox * 3..ox * 3 + 3];
                    a[0] += (r >> 4) * wy;
                    a[1] += (g >> 4) * wy;
                    a[2] += (b >> 4) * wy;
                }
            }
            if filter == Filter::Downscaling {
                let line = &mut self.work[oy * pw * 3..(oy + 1) * pw * 3];
                for (w, &a) in line.iter_mut().zip(&self.acc) {
                    *w = a as f32 * (1.0 / (1u32 << 20) as f32);
                }
                continue;
            }
            let line = &mut out[(py + oy) * PIC_W + px..(py + oy) * PIC_W + px + pw];
            for (ox, o) in line.iter_mut().enumerate() {
                let a = &self.acc[ox * 3..ox * 3 + 3];
                let round = 1 << 19;
                *o = psp_colour((a[0] + round) >> 20, (a[1] + round) >> 20, (a[2] + round) >> 20);
            }
        }
        if filter == Filter::Downscaling {
            sharpen(&self.work, pw, ph, &Sharpness::TEXT, |x, y, r, g, b| out[(py + y) * PIC_W + px + x] = psp_colour(r, g, b));
        }
    }
}

/// How `sharpen` sharpens.
#[derive(Debug, Clone, Copy)]
pub struct Sharpness {
    /// How much of a pixel's difference from its four neighbours' average is added to it.
    pub amount: f32,
    /// Where the picture's local contrast (the biggest change of a channel among a pixel and its
    /// four neighbours, 0..255) is below `soft`, nothing is sharpened; above `strong`, fully;
    /// in between, in proportion.
    pub soft: f32,
    pub strong: f32,
    /// How far past its neighbourhood (the pixel and its four neighbours) a channel may go, as
    /// a part of that neighbourhood's range: 0 keeps it within, so no halo at all.
    pub overshoot: f32,
}

impl Sharpness {
    /// Downscaling's setting, chosen on lettering made three and four times smaller (the tests'
    /// `downscaling_brings_lettering_back` measures it).
    pub const TEXT: Sharpness = Sharpness { amount: 1.0, soft: 12.0, strong: 48.0, overshoot: 0.25 };
}

/// Sharpens a `w` x `h` picture (`src`: red, green and blue per pixel, 0..255, unrounded) and
/// hands each pixel, rounded to 8 bits, to `put(x, y, r, g, b)`.
///
/// An unsharp mask on the pixel and its four neighbours (each pixel moves away from their
/// average by `amount` times its difference from it), weighted by the neighbourhood's
/// contrast, and held to a little past the neighbourhood's own range. The same weight is used
/// for the three channels, so colours do not fringe. Pixels at the picture's edges count as
/// their own neighbours beyond it, so the black bars never darken the picture's border.
pub fn sharpen(src: &[f32], w: usize, h: usize, c: &Sharpness, mut put: impl FnMut(usize, usize, u32, u32, u32)) {
    assert!(src.len() >= w * h * 3);
    let gate = 1.0 / (c.strong - c.soft).max(1e-3);
    for y in 0..h {
        let row = &src[y * w * 3..(y + 1) * w * 3];
        let up = &src[y.saturating_sub(1) * w * 3..][..w * 3];
        let down = &src[(y + 1).min(h - 1) * w * 3..][..w * 3];
        for x in 0..w {
            let (l, r) = (x.saturating_sub(1) * 3, (x + 1).min(w - 1) * 3);
            let i = x * 3;
            let mut out = [0.0f32; 3];
            let mut range = [0.0f32; 3];
            let mut low = [0.0f32; 3];
            let mut widest = 0.0f32;
            for ch in 0..3 {
                let (e, n, s, wv, ev) = (row[i + ch], up[i + ch], down[i + ch], row[l + ch], row[r + ch]);
                let mn = e.min(n).min(s).min(wv).min(ev);
                let mx = e.max(n).max(s).max(wv).max(ev);
                low[ch] = mn;
                range[ch] = mx - mn;
                widest = widest.max(mx - mn);
                out[ch] = e - (n + s + wv + ev) * 0.25; // the difference from the neighbours' average
            }
            let k = c.amount * ((widest - c.soft) * gate).clamp(0.0, 1.0);
            let mut v = [0u32; 3];
            for ch in 0..3 {
                let e = row[i + ch];
                let lo = (low[ch] - c.overshoot * range[ch]).max(0.0);
                let hi = (low[ch] + range[ch] * (1.0 + c.overshoot)).min(255.0);
                v[ch] = ((e + k * out[ch]).max(lo).min(hi) + 0.5) as u32;
            }
            put(x, y, v[0], v[1], v[2]);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn at(out: &[u16], x: usize, y: usize) -> u16 {
        out[y * PIC_W + x]
    }

    /// The PSP's own definition of its 16-bit colours: red in bits 0-4, green in 5-10, blue in
    /// 11-15 (GU_PSM_5650; PPSSPP's RGB565ToRGBA8888 reads it the same way). A picture packed
    /// the other way round shows orange as blue on the PSP.
    #[test]
    fn colours_leave_in_the_psps_own_layout() {
        assert_eq!(psp_colour(255, 0, 0), 0x001F);
        assert_eq!(psp_colour(0, 255, 0), 0x07E0);
        assert_eq!(psp_colour(0, 0, 255), 0xF800);
        assert_eq!(psp_colour(255, 255, 255), 0xFFFF);
        assert_eq!(psp_colour(0, 0, 0), 0x0000);
        // From Windows' pixels (BGRA bytes, 0x00RRGGBB as u32) through the scaler, both filters.
        let mut s = Scaler::default();
        let mut out = vec![0u16; PIC_W * PIC_H];
        for filter in [Filter::Area, Filter::Nearest] {
            for (src, wire) in [(0x00FF_0000u32, 0x001Fu16), (0x0000_FF00, 0x07E0), (0x0000_00FF, 0xF800)] {
                s.scale(&vec![src; 640 * 360], 640, 360, 640, filter, true, &mut out);
                assert!(out.iter().all(|&p| p == wire), "{src:06x} gave {:04x}, not {wire:04x}", out[0]);
            }
        }
        // An orange stays orange: much red, little blue.
        let orange = psp_colour(0xF0, 0x8A, 0x24);
        assert_eq!((orange & 31, orange >> 11), (29, 4));
        // And back again, within what 5 and 6 bits can hold.
        for (r, g, b) in [(0xF4, 0x72, 0xB6), (0x38, 0xBD, 0xF8), (0xF0, 0x8A, 0x24), (0, 0, 0), (255, 255, 255)] {
            let (r2, g2, b2) = rgb_of(psp_colour(r, g, b));
            assert!(r.abs_diff(r2 as u32) <= 4 && g.abs_diff(g2 as u32) <= 2 && b.abs_diff(b2 as u32) <= 4, "{r},{g},{b} -> {r2},{g2},{b2}");
        }
    }

    #[test]
    fn sixteen_nine_fills_the_screen_and_other_shapes_get_bars() {
        assert_eq!(placement(1920, 1080), (0, 0, 480, 272));
        assert_eq!(placement(640, 360), (0, 0, 480, 272));
        assert_eq!(placement(480, 272), (0, 0, 480, 272));
        // An RPG Maker MV game's 816x624 window (4:3-ish): bars at the sides.
        assert_eq!(placement(816, 624), (62, 0, 356, 272));
        // 16:10 and ultra-wide: bars.
        assert_eq!(placement(1920, 1200), (22, 0, 435, 272));
        assert_eq!(placement(2560, 1080), (0, 34, 480, 203));
    }

    #[test]
    fn flat_colours_stay_exact_and_bars_are_black() {
        let mut s = Scaler::default();
        let mut out = vec![1u16; PIC_W * PIC_H];
        let src = vec![0x00F4_72B6u32; 816 * 624];
        s.scale(&src, 816, 624, 816, Filter::Area, true, &mut out);
        let pink = psp_colour(0xF4, 0x72, 0xB6);
        assert_eq!(at(&out, 240, 136), pink);
        assert_eq!(at(&out, 62, 0), pink);
        assert_eq!(at(&out, 417, 271), pink);
        assert_eq!(at(&out, 61, 100), 0);
        assert_eq!(at(&out, 418, 100), 0);
    }

    #[test]
    fn area_averages_exactly_what_each_pixel_covers() {
        // 960x544 black and white columns, two of each: 2:1 gives grey everywhere.
        let src: Vec<u32> = (0..960 * 544).map(|i| if (i % 960) % 2 == 0 { 0xFFFFFF } else { 0 }).collect();
        let mut s = Scaler::default();
        let mut out = vec![0u16; PIC_W * PIC_H];
        s.scale(&src, 960, 544, 960, Filter::Area, true, &mut out);
        let grey = psp_colour(128, 128, 128);
        assert!(out.iter().all(|&p| p == grey || p == psp_colour(127, 127, 127)), "{:04x}", out[0]);
        // Nearest takes one of the two.
        s.scale(&src, 960, 544, 960, Filter::Nearest, true, &mut out);
        assert!(out.iter().all(|&p| p == 0xFFFF || p == 0));
    }

    #[test]
    fn pixel_art_keeps_its_flat_areas_and_every_stroke() {
        // 640x360 art drawn at 3x: a one-pixel white line on black at art column 100.
        let art: Vec<u32> = (0..640 * 360).map(|i| if i % 640 == 100 { 0xFFFFFF } else { 0x000000 }).collect();
        let big: Vec<u32> = (0..1920 * 1080).map(|i| art[(i / 1920 / 3) * 640 + (i % 1920) / 3]).collect();
        let mut s = Scaler::default();
        let mut out = vec![0u16; PIC_W * PIC_H];
        s.scale(&big, 1920, 1080, 1920, Filter::Area, true, &mut out);
        // The line lands on PSP column 75 (100 * 0.75) and is still there, brightly.
        let brightest = (70..80).map(|x| at(&out, x, 136) & 31).max().unwrap();
        assert!(brightest >= 20, "{brightest}");
        // Far from it, black stays black.
        assert_eq!(at(&out, 300, 136), 0);
        // Every row of the picture shows it (the fill stretches by under 1 %).
        assert!((0..272).all(|y| (70..80).any(|x| at(&out, x, y) != 0)));
    }

    #[test]
    fn rows_with_a_stride_and_small_pictures_work() {
        // A 300x170 picture in rows of 320 pixels: scaled up.
        let mut src = vec![0xFF0000u32; 320 * 170];
        for y in 0..170 {
            for x in 300..320 {
                src[y * 320 + x] = 0x00FF00; // past the row's end: never read
            }
        }
        let mut s = Scaler::default();
        let mut out = vec![0u16; PIC_W * PIC_H];
        s.scale(&src, 300, 170, 320, Filter::Area, true, &mut out);
        assert!(out.iter().all(|&p| p == 0x001F)); // red, in the PSP's layout
        // Nothing at all: black.
        s.scale(&[], 0, 0, 0, Filter::Area, true, &mut out);
        assert!(out.iter().all(|&p| p == 0));
        s.scale(&[], 0, 0, 0, Filter::Downscaling, true, &mut out);
        assert!(out.iter().all(|&p| p == 0));
    }

    #[test]
    fn filters_are_kept_by_name_and_unknown_ones_read_as_area() {
        let read = |json: &str| serde_json::from_str::<Filter>(json).unwrap();
        assert_eq!(read("\"area\""), Filter::Area);
        assert_eq!(read("\"nearest\""), Filter::Nearest);
        assert_eq!(read("\"downscaling\""), Filter::Downscaling);
        assert_eq!(read("\"lanczos\""), Filter::Area, "a newer version's filter");
        assert_eq!(read("7"), Filter::Area);
        assert_eq!(serde_json::to_string(&Filter::Downscaling).unwrap(), "\"downscaling\"");
    }

    // ---- Downscaling ---------------------------------------------------------------------------

    /// A 5x7 font, enough letters for a few words: each row's five bits, the leftmost highest.
    fn glyph(c: char) -> [u8; 7] {
        match c {
            'A' => [0x0E, 0x11, 0x11, 0x1F, 0x11, 0x11, 0x11],
            'B' => [0x1E, 0x11, 0x11, 0x1E, 0x11, 0x11, 0x1E],
            'C' => [0x0E, 0x11, 0x10, 0x10, 0x10, 0x11, 0x0E],
            'D' => [0x1E, 0x11, 0x11, 0x11, 0x11, 0x11, 0x1E],
            'E' => [0x1F, 0x10, 0x10, 0x1E, 0x10, 0x10, 0x1F],
            'H' => [0x11, 0x11, 0x11, 0x1F, 0x11, 0x11, 0x11],
            'M' => [0x11, 0x1B, 0x15, 0x15, 0x11, 0x11, 0x11],
            'N' => [0x11, 0x19, 0x15, 0x13, 0x11, 0x11, 0x11],
            'O' => [0x0E, 0x11, 0x11, 0x11, 0x11, 0x11, 0x0E],
            'R' => [0x1E, 0x11, 0x11, 0x1E, 0x14, 0x12, 0x11],
            'S' => [0x0F, 0x10, 0x10, 0x0E, 0x01, 0x01, 0x1E],
            'T' => [0x1F, 0x04, 0x04, 0x04, 0x04, 0x04, 0x04],
            'W' => [0x11, 0x11, 0x11, 0x15, 0x15, 0x15, 0x0A],
            _ => [0; 7],
        }
    }

    /// A game's dialogue boxes: a picture `w` x `h` with a soft gradient behind two boxes, one
    /// dark with light lettering and one light with dark lettering, the font's dots `unit`
    /// pixels big. Gives the picture and the two boxes (x, y, width, height, in its pixels).
    /// A box: x, y, width, height.
    type Rect = (usize, usize, usize, usize);

    fn dialogue(w: usize, h: usize, unit: usize) -> (Vec<u32>, [Rect; 2]) {
        let mut px: Vec<u32> = (0..w * h)
            .map(|i| {
                let (x, y) = (i % w, i / w);
                let r = 40 + (x * 60 / w) as u32;
                let g = 70 + (y * 50 / h) as u32;
                (r << 16) | (g << 8) | 90
            })
            .collect();
        let lines = ["THE BROWN BOAT", "MOTHER SANDS", "DREAM AT WATCH"];
        let boxes = [(w / 20 + 1, h / 2, w * 9 / 20, h * 2 / 5), (w / 2 + 3, h / 2, w * 9 / 20, h * 2 / 5)];
        for (n, &(bx, by, bw, bh)) in boxes.iter().enumerate() {
            let (paper, ink) = if n == 0 { (0x10_18_48, 0xF0_F0_F0) } else { (0xE8_DC_C0, 0x30_20_10) };
            for y in by..by + bh {
                px[y * w + bx..y * w + bx + bw].fill(paper);
            }
            for (li, line) in lines.iter().enumerate() {
                for (ci, ch) in line.chars().enumerate() {
                    let g = glyph(ch);
                    // Odd offsets, so the strokes fall at every place within the PSP's pixels.
                    let (gx, gy) = (bx + unit * 3 + 1 + ci * unit * 6 + n, by + unit * 3 + li * unit * 10 + 2);
                    for (row, bits) in g.iter().enumerate() {
                        for col in 0..5 {
                            if bits & (0x10 >> col) != 0 {
                                for dy in 0..unit {
                                    let y = gy + row * unit + dy;
                                    let x = gx + col * unit;
                                    px[y * w + x..y * w + x + unit].fill(ink);
                                }
                            }
                        }
                    }
                }
            }
        }
        (px, boxes)
    }

    fn luma(p: u16) -> f64 {
        let (r, g, b) = rgb_of(p);
        0.299 * r as f64 + 0.587 * g as f64 + 0.114 * b as f64
    }

    /// The lettering's contrast in a box on the PSP: the spread of brightness (standard
    /// deviation) and the average step between neighbouring pixels.
    fn contrast(out: &[u16], (x0, y0, x1, y1): (usize, usize, usize, usize)) -> (f64, f64) {
        let mut v = Vec::new();
        let mut steps = 0.0;
        for y in y0..y1 {
            for x in x0..x1 {
                let l = luma(out[y * PIC_W + x]);
                v.push(l);
                steps += (l - luma(out[y * PIC_W + x + 1])).abs() + (l - luma(out[(y + 1) * PIC_W + x])).abs();
            }
        }
        let n = v.len() as f64;
        let mean = v.iter().sum::<f64>() / n;
        let sd = (v.iter().map(|l| (l - mean) * (l - mean)).sum::<f64>() / n).sqrt();
        (sd, steps / n)
    }

    /// Where a box of the game's picture is on the PSP, a little inside it.
    fn on_psp(b: (usize, usize, usize, usize), w: usize, h: usize) -> (usize, usize, usize, usize) {
        let (sx, sy) = (PIC_W as f64 / w as f64, PIC_H as f64 / h as f64);
        let (x, y, bw, bh) = b;
        ((x as f64 * sx) as usize + 2, (y as f64 * sy) as usize + 2, ((x + bw) as f64 * sx) as usize - 2, ((y + bh) as f64 * sy) as usize - 2)
    }

    fn measure(w: usize, h: usize, unit: usize, filter: Filter) -> [(f64, f64); 2] {
        let (px, boxes) = dialogue(w, h, unit);
        let mut s = Scaler::default();
        let mut out = vec![0u16; PIC_W * PIC_H];
        s.scale(&px, w, h, w, filter, true, &mut out);
        boxes.map(|b| contrast(&out, on_psp(b, w, h)))
    }

    /// The point of Downscaling: lettering of 1920x1080 (dots of 3 pixels) and 1280x720 (2
    /// pixels) comes out with clearly more contrast than with the area filter alone, in both
    /// light-on-dark and dark-on-light boxes.
    #[test]
    fn downscaling_brings_lettering_back() {
        for (w, h, unit) in [(1920, 1080, 3), (1280, 720, 2)] {
            let area = measure(w, h, unit, Filter::Area);
            let sharp = measure(w, h, unit, Filter::Downscaling);
            for (i, which) in ["light on dark", "dark on light"].iter().enumerate() {
                println!(
                    "measure {w}x{h} {which}: spread {:.1} -> {:.1} ({:+.0} %), steps {:.1} -> {:.1} ({:+.0} %)",
                    area[i].0,
                    sharp[i].0,
                    (sharp[i].0 / area[i].0 - 1.0) * 100.0,
                    area[i].1,
                    sharp[i].1,
                    (sharp[i].1 / area[i].1 - 1.0) * 100.0
                );
                assert!(sharp[i].0 > area[i].0 * 1.15, "{w}x{h} {which}: spread {:?} vs {:?}", sharp[i], area[i]);
                assert!(sharp[i].1 > area[i].1 * 1.25, "{w}x{h} {which}: steps {:?} vs {:?}", sharp[i], area[i]);
            }
        }
    }

    /// How `Sharpness::TEXT` was chosen: lettering's contrast for a few settings, and halos
    /// (how much the flat paper next to dark lettering is lightened, at most). Run with
    /// `cargo test --lib downscaling_settings -- --ignored --nocapture`.
    #[test]
    #[ignore]
    fn downscaling_settings() {
        let (w, h, unit) = (1920, 1080, 3);
        let (px, boxes) = dialogue(w, h, unit);
        let mut s = Scaler::default();
        let mut area = vec![0u16; PIC_W * PIC_H];
        s.scale(&px, w, h, w, Filter::Area, true, &mut area);
        let base = boxes.map(|b| contrast(&area, on_psp(b, w, h)));
        // The area filter's result, unrounded, to sharpen with each setting.
        let (x0, y0, pw, ph) = placement(w, h);
        assert_eq!((x0, y0), (0, 0));
        s.scale(&px, w, h, w, Filter::Downscaling, true, &mut area);
        let work = s.work.clone();
        for (amount, overshoot, soft) in [(0.5, 0.0, 12.0), (1.0, 0.0, 12.0), (1.0, 0.25, 12.0), (1.0, 0.5, 12.0), (1.5, 0.25, 12.0), (2.0, 0.5, 12.0), (1.0, 0.25, 0.0)] {
            let c = Sharpness { amount, soft, strong: soft + 36.0, overshoot };
            let mut out = vec![0u16; PIC_W * PIC_H];
            sharpen(&work, pw, ph, &c, |x, y, r, g, b| out[y * PIC_W + x] = psp_colour(r, g, b));
            let got = boxes.map(|b| contrast(&out, on_psp(b, w, h)));
            // The light paper's brightest pixel near the lettering, against the paper itself.
            let paper = luma(psp_colour(0xE8, 0xDC, 0xC0));
            let (bx, by, bx1, by1) = on_psp(boxes[1], w, h);
            let halo = (by..by1).flat_map(|y| (bx..bx1).map(move |x| (x, y))).map(|(x, y)| luma(out[y * PIC_W + x]) - paper).fold(0.0, f64::max);
            println!(
                "amount {amount} overshoot {overshoot} soft {soft}: spread {:+.0} % / {:+.0} %, steps {:+.0} % / {:+.0} %, halo {halo:.1}",
                (got[0].0 / base[0].0 - 1.0) * 100.0,
                (got[1].0 / base[1].0 - 1.0) * 100.0,
                (got[0].1 / base[0].1 - 1.0) * 100.0,
                (got[1].1 / base[1].1 - 1.0) * 100.0
            );
        }
    }

    #[test]
    fn downscaling_keeps_flat_colours_and_bars_exact() {
        let mut s = Scaler::default();
        let (mut area, mut sharp) = (vec![1u16; PIC_W * PIC_H], vec![1u16; PIC_W * PIC_H]);
        let src = vec![0x00F4_72B6u32; 816 * 624];
        s.scale(&src, 816, 624, 816, Filter::Area, true, &mut area);
        s.scale(&src, 816, 624, 816, Filter::Downscaling, true, &mut sharp);
        assert_eq!(area, sharp);
        // The flat parts of the dialogue boxes, too: far from the lettering nothing changes.
        let (px, _) = dialogue(1920, 1080, 3);
        s.scale(&px, 1920, 1080, 1920, Filter::Area, true, &mut area);
        s.scale(&px, 1920, 1080, 1920, Filter::Downscaling, true, &mut sharp);
        // Inside the dark box (PSP x 24..240, y 136..245), right of and below the lettering
        // (which ends near x 90 and y 160), away from the box's edges.
        for y in 170..235 {
            for x in 120..220 {
                assert_eq!(area[y * PIC_W + x], sharp[y * PIC_W + x], "at {x},{y}");
            }
        }
    }

    /// A soft gradient with faint noise (a 3D scene's sky, a texture) is left as the area
    /// filter makes it: only strong edges are sharpened.
    #[test]
    fn downscaling_leaves_soft_pictures_alone() {
        let mut seed = 1u32;
        let px: Vec<u32> = (0..1920 * 1080)
            .map(|i| {
                seed = seed.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
                let n = seed >> 29; // 0..7
                let (x, y) = (i % 1920, i / 1920);
                let r = 60 + (x * 120 / 1920) as u32 + n;
                let g = 90 + (y * 100 / 1080) as u32 + n;
                (r << 16) | (g << 8) | (150 + n)
            })
            .collect();
        let mut s = Scaler::default();
        let (mut area, mut sharp) = (vec![0u16; PIC_W * PIC_H], vec![0u16; PIC_W * PIC_H]);
        s.scale(&px, 1920, 1080, 1920, Filter::Area, true, &mut area);
        s.scale(&px, 1920, 1080, 1920, Filter::Downscaling, true, &mut sharp);
        let differ = area.iter().zip(&sharp).filter(|(a, c)| a != c).count();
        assert_eq!(differ, 0, "{differ} pixels changed");
    }

    /// No pixel goes further past its neighbourhood (itself and its four neighbours) than
    /// `overshoot` of that neighbourhood's range, nor outside 0..255; pixels at the picture's
    /// edges are fine too.
    #[test]
    fn sharpening_stays_near_each_neighbourhood() {
        let (w, h) = (61, 37);
        let mut seed = 7u32;
        let src: Vec<f32> = (0..w * h * 3)
            .map(|_| {
                seed = seed.wrapping_mul(1_103_515_245).wrapping_add(12345);
                // Mostly black and white, some greys: lettering's worst case.
                match seed >> 30 {
                    0 => 0.0,
                    1 => 255.0,
                    _ => ((seed >> 8) % 256) as f32,
                }
            })
            .collect();
        let c = Sharpness::TEXT;
        let mut seen = 0;
        sharpen(&src, w, h, &c, |x, y, r, g, b| {
            seen += 1;
            let at = |xx: usize, yy: usize, ch: usize| src[(yy * w + xx) * 3 + ch];
            for (ch, v) in [r, g, b].into_iter().enumerate() {
                let near = [at(x, y, ch), at(x.saturating_sub(1), y, ch), at((x + 1).min(w - 1), y, ch), at(x, y.saturating_sub(1), ch), at(x, (y + 1).min(h - 1), ch)];
                let mn = near.iter().cloned().fold(f32::MAX, f32::min);
                let mx = near.iter().cloned().fold(f32::MIN, f32::max);
                let slack = c.overshoot * (mx - mn) + 0.5;
                assert!(v <= 255, "{v}");
                assert!(v as f32 >= mn - slack && v as f32 <= mx + slack, "at {x},{y}: {v} outside {mn}..{mx}");
            }
        });
        assert_eq!(seen, w * h);
        // One pixel, and one row: nothing to compare with, so nothing changes.
        sharpen(&[10.0, 20.0, 30.0], 1, 1, &c, |_, _, r, g, b| assert_eq!((r, g, b), (10, 20, 30)));
    }

    /// Downscaling costs about a millisecond more than the area filter alone, on a 1920x1080
    /// picture. Measured in the test build (optimised, see Cargo.toml). The limit is relative to
    /// the area filter on the same machine: GitHub's build machines are about three times slower
    /// than a desktop PC (there: area 10.4 ms, sharpening 4.4 ms).
    #[test]
    fn downscaling_is_quick() {
        let (px, _) = dialogue(1920, 1080, 3);
        let mut s = Scaler::default();
        let mut out = vec![0u16; PIC_W * PIC_H];
        let time = |s: &mut Scaler, out: &mut Vec<u16>, f: Filter| {
            s.scale(&px, 1920, 1080, 1920, f, true, out);
            let t = std::time::Instant::now();
            for _ in 0..10 {
                s.scale(&px, 1920, 1080, 1920, f, true, out);
            }
            t.elapsed().as_secs_f64() * 100.0 // ms per picture
        };
        let area = time(&mut s, &mut out, Filter::Area);
        let sharp = time(&mut s, &mut out, Filter::Downscaling);
        println!("measure scale 1920x1080: area {area:.2} ms, sharp {sharp:.2} ms (sharpening {:.2} ms)", sharp - area);
        assert!(sharp - area < area * 0.8 + 1.0, "area {area:.2} ms, sharp {sharp:.2} ms");
    }
}
