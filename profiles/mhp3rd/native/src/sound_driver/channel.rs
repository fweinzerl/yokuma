//! Starting sounds, stopping and updating the ones a command matches, and the step's pass over the active sounds.

use super::command::{Filter, Play, Update};
use super::output;
use super::pending::Key;
use super::sound::State;
use super::Driver;

#[derive(Clone, Copy)]
pub enum Action<'a> {
    Stop { at_once: bool },
    Update(&'a Update),
}

/// Applies `action` to the active sounds `filter` matches; false if a matched sound outranks the command.
pub fn apply(driver: &mut Driver, filter: &Filter, action: Action) -> bool {
    let mut result = true;
    for index in driver.channels.active() {
        let sound = &mut driver.channels.sounds[index];
        if !filter.matches(sound) {
            continue;
        }
        if filter.priority < sound.priority {
            result = false;
            continue;
        }
        match action {
            Action::Stop { at_once: false } if sound.state != State::Starting => sound.state = State::Stopping,
            Action::Stop { .. } => driver.stop_now(index),
            Action::Update(update) => sound.update(update),
        }
    }
    result
}

/// Starts a sound unless one started recently on the same sample or a matching sound outranks it.
pub fn play(driver: &mut Driver, play: &Play) {
    let source = play.sound.source;
    if driver.channels.active().into_iter().any(|i| driver.channels.sounds[i].source == source && driver.channels.sounds[i].recent != 0) {
        return;
    }
    let allowed = if play.limit == 0 {
        !play.ranked || apply(driver, &play.filter, Action::Stop { at_once: false })
    } else {
        make_room(driver, play)
    };
    driver.channels.release_done();
    if allowed {
        start(driver, play);
    }
}

/// Stops live matching sounds until one more stays within the limit, the lowest priority first and of those the oldest;
/// false if one outranks a ranked play.
fn make_room(driver: &mut Driver, play: &Play) -> bool {
    let excess = (count(driver, &play.filter, true) + 1).saturating_sub(u32::from(play.limit));
    for _ in 0..excess {
        let sounds = &driver.channels.sounds;
        let victim = driver
            .channels
            .active()
            .into_iter()
            .filter(|&i| sounds[i].live() && play.filter.matches(&sounds[i]))
            .min_by_key(|&i| (sounds[i].priority, std::cmp::Reverse(sounds[i].age)));
        let Some(victim) = victim else {
            break;
        };
        if play.ranked && play.filter.priority < sounds[victim].priority {
            return false;
        }
        if sounds[victim].state == State::Starting {
            driver.stop_now(victim);
        } else {
            driver.channels.sounds[victim].state = State::Stopping;
        }
    }
    true
}

/// Starts `play` on the first free channel.
fn start(driver: &mut Driver, play: &Play) {
    let Some(index) = driver.channels.take() else {
        eprintln!("WARNING: sound_driver: no free channel, command ignored");
        return;
    };
    driver.channels.sounds[index] = play.sound;
    driver.pending[index].envelope = Some(play.envelope);
    run_output(driver, index);
    driver.pending[index].key = Some(Key::On { source: play.sound.source, size: play.size });
    driver.channels.sounds[index].started = driver.blocks;
}

/// Leaves a sound's volume and step for its voice.
fn run_output(driver: &mut Driver, index: usize) {
    let level = driver.levels.groups[usize::from(driver.channels.sounds[index].group)].out;
    let (step, volume) = output::output(&driver.channels.sounds[index], level, driver.levels.mono);
    driver.pending[index].step = Some(step);
    driver.pending[index].volume = Some(volume);
}

/// The step's pass over the active sounds: ages them, lets new ones begin, stops expired ones and frees ended ones.
pub fn tick(driver: &mut Driver) {
    let (frame, ended) = (driver.blocks, driver.ended);
    for index in driver.channels.active() {
        let sound = &mut driver.channels.sounds[index];
        sound.age = sound.age.wrapping_add(1);
        sound.recent = sound.recent.saturating_sub(1);
        let state = sound.state;
        if state == State::Starting {
            if sound.started != frame {
                sound.state = State::Playing;
            }
            continue;
        }
        if state != State::Done {
            run_output(driver, index);
        }
        let sound = &mut driver.channels.sounds[index];
        if sound.lifetime != 0 && sound.lifetime < sound.age {
            sound.state = State::Stopping;
        }
        if sound.state == State::Stopping {
            driver.pending[index].key = Some(Key::Off);
            driver.channels.sounds[index].state = State::Released;
        }
        if (1u32 << index) & ended != 0 {
            driver.stop_now(index);
        }
    }
    driver.channels.release_done();
}

/// Number of active sounds `filter` matches, only live ones if `live`.
pub fn count(driver: &Driver, filter: &Filter, live: bool) -> u32 {
    let sounds = &driver.channels.sounds;
    driver.channels.active().into_iter().filter(|&i| (!live || sounds[i].live()) && filter.matches(&sounds[i])).count() as u32
}
