//! The level commands of the driver step: one level per group of sounds and the master level.

use super::command::{Command, Level as Which};
use super::level::Level;

pub struct Levels {
    pub master: Level,
    pub groups: Vec<Level>,
    pub mono: bool,
}

impl Levels {
    pub const fn new() -> Self {
        Levels { master: Level::new(), groups: Vec::new(), mono: false }
    }

    pub fn with_groups(groups: usize) -> Self {
        Levels { groups: vec![Level::new(); groups], ..Levels::new() }
    }

    /// Applies a level command; other commands are not levels.
    pub fn apply(&mut self, command: &Command) {
        match *command {
            Command::Mono(mono) => self.mono = mono,
            Command::Gain { level, gain } => self.select(level).gain = gain,
            Command::Fade { level, ramp, target } => {
                let level = self.select(level);
                level.ramp = if target < level.value() { -ramp } else { ramp };
                level.target = target;
            }
            Command::ResetLevel(level) => self.select(level).reset(),
            _ => {}
        }
    }

    /// Advances every level one step and scales the group outputs by the master output.
    pub fn tick(&mut self) {
        self.master.step();
        for level in &mut self.groups {
            level.step();
            level.out *= self.master.out;
        }
    }

    fn select(&mut self, which: Which) -> &mut Level {
        match which {
            Which::Master => &mut self.master,
            Which::Group(index) => &mut self.groups[usize::from(index)],
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn master_is_its_own_level() {
        let mut levels = Levels::with_groups(8);
        levels.apply(&Command::Gain { level: Which::Master, gain: 0.5 });
        assert_eq!((levels.master.gain, levels.groups[0].gain), (0.5, 1.0));
    }

    #[test]
    fn ramp_is_negated_when_target_is_below_value() {
        let mut levels = Levels::with_groups(8);
        levels.apply(&Command::Fade { level: Which::Group(5), ramp: 0.25, target: 0.0 });
        assert_eq!((levels.groups[5].ramp, levels.groups[5].target), (-0.25, 0.0));
    }

    #[test]
    fn tick_scales_channels_by_master() {
        let mut levels = Levels::with_groups(8);
        levels.apply(&Command::Gain { level: Which::Master, gain: 0.5 });
        levels.tick();
        assert_eq!((levels.master.out, levels.groups[0].out), (0.5, 0.5));
    }

    #[test]
    fn reset_restores_full_level() {
        let mut levels = Levels::with_groups(8);
        levels.apply(&Command::Fade { level: Which::Group(2), ramp: 0.25, target: 0.0 });
        levels.tick();
        levels.apply(&Command::ResetLevel(Which::Group(2)));
        assert_eq!((levels.groups[2].value(), levels.groups[2].ramp), (1.0, 0.0));
    }
}
