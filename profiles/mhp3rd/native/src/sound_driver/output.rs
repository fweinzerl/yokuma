//! Turns a sound into its voice's volume, pan and pitch.

use super::sound::Sound;
use std::f64::consts::FRAC_PI_4;

/// A sound's voice step in source samples per output frame and its left and right gains; `level` is its level's output, `mono` mixes it to the middle.
pub fn output(sound: &Sound, level: f32, mono: bool) -> (f64, (f32, f32)) {
    let amplitude = f64::from(level * sound.volume * sound.velocity * sound.share).clamp(0.0, 1.0);
    // equal-power pan
    let angle = f64::from((sound.pan + sound.pan_offset).clamp(-1.0, 1.0) + 1.0) * FRAC_PI_4;
    let (left, right) = (amplitude * angle.cos(), amplitude * angle.sin());
    let (left, right) = if mono { ((left + right) / 2.0, (left + right) / 2.0) } else { (left, right) };

    let cents = i32::from(sound.note) + i32::from(sound.pitch) + i32::from(sound.bend);
    let step = f64::from(sound.rate) * 2f64.powf(f64::from(cents) / 1200.0) / f64::from(super::RATE);
    let flip = if sound.invert_left { -1.0 } else { 1.0 };
    (step, (left as f32 * flip, right as f32))
}
