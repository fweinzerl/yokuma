//! The sound driver: carries out queued commands, plays them on 32 voices and mixes them with a reverb.

mod channel;
mod channels;
mod command;
mod envelope;
pub mod game;
mod level;
mod levels;
mod output;
mod pending;
mod reverb;
mod sound;
mod voice;

use crate::seam;
use channel::Action;
use channels::{Channels, CHANNELS};
use command::{Command, Effects};
use levels::Levels;
use pending::Pending;
use sound::State;
use std::collections::VecDeque;
use std::sync::Mutex;

/// Output frames per second.
pub const RATE: u32 = 44100;

struct Driver {
    queue: VecDeque<Command>,
    levels: Levels,
    channels: Channels,
    pending: [Pending; CHANNELS],
    /// Output blocks done.
    blocks: u32,
    /// One bit per voice that was not playing at the end of the last block.
    ended: u32,
    effects: Effects,
    reverb: reverb::Reverb,
}

static DRIVER: Mutex<Driver> = Mutex::new(Driver::new());

impl Driver {
    const fn new() -> Self {
        Driver {
            queue: VecDeque::new(),
            levels: Levels::new(),
            channels: Channels::new(),
            pending: [Pending::NONE; CHANNELS],
            blocks: 0,
            ended: 0,
            effects: Effects::OFF,
            reverb: reverb::Reverb::new(),
        }
    }

    /// Starts over with every channel free and `groups` group levels; the output's count of blocks and which voices
    /// ended outlive it.
    fn reset(&mut self, groups: usize) {
        *self = Driver { levels: Levels::with_groups(groups), blocks: self.blocks, ended: self.ended, ..Driver::new() };
        self.channels.reset();
    }

    /// Queues a command for the next step; returns the commands waiting. Unbounded: a bound would only drop sounds at
    /// busy moments.
    fn push(&mut self, command: Command) -> usize {
        self.queue.push_back(command);
        self.queue.len()
    }

    /// Ends a sound at once: drops its voice's pending changes, stops the voice and marks the sound done.
    fn stop_now(&mut self, index: usize) {
        self.pending[index] = Pending::NONE;
        self.channels.voices[index].stop();
        self.channels.sounds[index].state = State::Done;
    }

    /// One driver step, which carries out every queued command.
    fn step(&mut self) {
        self.levels.tick();
        channel::tick(self);
        while let Some(command) = self.queue.pop_front() {
            match command {
                Command::Play(play) => channel::play(self, &play),
                Command::Stop { filter, at_once } => {
                    channel::apply(self, &filter, Action::Stop { at_once });
                    self.channels.release_done();
                }
                Command::Update { filter, update } => {
                    channel::apply(self, &filter, Action::Update(&update));
                }
                Command::Effects(effects) => {
                    if effects.room != self.effects.room {
                        self.reverb.set(effects.room);
                    }
                    self.effects = effects;
                }
                Command::Ignored => {}
                levels => self.levels.apply(&levels),
            }
        }
    }

    /// Mixes the voices into interleaved stereo `out` on the 16-bit scale.
    fn mix(&mut self, out: &mut [f32]) {
        for (pending, voice) in self.pending.iter_mut().zip(&mut self.channels.voices) {
            pending.apply(voice);
        }
        for voice in self.channels.voices.iter_mut() {
            voice.mix_into(&mut |address, bytes: &mut [u8]| seam::read(address, bytes), out);
        }
        if self.effects.wet {
            self.reverb.process(out, self.effects.volume, self.effects.dry);
        }
    }

    /// Counts a block done and notes which voices are not playing; none unless `mixed`.
    fn end_block(&mut self, mixed: bool) {
        let voices = self.channels.voices.iter().enumerate();
        self.ended = if mixed { voices.filter(|(_, voice)| !voice.playing || voice.reached_end).fold(0, |flags, (index, _)| flags | 1 << index) } else { 0 };
        self.blocks = self.blocks.wrapping_add(1);
    }
}
