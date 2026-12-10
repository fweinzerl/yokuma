//! A volume level that ramps towards a target and gives a scaled output gain.

#[derive(Clone, Copy)]
pub struct Level {
    pub out: f32,
    pub gain: f32,
    value: f32,
    /// Added to the value every step; zero means no ramp.
    pub ramp: f32,
    pub target: f32,
}

impl Level {
    pub const fn new() -> Self {
        Level { out: 1.0, gain: 1.0, value: 1.0, ramp: 0.0, target: 0.0 }
    }

    pub fn value(&self) -> f32 {
        self.value
    }

    pub fn reset(&mut self) {
        self.value = 1.0;
        self.ramp = 0.0;
        self.target = 0.0;
    }

    /// Advances the ramp, then recomputes `out` from the value.
    pub fn step(&mut self) {
        if self.ramp != 0.0 {
            self.value += self.ramp;
            let reached = if self.ramp > 0.0 { self.value >= self.target } else { self.value <= self.target };
            if reached {
                self.value = self.target;
                self.ramp = 0.0;
            }
        }
        self.out = self.gain * self.value;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ramp_stops_at_target() {
        let mut level = Level::new();
        level.value = 0.0;
        level.ramp = 0.25;
        level.target = 0.6;
        for _ in 0..3 {
            level.step();
        }
        assert_eq!(level.value(), 0.6);
        assert_eq!(level.ramp, 0.0);
    }

    #[test]
    fn zero_gain_is_silent() {
        let mut level = Level::new();
        level.gain = 0.0;
        level.step();
        assert_eq!(level.out, 0.0);
    }
}
