//! The 32 channels, each a voice and the sound it plays, and the two lists over them: free ones, taken in order, and active ones.

use super::sound::{Sound, State};
use super::voice::Voice;
use std::collections::VecDeque;

pub const CHANNELS: usize = 32;

pub struct Channels {
    pub voices: [Voice; CHANNELS],
    pub sounds: [Sound; CHANNELS],
    free: VecDeque<usize>,
    active: Vec<usize>,
}

impl Channels {
    pub const fn new() -> Self {
        Channels { voices: [Voice::new(); CHANNELS], sounds: [Sound::IDLE; CHANNELS], free: VecDeque::new(), active: Vec::new() }
    }

    /// All channels free, in index order.
    pub fn reset(&mut self) {
        *self = Channels::new();
        self.free = (0..CHANNELS).collect();
    }

    /// Moves the first free channel to the end of the active list.
    pub fn take(&mut self) -> Option<usize> {
        let index = self.free.pop_front()?;
        self.active.push(index);
        Some(index)
    }

    pub fn active(&self) -> Vec<usize> {
        self.active.clone()
    }

    pub fn free(&self) -> Vec<usize> {
        self.free.iter().copied().collect()
    }

    /// Moves the active channels whose sound is done to the free list.
    pub fn release_done(&mut self) {
        let sounds = &self.sounds;
        let free = &mut self.free;
        self.active.retain(|&index| {
            if sounds[index].state != State::Done {
                return true;
            }
            free.push_back(index);
            false
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn take_runs_out_after_all_channels() {
        let mut channels = Channels::new();
        channels.reset();
        for expected in 0..CHANNELS {
            assert_eq!(channels.take(), Some(expected));
        }
        assert_eq!(channels.take(), None);
    }

    #[test]
    fn released_channel_is_taken_last() {
        let mut channels = Channels::new();
        channels.reset();
        for _ in 0..CHANNELS {
            channels.sounds[channels.take().unwrap()].state = State::Playing;
        }
        channels.sounds[5].state = State::Done;
        channels.release_done();
        assert_eq!(channels.take(), Some(5));
        assert_eq!(channels.take(), None);
    }
}
