//! One sound being played: what it is tagged with, how loud and where it plays, its pitch, and where it is in its life.

use super::command::Update;

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum State {
    /// Started this frame; its voice has not begun yet.
    Starting,
    Playing,
    /// Asked to stop; its voice gets the key-off in the next step.
    Stopping,
    /// Its voice is in the release.
    Released,
    /// Over; its channel goes back to the free list.
    Done,
}

#[derive(Clone, Copy)]
pub struct Sound {
    pub state: State,
    /// Driver steps since the start.
    pub age: u32,
    /// Steps after which the sound stops by itself; 0 for no limit.
    pub lifetime: u32,
    /// Steps during which the same sample does not start again.
    pub recent: u8,
    pub id: u32,
    pub flagged: bool,
    /// The level group the sound plays in.
    pub group: u8,
    pub tags: [u8; 4],
    pub priority: u8,
    pub invert_left: bool,
    /// Positions in -1..1, added up.
    pub pan: f32,
    pub pan_offset: f32,
    /// Gains, 1 for full.
    pub volume: f32,
    pub velocity: f32,
    pub share: f32,
    /// Cents.
    pub note: i16,
    pub pitch: i16,
    pub bend: i16,
    pub bend_up: u16,
    pub bend_down: u16,
    /// Sample rate at no pitch change.
    pub rate: u32,
    /// Sample address.
    pub source: u32,
    /// Output blocks done when the sound started.
    pub started: u32,
}

impl Sound {
    pub const IDLE: Sound = Sound {
        state: State::Done,
        age: 0,
        lifetime: 0,
        recent: 0,
        id: 0,
        flagged: false,
        group: 0,
        tags: [0; 4],
        priority: 0,
        invert_left: false,
        pan: 0.0,
        pan_offset: 0.0,
        volume: 0.0,
        velocity: 0.0,
        share: 0.0,
        note: 0,
        pitch: 0,
        bend: 0,
        bend_up: 0,
        bend_down: 0,
        rate: 0,
        source: 0,
        started: 0,
    };

    pub fn live(&self) -> bool {
        matches!(self.state, State::Starting | State::Playing)
    }

    /// The bend in whole cents of a bend position in -1..1, scaled by the range of its direction.
    pub fn bend_for(&self, position: f64) -> i16 {
        let range = if position < 0.0 { self.bend_down } else { self.bend_up };
        (f64::from(range) * position).trunc() as i16
    }

    pub fn update(&mut self, update: &Update) {
        if let Some(velocity) = update.velocity {
            self.velocity = velocity;
        }
        if let Some((pan, invert_left)) = update.pan {
            self.pan = pan;
            self.invert_left = invert_left;
        }
        if let Some(pitch) = update.pitch {
            self.pitch = pitch;
        }
        if let Some(position) = update.bend {
            self.bend = self.bend_for(position);
        }
        if let Some(share) = update.share {
            self.share = share;
        }
        if let Some(priority) = update.priority {
            self.priority = priority;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn bend_scales_by_the_range_of_its_direction() {
        let sound = Sound { bend_up: 200, bend_down: 100, ..Sound::IDLE };
        assert_eq!(sound.bend_for(1.0), 200);
        assert_eq!(sound.bend_for(-1.0), -100);
        assert_eq!(sound.bend_for(-0.5), -50);
        assert_eq!(sound.bend_for(0.499), 99);
    }
}
