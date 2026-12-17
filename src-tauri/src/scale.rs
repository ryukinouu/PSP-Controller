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
//!
//! A third, `Downscaling`, comes with Raven Suite Pro and is in PSP-Controller's Pro version.
//! This file keeps its name, so a profile that chooses it is read and saved as it is, and
//! draws such a picture with `Area` where the Pro version's part is not built in.

use crate::proto::{PIC_H, PIC_W};

/// Downscaling, in the Pro version (see README, Licence).
#[cfg(feature = "pro")]
#[path = "../../pro/src/downscaling.rs"]
mod downscaling;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub enum Filter {
    #[default]
    Area,
    Nearest,
    /// Downscaling, a Raven Suite Pro feature: the Pro version's engine uses it only while Pro
    /// unlocks it. Everywhere else it is `Area`.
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
    /// What the Pro version's Downscaling keeps between pictures.
    #[cfg(feature = "pro")]
    downscaling: downscaling::Kept,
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
        #[cfg(feature = "pro")]
        if filter == Filter::Downscaling {
            return downscaling::scale(self, src, w, h, stride, fill, out);
        }
        // Without the Pro version's part, a picture that asks for Downscaling gets the area filter.
        let filter = if filter == Filter::Downscaling { Filter::Area } else { filter };
        self.prepare(w, h, filter, fill);
        let (px, py, pw, _) = self.place;
        out[..PIC_W * PIC_H].fill(0);
        self.rows(src, w, stride, |oy, sums| {
            let line = &mut out[(py + oy) * PIC_W + px..(py + oy) * PIC_W + px + pw];
            for (ox, o) in line.iter_mut().enumerate() {
                let a = &sums[ox * 3..ox * 3 + 3];
                let round = 1 << 19;
                *o = psp_colour((a[0] + round) >> 20, (a[1] + round) >> 20, (a[2] + round) >> 20);
            }
        });
    }

    /// Works out where the picture goes on the screen, and which of the game's pixels each PSP
    /// pixel covers, when the picture's size or the way to scale it is not the last one's.
    fn prepare(&mut self, w: usize, h: usize, filter: Filter, fill: bool) {
        if self.key == (w, h, filter, fill) {
            return;
        }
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
    }

    /// Scales the picture `prepare` was last called for, a row of its place on the screen at a
    /// time: `each(row, sums)` gets the row's number and, for each of its pixels, red, green
    /// and blue as 8-bit values times 2^20, not yet rounded.
    fn rows(&mut self, src: &[u32], w: usize, stride: usize, mut each: impl FnMut(usize, &[u32])) {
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
            each(oy, &self.acc);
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

    /// The base version: a profile that chooses Downscaling (it was saved by the Pro version)
    /// gets exactly the area filter's picture.
    #[cfg(not(feature = "pro"))]
    #[test]
    fn downscaling_is_the_area_filter_here() {
        let mut seed = 3u32;
        let src: Vec<u32> = (0..1280 * 720)
            .map(|_| {
                seed = seed.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
                if seed >> 31 == 0 { 0x00F0_F0F0 } else { seed >> 8 }
            })
            .collect();
        let mut s = Scaler::default();
        let (mut area, mut other) = (vec![0u16; PIC_W * PIC_H], vec![1u16; PIC_W * PIC_H]);
        s.scale(&src, 1280, 720, 1280, Filter::Area, true, &mut area);
        s.scale(&src, 1280, 720, 1280, Filter::Downscaling, true, &mut other);
        assert!(area == other);
        assert!(area.iter().any(|&p| p != area[0]), "a picture with something in it");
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
}
