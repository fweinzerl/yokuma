//! The changes the driver step leaves for a voice; the output thread applies them before its next mix.

use super::envelope::Shape;
use super::voice::Voice;

#[derive(Clone, Copy)]
pub struct Pending {
    /// Source samples per output frame.
    pub step: Option<f64>,
    /// Gains in -1..1.
    pub volume: Option<(f32, f32)>,
    pub envelope: Option<Shape>,
    pub key: Option<Key>,
}

#[derive(Clone, Copy)]
pub enum Key {
    On { source: u32, size: u32 },
    Off,
}

impl Pending {
    pub const NONE: Pending = Pending { step: None, volume: None, envelope: None, key: None };

    pub fn apply(&mut self, voice: &mut Voice) {
        let pending = std::mem::replace(self, Pending::NONE);
        if let Some(step) = pending.step {
            voice.set_step(step);
        }
        if let Some((left, right)) = pending.volume {
            voice.set_volume(left, right);
        }
        if let Some(shape) = pending.envelope {
            voice.set_envelope(shape);
        }
        match pending.key {
            Some(Key::On { source, size }) => voice.key_on(source, size),
            Some(Key::Off) => voice.key_off(),
            None => {}
        }
    }
}
