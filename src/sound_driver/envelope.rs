//! A voice's volume envelope: attack, decay, sustain and release, in the shape each sound gives.

// a release ends below the smallest step of the 16-bit output
const SILENT: f32 = 1.0 / 32768.0;

/// How one stage moves the level: by `step` every `period` frames, scaled by the level if exponential.
#[derive(Clone, Copy)]
pub struct Rate {
    pub step: f32,
    pub period: i32,
    pub exponential: bool,
}

impl Rate {
    /// The step and its period at `level`: exponential rises slow down above 3/4, exponential falls shrink with the level.
    fn at(self, level: f32) -> (f32, i32) {
        match self {
            Rate { step, period, exponential: true } if step > 0.0 && level > 0.75 => (step, period * 4),
            Rate { step, period, exponential: true } if step < 0.0 => (step * level, period),
            Rate { step, period, .. } => (step, period),
        }
    }
}

#[derive(Clone, Copy)]
pub struct Shape {
    pub attack: Rate,
    pub decay: Rate,
    pub sustain_level: f32,
    pub sustain: Rate,
    pub release: Rate,
}

impl Shape {
    /// Holds the level where it is.
    pub const FLAT: Shape = {
        let hold = Rate { step: 0.0, period: 1, exponential: false };
        Shape { attack: hold, decay: hold, sustain_level: 0.0, sustain: hold, release: hold }
    };
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Stage {
    Attack,
    Decay,
    Sustain,
    Release,
    Off,
}

#[derive(Clone, Copy)]
pub struct Envelope {
    pub shape: Shape,
    stage: Stage,
    /// The gain, 0-1.
    level: f32,
    /// Frames until the next step.
    wait: i32,
}

impl Envelope {
    pub const fn new(shape: Shape) -> Self {
        Envelope { shape, stage: Stage::Off, level: 0.0, wait: 0 }
    }

    pub fn start(&mut self) {
        *self = Envelope::new(self.shape);
        self.stage = Stage::Attack;
    }

    pub fn release(&mut self) {
        self.stage = Stage::Release;
        self.wait = 0;
    }

    pub fn off(&self) -> bool {
        self.stage == Stage::Off
    }

    pub fn gain(&self) -> f32 {
        self.level
    }

    /// Advances one frame.
    pub fn step(&mut self) {
        let rate = match self.stage {
            Stage::Attack => self.shape.attack,
            Stage::Decay => self.shape.decay,
            Stage::Sustain => self.shape.sustain,
            Stage::Release => self.shape.release,
            Stage::Off => return,
        };
        self.wait -= 1;
        if self.wait > 0 {
            return;
        }
        let (step, period) = rate.at(self.level);
        self.wait = period;
        self.level = (self.level + step).clamp(0.0, 1.0);
        match self.stage {
            Stage::Attack if self.level == 1.0 => (self.stage, self.wait) = (Stage::Decay, 0),
            Stage::Decay if self.level <= self.shape.sustain_level => {
                (self.stage, self.level, self.wait) = (Stage::Sustain, self.shape.sustain_level, 0);
            }
            Stage::Release if self.level < SILENT => (self.stage, self.level) = (Stage::Off, 0.0),
            _ => {}
        }
    }
}

#[cfg(test)]
pub mod tests {
    use super::*;

    pub const fn linear(step: f32) -> Rate {
        Rate { step, period: 1, exponential: false }
    }

    /// A fast attack to `sustain_level`, held there; a release of two frames.
    pub const fn hold(sustain_level: f32) -> Shape {
        let fall = Rate { step: -0.5, period: 1, exponential: true };
        Shape { attack: linear(7.0 / 16.0), decay: fall, sustain_level, sustain: linear(0.0), release: linear(-0.5) }
    }

    #[test]
    fn exponential_fall_shrinks_with_level() {
        assert_eq!(Rate { step: -0.5, period: 1, exponential: true }.at(0.5), (-0.25, 1));
    }

    #[test]
    fn exponential_release_ends() {
        let mut envelope = Envelope::new(Shape { release: Rate { step: -0.5, period: 1, exponential: true }, ..hold(1.0) });
        envelope.start();
        envelope.release();
        envelope.level = 1.0;
        for _ in 0..100 {
            envelope.step();
        }
        assert!(envelope.off());
    }

    #[test]
    fn rises_decays_to_sustain_and_releases_to_off() {
        let mut envelope = Envelope::new(hold(0.5));
        envelope.start();
        for _ in 0..3 {
            envelope.step();
        }
        assert_eq!(envelope.level, 1.0);
        envelope.step();
        assert_eq!(envelope.level, 0.5);
        envelope.release();
        envelope.step();
        assert!(envelope.off());
    }
}
