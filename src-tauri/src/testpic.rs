//! PSP-Controller's own test picture: something to send without a game, and the way to measure
//! the delay from a button to the PSP's screen. Colour bars, a bar that sweeps across once a
//! second (it shows how smooth the picture is), and a square in the middle that turns white
//! while CROSS is held: the PSP times how long that takes to reach its screen. Drawn straight
//! in the PSP's 16-bit colours (scale::psp_colour).

use crate::proto::{PIC_H, PIC_W};
use crate::scale::psp_colour;

pub fn draw(out: &mut [u16], t_ms: u64, cross: bool) {
    let ink = psp_colour(0x07, 0x08, 0x0c);
    out[..PIC_W * PIC_H].fill(ink);
    let bars = [(0xf4, 0x72, 0xb6), (0x38, 0xbd, 0xf8), (0xa3, 0xe6, 0x35), (0xa7, 0x8b, 0xfa), (0xf0, 0x71, 0x6a), (0xf5, 0xb9, 0x42)];
    for (i, &(r, g, b)) in bars.iter().enumerate() {
        let c = psp_colour(r, g, b);
        for y in 24..64 {
            let x0 = 24 + i * 72;
            out[y * PIC_W + x0..y * PIC_W + x0 + 64].fill(c);
        }
    }
    // a grid of fine lines, to judge sharpness
    let line = psp_colour(0x1e, 0x23, 0x30);
    for y in (80..PIC_H - 16).step_by(16) {
        out[y * PIC_W + 24..y * PIC_W + PIC_W - 24].fill(line);
    }
    for x in (24..PIC_W - 23).step_by(16) {
        for y in 80..PIC_H - 16 {
            out[y * PIC_W + x] = line;
        }
    }
    // the sweeping bar
    let x = 24 + ((t_ms % 1000) as usize * (PIC_W - 56) / 1000);
    let bar = psp_colour(0xee, 0xf0, 0xf6);
    for y in 80..PIC_H - 16 {
        out[y * PIC_W + x..y * PIC_W + x + 8].fill(bar);
    }
    // the square the PSP watches (its middle, 232..248 x 128..144, must cover the PSP's samples)
    let sq = if cross { psp_colour(0xff, 0xff, 0xff) } else { psp_colour(0x10, 0x13, 0x1b) };
    let edge = psp_colour(0xf4, 0x72, 0xb6);
    for y in 106..166 {
        out[y * PIC_W + 210..y * PIC_W + 270].fill(edge);
    }
    for y in 110..162 {
        out[y * PIC_W + 214..y * PIC_W + 266].fill(sq);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Brightness of the middle as the PSP measures it (psp/app/link.c, middle_brightness).
    pub fn psp_brightness(px: &[u16]) -> i32 {
        let mut sum = 0;
        for y in (128..144).step_by(4) {
            for x in (232..248).step_by(4) {
                let p = px[y * PIC_W + x] as i32;
                sum += ((p >> 11) << 3) + (((p >> 5) & 63) << 2) + ((p & 31) << 3);
            }
        }
        sum / 16
    }

    /// The colours as the PSP reads them (red in the low five bits): the bars and the square's
    /// pink edge come out as drawn, not with red and blue changed over.
    #[test]
    fn the_known_colours_are_what_the_psp_shows() {
        let mut px = vec![0u16; PIC_W * PIC_H];
        draw(&mut px, 0, false);
        let psp = |x: usize, y: usize| {
            let p = px[y * PIC_W + x];
            ((p & 31) as u32 * 255 / 31, ((p >> 5) & 63) as u32 * 255 / 63, (p >> 11) as u32 * 255 / 31)
        };
        let close = |(r, g, b): (u32, u32, u32), c: u32| {
            r.abs_diff(c >> 16) <= 5 && g.abs_diff((c >> 8) & 0xFF) <= 3 && b.abs_diff(c & 0xFF) <= 5
        };
        for (i, want) in [0xf472b6, 0x38bdf8, 0xa3e635, 0xa78bfa, 0xf0716a, 0xf5b942].into_iter().enumerate() {
            let got = psp(24 + i * 72 + 32, 44);
            assert!(close(got, want), "bar {i}: {got:?}, not {want:06x}");
        }
        assert!(close(psp(212, 136), 0xf472b6), "the pink edge");
        // Pink is red first, light blue blue first.
        assert!(psp(56, 44).0 > psp(56, 44).2 && psp(128, 44).2 > psp(128, 44).0);
        assert_eq!(px[44 * PIC_W + 56], 0xB39E, "pink f472b6 on the wire");
        assert!(close(psp(0, 0), 0x07080c));
    }

    #[test]
    fn the_square_is_bright_only_while_cross_is_held() {
        let mut px = vec![0u16; PIC_W * PIC_H];
        draw(&mut px, 0, false);
        assert!(psp_brightness(&px) < 100);
        draw(&mut px, 500, true);
        assert!(psp_brightness(&px) > 500);
    }
}
