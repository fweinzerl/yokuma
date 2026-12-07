//! Compares audio by how it sounds rather than sample for sample: over windows of interleaved 16-bit stereo, the
//! loudness of each channel and its energy in octave bands, all in dB. A window of the native code may match the
//! original's a few blocks earlier or later.

use std::collections::VecDeque;
use std::f64::consts::PI;

const BLOCK: usize = 256;
// 46 ms: long enough for stable bands down to 21 Hz
const WINDOW_BLOCKS: usize = 8;
const FRAMES: usize = BLOCK * WINDOW_BLOCKS;
// the original's windows start every few blocks; the native code's at every block, for the offsets
const WANT_STEP: usize = WINDOW_BLOCKS / 2;
// below -60 dBFS counts as silence, so noise in quiet windows does not count
const FLOOR: f64 = 1e-6;
// a band this far below its window's loudness is masked by the rest: compared as if at that level
const MASKED_DB: f64 = 20.0;
const CHANNELS: usize = 2;
// loudness, then one octave band each for bins 1-7 (21-150 Hz), 8-15, ..., 512-1023 of the window
const FEATURES: usize = 9;
// the bands from 2.7 kHz up, where the native code's interpolation keeps more than the recordings
const TREBLE: usize = 6;

type Features = [[f64; FEATURES]; CHANNELS];

/// Greatest difference in dB: loudness, a band below the treble, a treble band.
pub type Deviation = [f64; 3];

pub struct Similar {
    lag: usize,
    limits: Deviation,
    blocks: usize,
    // the last window's blocks of each side
    want_recent: VecDeque<Vec<u8>>,
    got_recent: VecDeque<Vec<u8>>,
    // per window, by its first block: every WANT_STEP-th block for the original, every block for the native code
    want: Vec<(usize, Features)>,
    got: Vec<Features>,
    fft: Fft,
}

/// The worst window, by its first block, after each window's best offset.
pub struct Worst {
    pub block: usize,
    pub deviation: Deviation,
}

impl Similar {
    pub fn new(lag: usize, limits: Deviation) -> Self {
        Similar {
            lag,
            limits,
            blocks: 0,
            want_recent: VecDeque::new(),
            got_recent: VecDeque::new(),
            want: Vec::new(),
            got: Vec::new(),
            fft: Fft::new(),
        }
    }

    pub fn push(&mut self, want: &[u8], got: &[u8]) {
        if want.len() != BLOCK * 4 {
            crate::fail(&format!("similar: a block of {} frames, the bands need {BLOCK}", want.len() / 4));
        }
        self.blocks += 1;
        for (recent, block) in [(&mut self.want_recent, want), (&mut self.got_recent, got)] {
            recent.push_back(block.to_vec());
            if recent.len() > WINDOW_BLOCKS {
                recent.pop_front();
            }
        }
        if self.got_recent.len() < WINDOW_BLOCKS {
            return;
        }
        let first = self.blocks - WINDOW_BLOCKS;
        self.got.push(self.fft.features(&self.got_recent));
        if first % WANT_STEP == 0 {
            self.want.push((first, self.fft.features(&self.want_recent)));
        }
    }

    /// The worst window, or the first one no offset brings within the limits.
    pub fn check(&self) -> Result<Worst, Worst> {
        let score = |d: &Deviation| (0..3).map(|k| d[k] / self.limits[k]).fold(0.0, f64::max);
        let mut worst = Worst { block: 0, deviation: [0.0; 3] };
        for (first, want) in &self.want {
            let lo = first.saturating_sub(self.lag);
            let hi = (first + self.lag + 1).min(self.got.len());
            let deviation = self.got[lo..hi].iter().map(|got| deviation(want, got)).min_by(|a, b| score(a).total_cmp(&score(b))).unwrap();
            let window = Worst { block: *first, deviation };
            if score(&deviation) > 1.0 {
                return Err(window);
            }
            if score(&deviation) > score(&worst.deviation) {
                worst = window;
            }
        }
        Ok(worst)
    }

    pub fn blocks(&self) -> usize {
        self.blocks
    }
}

fn deviation(want: &Features, got: &Features) -> Deviation {
    let mut out = [0.0f64; 3];
    for c in 0..CHANNELS {
        for f in 0..FEATURES {
            let k = match f {
                0 => 0,
                f if f < TREBLE => 1,
                _ => 2,
            };
            out[k] = out[k].max((want[c][f] - got[c][f]).abs());
        }
    }
    out
}

fn db(energy: f64) -> f64 {
    10.0 * energy.max(FLOOR).log10()
}

/// A radix-2 FFT over one window, with its Hann window and twiddle factors computed once.
struct Fft {
    hann: Vec<f64>,
    twiddles: Vec<(f64, f64)>,
}

impl Fft {
    fn new() -> Self {
        Fft {
            hann: (0..FRAMES).map(|n| (1.0 - (2.0 * PI * n as f64 / FRAMES as f64).cos()) / 2.0).collect(),
            twiddles: (0..FRAMES / 2).map(|k| (-2.0 * PI * k as f64 / FRAMES as f64).sin_cos()).map(|(s, c)| (c, s)).collect(),
        }
    }

    fn features(&self, blocks: &VecDeque<Vec<u8>>) -> Features {
        let mut out = [[0.0; FEATURES]; CHANNELS];
        for (c, row) in out.iter_mut().enumerate() {
            let x: Vec<f64> = blocks
                .iter()
                .flat_map(|b| b.chunks_exact(4).map(move |f| f64::from(i16::from_le_bytes([f[2 * c], f[2 * c + 1]])) / 32768.0))
                .collect();
            row[0] = db(x.iter().map(|v| v * v).sum::<f64>() / FRAMES as f64);
            let masked = row[0] - MASKED_DB;
            // the Hann window keeps a strong band from leaking into its weak neighbours; each bin counts twice for its
            // mirror, and the window's mean power of 3/8 is divided out
            let spectrum = self.transform(x.iter().zip(&self.hann).map(|(v, w)| (v * w, 0.0)).collect());
            let power = |m: usize| 2.0 * (spectrum[m].0.powi(2) + spectrum[m].1.powi(2)) / (FRAMES * FRAMES) as f64 / 0.375;
            for (band, value) in row[1..].iter_mut().enumerate() {
                let bins = if band == 0 { 1..8 } else { 4 << band..8 << band };
                *value = db(bins.map(power).sum()).max(masked);
            }
        }
        out
    }

    fn transform(&self, mut a: Vec<(f64, f64)>) -> Vec<(f64, f64)> {
        let bits = FRAMES.trailing_zeros();
        for i in 0..FRAMES {
            let j = i.reverse_bits() >> (usize::BITS - bits);
            if i < j {
                a.swap(i, j);
            }
        }
        let mut size = 2;
        while size <= FRAMES {
            let stride = FRAMES / size;
            for start in (0..FRAMES).step_by(size) {
                for k in 0..size / 2 {
                    let (wr, wi) = self.twiddles[k * stride];
                    let (br, bi) = a[start + k + size / 2];
                    let t = (br * wr - bi * wi, br * wi + bi * wr);
                    let u = a[start + k];
                    a[start + k] = (u.0 + t.0, u.1 + t.1);
                    a[start + k + size / 2] = (u.0 - t.0, u.1 - t.1);
                }
            }
            size *= 2;
        }
        a
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// `blocks` blocks of a sine `cycles` times per block, silent outside `on`.
    fn sine(blocks: usize, on: std::ops::Range<usize>, cycles: usize, amplitude: f64) -> Vec<Vec<u8>> {
        (0..blocks)
            .map(|b| {
                (0..BLOCK)
                    .flat_map(|n| {
                        let phase = 2.0 * PI * (cycles * (b * BLOCK + n)) as f64 / BLOCK as f64;
                        let v = if on.contains(&b) { (amplitude * 32767.0 * phase.sin()) as i16 } else { 0 };
                        [v.to_le_bytes(), v.to_le_bytes()].concat()
                    })
                    .collect()
            })
            .collect()
    }

    fn judge(want: &[Vec<u8>], got: &[Vec<u8>]) -> Result<Worst, Worst> {
        let mut s = Similar::new(2, [1.0, 3.0, 3.0]);
        for (w, g) in want.iter().zip(got) {
            s.push(w, g);
        }
        s.check()
    }

    #[test]
    fn same_sound_passes() {
        assert!(judge(&sine(16, 0..16, 3, 0.5), &sine(16, 0..16, 3, 0.5)).is_ok());
    }

    #[test]
    fn half_amplitude_fails_on_loudness() {
        let w = judge(&sine(16, 0..16, 3, 0.5), &sine(16, 0..16, 3, 0.25)).err().unwrap();
        assert!((w.deviation[0] - 6.02).abs() < 0.1);
    }

    #[test]
    fn other_pitch_fails_on_bands() {
        let w = judge(&sine(16, 0..16, 3, 0.5), &sine(16, 0..16, 12, 0.5)).err().unwrap();
        assert!(w.deviation[0] < 0.1 && w.deviation[1] > 3.0);
    }

    #[test]
    fn offset_within_lag_passes() {
        assert!(judge(&sine(32, 12..32, 3, 0.5), &sine(32, 14..32, 3, 0.5)).is_ok());
    }

    #[test]
    fn offset_beyond_lag_fails() {
        assert!(judge(&sine(32, 12..32, 3, 0.5), &sine(32, 20..32, 3, 0.5)).is_err());
    }
}
