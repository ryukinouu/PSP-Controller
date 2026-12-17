//! Sound at another rate brought to the PSP's 44.1 kHz: macOS hands the game's sound out at
//! 48 kHz and takes no other wish. Each sample sent is a weighted sum of the samples around
//! its moment (a windowed sinc that also keeps out what 44.1 kHz cannot carry: from 48 kHz
//! everything up to 16 kHz passes whole, 18 kHz at 99%, and 23 kHz and above at under 7%), with
//! the weights worked out once for each of the few places a sample can fall between two others.

/// Samples on each side of the moment that count towards it.
const HALF: usize = 16;
const TAPS: usize = HALF * 2;
/// The PSP's rate.
pub const RATE: u32 = 44100;

pub struct Resampler {
    /// Input samples from one sample sent to the next, as `step / places`.
    step: usize,
    places: usize,
    /// For each place between two input samples: the weights of the `TAPS` samples around it.
    weights: Vec<[f32; TAPS]>,
    /// Stereo input not used up yet; a sample sent is made of `TAPS` of them from `at` on.
    waiting: Vec<[f32; 2]>,
    /// How far past `waiting[HALF - 1]` the next sample sent lies, in `1 / places`.
    place: usize,
}

fn gcd(a: u32, b: u32) -> u32 {
    if b == 0 {
        a
    } else {
        gcd(b, a % b)
    }
}

impl Resampler {
    /// For sound that comes at `from` samples a second.
    pub fn new(from: u32) -> Resampler {
        let from = from.max(1);
        let shared = gcd(from, RATE);
        let (step, places) = ((from / shared) as usize, (RATE / shared) as usize);
        // What is kept: what lies below half the lower of the two rates, less a twentieth
        // for the filter's slope. Sound already at the PSP's rate passes as it is.
        let keep = if from == RATE { 1.0 } else { (RATE as f64 / from as f64).min(1.0) * 0.95 };
        let weights = (0..places)
            .map(|place| {
                let mut row = [0f32; TAPS];
                let mut sum = 0.0;
                let mut exact = [0f64; TAPS];
                for (tap, weight) in exact.iter_mut().enumerate() {
                    // How far this input sample is from the moment, in input samples.
                    let t = tap as f64 - (HALF as f64 - 1.0) - place as f64 / places as f64;
                    let x = std::f64::consts::PI * t * keep;
                    let sinc = if x.abs() < 1e-9 { 1.0 } else { x.sin() / x };
                    // A Blackman window over the samples that count.
                    let w = std::f64::consts::PI * t / HALF as f64;
                    let window = if t.abs() >= HALF as f64 { 0.0 } else { 0.42 + 0.5 * w.cos() + 0.08 * (2.0 * w).cos() };
                    *weight = sinc * window;
                    sum += *weight;
                }
                for (weight, exact) in row.iter_mut().zip(exact) {
                    *weight = (exact / sum) as f32;
                }
                row
            })
            .collect();
        // Silence before the first sample, so the first one sent is the first one given.
        Resampler { step, places, weights, waiting: vec![[0.0; 2]; HALF - 1], place: 0 }
    }

    /// Takes sound in (left and right, each from -1 to 1) and adds what can be sent of it to
    /// `out` as interleaved 16-bit samples. The last few samples wait for the next call.
    pub fn push(&mut self, left: &[f32], right: &[f32], out: &mut Vec<i16>) {
        self.waiting.extend(left.iter().zip(right).map(|(l, r)| [*l, *r]));
        let mut at = 0;
        while at + TAPS <= self.waiting.len() {
            let weights = &self.weights[self.place];
            let (mut l, mut r) = (0f32, 0f32);
            for (sample, weight) in self.waiting[at..at + TAPS].iter().zip(weights) {
                l += sample[0] * weight;
                r += sample[1] * weight;
            }
            out.push(to_i16(l));
            out.push(to_i16(r));
            self.place += self.step;
            at += self.place / self.places;
            self.place %= self.places;
        }
        self.waiting.drain(..at.min(self.waiting.len()));
    }
}

fn to_i16(sample: f32) -> i16 {
    (sample * 32767.0).round().clamp(-32768.0, 32767.0) as i16
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tone(rate: u32, hz: f64, samples: usize) -> Vec<f32> {
        (0..samples).map(|n| (0.5 * (std::f64::consts::TAU * hz * n as f64 / rate as f64).sin()) as f32).collect()
    }

    /// A second of a 1 kHz tone at 48 kHz comes out as a second of the same tone at 44.1 kHz,
    /// whatever the size of the pieces it comes in.
    #[test]
    fn a_tone_at_48_khz_is_the_same_tone_at_the_psps_rate() {
        let left = tone(48000, 1000.0, 48000);
        let right = tone(48000, 440.0, 48000);
        let mut whole = Vec::new();
        Resampler::new(48000).push(&left, &right, &mut whole);
        assert!((whole.len() as i64 / 2 - 44100).abs() <= HALF as i64 + 1, "{} samples", whole.len() / 2);

        let mut pieces = Vec::new();
        let mut resampler = Resampler::new(48000);
        let mut from = 0;
        for size in [1, 479, 480, 481, 7, 1024, 3].iter().cycle() {
            if from >= left.len() {
                break;
            }
            let to = (from + size).min(left.len());
            resampler.push(&left[from..to], &right[from..to], &mut pieces);
            from = to;
        }
        assert_eq!(whole, pieces);

        // Past the first few samples (the silence before the tone), each sample is the tone's
        // at its moment.
        for n in (100..44000).step_by(7) {
            let t = n as f64 / 44100.0;
            let want_left = 0.5 * (std::f64::consts::TAU * 1000.0 * t).sin() * 32767.0;
            let want_right = 0.5 * (std::f64::consts::TAU * 440.0 * t).sin() * 32767.0;
            assert!((whole[n * 2] as f64 - want_left).abs() < 40.0, "left sample {n}: {} for {want_left}", whole[n * 2]);
            assert!((whole[n * 2 + 1] as f64 - want_right).abs() < 40.0, "right sample {n}: {} for {want_right}", whole[n * 2 + 1]);
        }
    }

    /// What 44.1 kHz cannot carry is kept out rather than turned into another tone.
    #[test]
    fn a_tone_too_high_for_the_psps_rate_is_left_out() {
        let high = tone(48000, 23500.0, 48000);
        let mut out = Vec::new();
        Resampler::new(48000).push(&high, &high, &mut out);
        let loudest = out[200..].iter().map(|s| s.unsigned_abs()).max().unwrap();
        assert!(loudest < 700, "a 23.5 kHz tone of 16384 came through at {loudest}");
        // And what it can carry passes whole: 15 kHz.
        let fine = tone(48000, 15000.0, 48000);
        let mut out = Vec::new();
        Resampler::new(48000).push(&fine, &fine, &mut out);
        let loudest = out[200..].iter().map(|s| s.unsigned_abs()).max().unwrap();
        assert!((16300..=16450).contains(&loudest), "a 15 kHz tone of 16384 came through at {loudest}");
    }

    #[test]
    fn sound_at_the_psps_rate_passes_as_it_is_and_loud_sound_stays_in_range() {
        let mut out = Vec::new();
        let mut same = Resampler::new(44100);
        same.push(&[0.25, -0.5, 1.5, -1.5], &[0.0, 0.5, 0.0, 0.0], &mut out);
        same.push(&[0.0; TAPS], &[0.0; TAPS], &mut out);
        assert_eq!(out[..8], [8192, 0, -16384, 16384, 32767, 0, -32768, 0]);
        // A steady level stays that level.
        let mut out = Vec::new();
        Resampler::new(48000).push(&[0.5; 4800], &[-0.25; 4800], &mut out);
        assert!(out[100..].chunks(2).all(|s| (s[0] - 16384).abs() <= 1 && (s[1] + 8192).abs() <= 1));
    }
}
