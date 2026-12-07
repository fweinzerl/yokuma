//! One voice: a looping VAG source, its gains, its speed and its envelope, and its mix.

use super::envelope::{Envelope, Shape};

const BLOCK: u32 = 16;
const SAMPLES_PER_BLOCK: usize = 28;
// VAG predictor coefficients, in 1/64ths.
const PREDICTOR_A: [i32; 5] = [0, 60, 115, 98, 122];
const PREDICTOR_B: [i32; 5] = [0, 0, -52, -55, -60];

#[derive(Clone, Copy)]
pub struct Voice {
    address: u32,
    size: u32,
    /// Source samples per output frame.
    step: f64,
    left: f32,
    right: f32,
    envelope: Envelope,
    pub playing: bool,
    /// Whether the source passed an end block that repeats.
    pub reached_end: bool,

    block: u32,
    loop_block: u32,
    index: usize,
    /// Position between the middle two samples of the window, 0-1.
    phase: f64,
    history: [i32; 2],
    decoded: [i16; SAMPLES_PER_BLOCK],
    // the last four source samples, oldest first; the output lies between the middle two
    window: [f32; 4],
    source_ended: bool,
    primed: bool,
}

impl Voice {
    pub const fn new() -> Self {
        Voice {
            address: 0,
            size: 0,
            step: 1.0,
            left: 0.0,
            right: 0.0,
            envelope: Envelope::new(Shape::FLAT),
            playing: false,
            reached_end: false,
            block: 0,
            loop_block: 0,
            index: SAMPLES_PER_BLOCK,
            phase: 0.0,
            history: [0; 2],
            decoded: [0; SAMPLES_PER_BLOCK],
            window: [0.0; 4],
            source_ended: false,
            primed: false,
        }
    }

    pub fn set_step(&mut self, step: f64) {
        self.step = step;
    }

    pub fn set_volume(&mut self, left: f32, right: f32) {
        (self.left, self.right) = (left, right);
    }

    pub fn set_envelope(&mut self, shape: Shape) {
        self.envelope.shape = shape;
    }

    /// Starts the VAG source at `address` from its top; a source too short to hold a block stays silent.
    pub fn key_on(&mut self, address: u32, size: u32) {
        *self = Voice { address, size: size & !0xf, step: self.step, left: self.left, right: self.right, envelope: self.envelope, ..Voice::new() };
        self.source_ended = address == 0 || self.size < BLOCK;
        self.playing = !self.source_ended;
        self.envelope.start();
    }

    pub fn stop(&mut self) {
        self.playing = false;
    }

    pub fn key_off(&mut self) {
        if self.playing {
            self.envelope.release();
        }
    }

    /// Mixes the voice into interleaved stereo `out` on the 16-bit scale, adding to what is there.
    pub fn mix_into(&mut self, read: &mut impl FnMut(u32, &mut [u8]), out: &mut [f32]) {
        if !self.playing {
            return;
        }
        if !self.primed {
            self.primed = true;
            self.advance_source(read);
            self.advance_source(read);
        }
        for frame in out.as_chunks_mut::<2>().0 {
            self.envelope.step();
            self.playing = !self.envelope.off();
            let scaled = self.interpolated() * self.envelope.gain();
            frame[0] += scaled * self.left;
            frame[1] += scaled * self.right;

            self.phase += self.step;
            while self.phase >= 1.0 {
                self.phase -= 1.0;
                self.advance_source(read);
            }
            if self.source_ended {
                self.playing = false;
            }
            if !self.playing {
                break;
            }
        }
    }

    /// Catmull-Rom between the middle two samples of the window: one source sample late, so the source is read no
    /// earlier than a linear mix would and the voice ends at the same frame.
    fn interpolated(&self) -> f32 {
        let [p0, p1, p2, p3] = self.window;
        let t = self.phase as f32;
        p1 + 0.5 * t * (p2 - p0 + t * (2.0 * p0 - 5.0 * p1 + 4.0 * p2 - p3 + t * (3.0 * (p1 - p2) + p3 - p0)))
    }

    fn advance_source(&mut self, read: &mut impl FnMut(u32, &mut [u8])) {
        if self.index >= SAMPLES_PER_BLOCK {
            self.decode_block(read);
        }
        let next = if self.source_ended {
            0
        } else {
            self.index += 1;
            self.decoded[self.index - 1]
        };
        self.window.rotate_left(1);
        self.window[3] = f32::from(next);
    }

    fn decode_block(&mut self, read: &mut impl FnMut(u32, &mut [u8])) {
        if self.block + BLOCK > self.size {
            self.source_ended = true;
            return;
        }
        let mut data = [0u8; BLOCK as usize];
        read(self.address + self.block, &mut data);
        let flags = data[1];
        // A terminator block carries no samples.
        if flags == 7 {
            self.source_ended = true;
            return;
        }
        if flags & 4 != 0 {
            self.loop_block = self.block;
        }

        let shift = match data[0] & 0xF {
            s if s > 12 => 9,
            s => i32::from(s),
        };
        let predictor = match usize::from(data[0] >> 4) {
            p if p > 4 => 0,
            p => p,
        };
        for sample in 0..SAMPLES_PER_BLOCK {
            let byte = data[2 + sample / 2];
            let nibble = if sample & 1 != 0 { byte >> 4 } else { byte & 0xF };
            let mut value = ((i32::from(nibble) << 12) as i16 as i32) >> shift;
            value += (self.history[0] * PREDICTOR_A[predictor] + self.history[1] * PREDICTOR_B[predictor]) >> 6;
            let value = value.clamp(-32768, 32767) as i16;
            self.decoded[sample] = value;
            self.history = [i32::from(value), self.history[0]];
        }
        self.index = 0;

        if flags & 1 != 0 {
            // Without the repeat bit the source ends after this block's samples.
            self.reached_end = flags & 2 != 0;
            self.block = if flags & 2 != 0 { self.loop_block } else { self.size };
        } else {
            self.block += BLOCK;
            if self.block + BLOCK > self.size {
                self.block = self.loop_block;
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::super::envelope::tests::{hold, linear};
    use super::*;

    const HOLD: Shape = hold(1.0);
    const FULL: f32 = 1.0;

    /// A VAG block of raw nibbles (shift 0, no prediction): sample `i` is `nibble(i) * 4096`.
    fn block(flags: u8, nibble: impl Fn(usize) -> i32) -> Vec<u8> {
        let mut data = vec![0, flags];
        data.extend((0..14).map(|b| (nibble(2 * b) & 0xf | (nibble(2 * b + 1) & 0xf) << 4) as u8));
        data
    }

    fn voice(source: &[u8], shape: Shape) -> Voice {
        let mut voice = Voice::new();
        voice.set_volume(1.0, 1.0);
        voice.set_envelope(shape);
        voice.key_on(0x1000, source.len() as u32);
        voice
    }

    fn mix(voice: &mut Voice, source: &[u8], frames: usize) -> Vec<(f32, f32)> {
        let mut read = |address: u32, out: &mut [u8]| {
            let start = (address - 0x1000) as usize;
            out.copy_from_slice(&source[start..start + out.len()]);
        };
        let mut out = vec![0.0; frames * 2];
        voice.mix_into(&mut read, &mut out);
        out.chunks(2).map(|f| (f[0], f[1])).collect()
    }

    #[test]
    fn short_source_stays_silent() {
        assert!(!voice(&[0; 8], HOLD).playing);
    }

    #[test]
    fn terminator_block_ends_source() {
        let source = block(7, |_| 0);
        let mut voice = voice(&source, HOLD);
        assert_eq!(mix(&mut voice, &source, 1), [(0.0, 0.0)]);
        assert!(!voice.playing);
    }

    #[test]
    fn end_block_without_repeat_ends_after_its_samples() {
        let source = [block(0, |_| 1), block(1, |_| 2), block(0, |_| 3)].concat();
        let mut voice = voice(&source, HOLD);
        let out = mix(&mut voice, &source, 64);
        assert_eq!(out[10].0, 4096.0 * FULL);
        assert_eq!(out[40].0, 8192.0 * FULL);
        // frame f plays sample f - 1, and the voice ends once its window reaches past the last sample
        assert_eq!(out.iter().rposition(|f| f.0 != 0.0), Some(54));
        assert!(!voice.playing && !voice.reached_end);
    }

    #[test]
    fn linear_ramp_stays_linear_at_half_step() {
        let source = block(3, |i| i as i32 - 8);
        let mut voice = voice(&source, HOLD);
        voice.set_step(0.5);
        let out = mix(&mut voice, &source, 30);
        // frame f lies half a sample past frame f - 1, one sample late
        for f in 6..30 {
            let want = (-32768.0 + 2048.0 * (f as f32 - 2.0)) * FULL;
            assert!((out[f].0 - want).abs() < 0.01, "frame {f}: {}, want {want}", out[f].0);
        }
    }

    #[test]
    fn voices_add_with_signed_volumes() {
        let source = block(3, |_| 2);
        let mut a = voice(&source, HOLD);
        a.set_volume(1.0, -1.0);
        let mut b = voice(&source, HOLD);
        b.set_volume(0.5, 0.5);
        let (a, b) = (mix(&mut a, &source, 150), mix(&mut b, &source, 150));
        let full = 8192.0 * FULL;
        assert_eq!((a[149].0 + b[149].0, a[149].1 + b[149].1), (full * 1.5, -full * 0.5));
    }

    #[test]
    fn envelope_rises_then_releases_to_off() {
        let source = block(3, |_| 3);
        let mut voice = voice(&source, Shape { attack: linear(1.0 / 512.0), ..hold(1.0) });
        let attack = mix(&mut voice, &source, 256);
        assert!(attack[10].0 < attack[100].0 && attack[100].0 < attack[200].0);
        voice.key_off();
        mix(&mut voice, &source, 64);
        assert!(!voice.playing);
    }
}
