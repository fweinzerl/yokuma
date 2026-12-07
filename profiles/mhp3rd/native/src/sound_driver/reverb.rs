//! The reverb over the whole mix: a feedback delay network of eight lines with a Householder matrix, damped per line.

const LINES: usize = 8;
const RATE: f32 = super::RATE as f32;
// longest line: 92 ms
const MAX: usize = 4096;

/// A room: its line lengths, how long its tail takes to fall by 60 dB, and how much each pass dulls the highs (0-1).
#[derive(Clone, Copy, PartialEq)]
pub struct Room {
    lines_ms: [f32; LINES],
    decay_s: f32,
    damping: f32,
}

/// A medium hall, chosen by ear.
pub const HALL: Room = Room { lines_ms: [23.1, 27.9, 31.7, 37.3, 41.9, 45.1, 53.3, 59.1], decay_s: 1.2, damping: 0.3 };

pub struct Reverb {
    lines: [[f32; MAX]; LINES],
    len: [usize; LINES],
    pos: [usize; LINES],
    /// Per line, the gain of one pass that gives the room's decay.
    gain: [f32; LINES],
    low: [f32; LINES],
    damping: f32,
    /// Brings the tail of an impulse to about the impulse's energy, before the damping takes its share.
    scale: f32,
    on: bool,
}

impl Reverb {
    pub const fn new() -> Self {
        Reverb { lines: [[0.0; MAX]; LINES], len: [1; LINES], pos: [0; LINES], gain: [0.0; LINES], low: [0.0; LINES], damping: 0.0, scale: 0.0, on: false }
    }

    /// Starts over in `room`, or turns the reverb off.
    pub fn set(&mut self, room: Option<Room>) {
        // in place: the lines are too large for the stack of a fiber
        for line in &mut self.lines {
            line.fill(0.0);
        }
        self.pos = [0; LINES];
        self.low = [0.0; LINES];
        self.on = false;
        let Some(room) = room else { return };
        let mut energy = 0.0;
        for i in 0..LINES {
            self.len[i] = ((room.lines_ms[i] / 1000.0 * RATE) as usize).min(MAX);
            self.gain[i] = 10f32.powf(-3.0 * self.len[i] as f32 / RATE / room.decay_s);
            energy += 1.0 / (1.0 - self.gain[i] * self.gain[i]);
        }
        self.damping = room.damping;
        self.scale = energy.sqrt().recip();
        self.on = true;
    }

    /// Adds the reverb of interleaved stereo `out` to it at `volume`; without `dry`, only the reverb remains.
    pub fn process(&mut self, out: &mut [f32], volume: f32, dry: bool) {
        if !self.on {
            return;
        }
        for frame in out.as_chunks_mut::<2>().0 {
            let input = (frame[0] + frame[1]) / 2.0;
            let mut tap = [0.0; LINES];
            for i in 0..LINES {
                let delayed = self.lines[i][self.pos[i]];
                self.low[i] = delayed * (1.0 - self.damping) + self.low[i] * self.damping;
                tap[i] = self.low[i] * self.gain[i];
            }
            // Householder: each line gets its own tap less a share of all, which keeps the network's energy
            let share = tap.iter().sum::<f32>() * 2.0 / LINES as f32;
            for i in 0..LINES {
                self.lines[i][self.pos[i]] = tap[i] - share + input;
                self.pos[i] = (self.pos[i] + 1) % self.len[i];
            }
            let wet = |parity: usize| tap.iter().skip(parity).step_by(2).sum::<f32>() * self.scale * volume;
            let keep = if dry { 1.0 } else { 0.0 };
            frame[0] = frame[0] * keep + wet(0);
            frame[1] = frame[1] * keep + wet(1);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn impulse_response(room: &Room, frames: usize) -> Vec<f32> {
        let mut reverb = Box::new(Reverb::new());
        reverb.set(Some(*room));
        let mut out = vec![0.0; frames * 2];
        out[0] = 1.0;
        out[1] = 1.0;
        reverb.process(&mut out, 1.0, false);
        out
    }

    #[test]
    fn off_leaves_the_mix_alone() {
        let mut reverb = Box::new(Reverb::new());
        reverb.set(None);
        let mut out = [0.5, -0.5];
        reverb.process(&mut out, 1.0, false);
        assert_eq!(out, [0.5, -0.5]);
    }

    #[test]
    fn tail_starts_after_the_shortest_line_and_carries_the_impulse_energy() {
        for room in [&HALL] {
            let out = impulse_response(room, super::RATE as usize * 4);
            let first = out.iter().position(|v| *v != 0.0).unwrap() / 2;
            assert_eq!(first, (room.lines_ms[0] / 1000.0 * RATE) as usize);
            let energy: f32 = out.iter().map(|v| v * v).sum();
            assert!((0.2..2.0).contains(&energy), "energy {energy}");
        }
    }

    #[test]
    fn tail_falls_by_60_db_within_about_the_decay_time() {
        for room in [&HALL] {
            let out = impulse_response(room, super::RATE as usize * 4);
            let rms = |from: usize| (out[from * 2..(from + 4410) * 2].iter().map(|v| v * v).sum::<f32>() / 8820.0).sqrt();
            let fall = 20.0 * (rms((room.decay_s * RATE) as usize) / rms(4410)).log10();
            assert!(fall < -45.0, "fall {fall} dB");
        }
    }
}
