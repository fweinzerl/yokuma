//! What the driver can be asked to do.

use super::envelope::Shape;
use super::reverb::Room;
use super::sound::Sound;

pub enum Command {
    Play(Play),
    /// Stops the matching sounds: through their release, or at once.
    Stop { filter: Filter, at_once: bool },
    Update { filter: Filter, update: Update },
    Effects(Effects),
    /// Mixes every sound to the middle.
    Mono(bool),
    Gain { level: Level, gain: f32 },
    /// Moves the level by `ramp` per step until it reaches `target`.
    Fade { level: Level, ramp: f32, target: f32 },
    ResetLevel(Level),
    /// Takes its place in the queue and does nothing.
    Ignored,
}

#[derive(Clone, Copy)]
pub enum Level {
    Master,
    Group(u8),
}

pub struct Play {
    pub filter: Filter,
    /// Whether matching sounds of a higher priority keep this one from starting.
    pub ranked: bool,
    /// Most matching sounds that may play at once; 0 for no limit.
    pub limit: u8,
    pub size: u32,
    pub envelope: Shape,
    pub sound: Sound,
}

/// The reverb over the whole mix.
#[derive(Clone, Copy)]
pub struct Effects {
    pub room: Option<Room>,
    /// Reverb volume, 1 for full.
    pub volume: f32,
    pub dry: bool,
    pub wet: bool,
}

impl Effects {
    pub const OFF: Effects = Effects { room: None, volume: 0.0, dry: true, wet: false };
}

/// The parameters an update changes in the matching sounds.
pub struct Update {
    pub velocity: Option<f32>,
    /// Pan and whether the left channel plays inverted.
    pub pan: Option<(f32, bool)>,
    pub pitch: Option<i16>,
    /// Bend position in -1..1.
    pub bend: Option<f64>,
    pub share: Option<f32>,
    pub priority: Option<u8>,
}

/// Which sounds a command applies to: every given field must agree.
pub struct Filter {
    pub flagged: Option<bool>,
    pub group: Option<u8>,
    pub tags: [Option<u8>; 4],
    pub id: Option<u32>,
    /// Matching sounds of a higher priority are left alone.
    pub priority: u8,
}

impl Filter {
    pub fn matches(&self, sound: &Sound) -> bool {
        self.flagged.is_none_or(|flagged| flagged == sound.flagged)
            && self.group.is_none_or(|group| group == sound.group)
            && self.tags.iter().zip(sound.tags).all(|(want, tag)| want.is_none_or(|want| want == tag))
            && self.id.is_none_or(|id| id == sound.id)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sound(flagged: bool, group: u8, tags: [u8; 4], id: u32) -> Sound {
        Sound { flagged, group, tags, id, ..Sound::IDLE }
    }

    fn filter(flagged: Option<bool>, group: Option<u8>, tags: [Option<u8>; 4], id: Option<u32>) -> Filter {
        Filter { flagged, group, tags, id, priority: 0 }
    }

    #[test]
    fn filter_compares_only_the_given_fields() {
        let tagged = filter(None, None, [Some(5), None, None, None], None);
        assert!(tagged.matches(&sound(false, 0, [5, 1, 2, 3], 9)));
        assert!(!tagged.matches(&sound(false, 0, [6, 1, 2, 3], 9)));
        let by_id = filter(None, None, [None; 4], Some(9));
        assert!(by_id.matches(&sound(false, 0, [0; 4], 9)));
        assert!(!by_id.matches(&sound(false, 0, [0; 4], 8)));
        assert!(filter(None, None, [None; 4], None).matches(&sound(true, 3, [7; 4], 1)));
    }

    #[test]
    fn flag_and_group_filters() {
        let flagged = filter(Some(true), None, [None; 4], None);
        assert!(flagged.matches(&sound(true, 3, [0; 4], 0)));
        assert!(!flagged.matches(&sound(false, 3, [0; 4], 0)));
        let both = filter(Some(false), Some(3), [None; 4], None);
        assert!(both.matches(&sound(false, 3, [0; 4], 0)));
        assert!(!both.matches(&sound(true, 3, [0; 4], 0)));
        let group = filter(None, Some(3), [None; 4], None);
        assert!(group.matches(&sound(true, 3, [0; 4], 0)));
        assert!(!group.matches(&sound(false, 4, [0; 4], 0)));
    }
}
