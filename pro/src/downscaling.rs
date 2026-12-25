// Part of PSP-Controller Pro. Copyright (C) 2026 Mahir Hassan. Licensed under GPL-3.0-or-later (see LICENSE).

//! Downscaling (Raven Suite Pro): the area filter, then the small picture is sharpened where it
//! has strong edges (see `sharpen`). A game drawn at 1920x1080 or 1280x720 is made four or
//! nearly three times smaller, and its lettering, strokes of two or three pixels, comes out
//! as faint grey smears: each stroke covers part of a PSP pixel and is averaged with the
//! background around it. Sharpening gives those strokes back much of their contrast. Only
//! where the picture changes strongly (lettering, outlines, the edges of text boxes): flat
//! colours stay exactly as they are, and soft gradients and fine, faint texture (most of a
//! 3D scene) are left alone, so the picture does not turn grainy.
//!
//! This file is a part of `src-tauri/src/scale.rs` (its module `downscaling`), which hands it
//! the pictures whose profile asks for Downscaling. The engine asks for it only while Raven
//! Suite Pro unlocks it (entitlement.rs).

use super::{psp_colour, Filter, Scaler};
use crate::proto::{PIC_H, PIC_W};

/// What Downscaling keeps between pictures: the area filter's result, before it is sharpened
/// (8-bit channels, unrounded).
#[derive(Default)]
pub(super) struct Kept {
    work: Vec<f32>,
}

/// Scales a picture as `Scaler::scale` does, with Downscaling: the area filter into `Kept`, a
/// row at a time, then the sharpening pass into `out`.
pub(super) fn scale(s: &mut Scaler, src: &[u32], w: usize, h: usize, stride: usize, fill: bool, out: &mut [u16]) {
    s.prepare(w, h, Filter::Downscaling, fill);
    let (px, py, pw, ph) = s.place;
    out[..PIC_W * PIC_H].fill(0);
    let mut work = std::mem::take(&mut s.downscaling.work);
    work.resize(pw * ph * 3, 0.0);
    s.rows(src, w, stride, |oy, sums| {
        let line = &mut work[oy * pw * 3..(oy + 1) * pw * 3];
        for (v, &a) in line.iter_mut().zip(sums) {
            *v = a as f32 * (1.0 / (1u32 << 20) as f32);
        }
    });
    sharpen(&work, pw, ph, &Sharpness::TEXT, |x, y, r, g, b| out[(py + y) * PIC_W + px + x] = psp_colour(r, g, b));
    s.downscaling.work = work;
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
    use super::super::{placement, rgb_of};
    use super::*;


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
        let work = s.downscaling.work.clone();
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
