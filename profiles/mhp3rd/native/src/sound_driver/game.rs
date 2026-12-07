//! The game's side of the driver: its entries, its memory, its command layout and its units. The only place that knows
//! them; everything is converted to the driver's own types here.

use super::channel;
use super::command::{Command, Effects, Filter, Level, Play, Update};
use super::envelope::{Rate, Shape};
use super::reverb;
use super::sound::{Sound, State};
use super::{Driver, DRIVER};
use crate::seam;
use std::sync::atomic::{AtomicU32, Ordering::Relaxed};

pub const ENTRIES: &[u32] = &[INTAKE, MIXER_INIT, DRIVER_INIT, QUERY, OUTPUT, DRIVER_STEP];

const INTAKE: u32 = 0x0889b210;
const MIXER_INIT: u32 = 0x08866ba8;
const DRIVER_INIT: u32 = 0x0889d3b8;
const QUERY: u32 = 0x0889b3d0;
const OUTPUT: u32 = 0x088f1568;
const DRIVER_STEP: u32 = 0x0889c440;

const MIXER_ON: u32 = 0x08a227e0;
const OUTPUT_FLAG: u32 = 0x09ff1578;
const OUTPUT_GATE: u32 = 0x09ff1590;
const PAUSE: u32 = 0x09ff158c;
const PAUSE_DELAY: u32 = 0x089f39b4;
const SLEEP: u32 = 0x089657b0;
const AUDIO_OUTPUT: u32 = 0x08811e04;
const CHANNEL: u32 = 0x09ff1588;
const BUFFERS: u32 = 0x09ff15c0;
const BUFFER_SIZE: u32 = 1024;
const FULL_VOLUME: u32 = 0x8000;

const MIXER_INIT_FAILED: u32 = 0x80000017;

const STATUS: u32 = 0x20000001;
const COUNT: u32 = 0x20000002;

/// Queued commands whose meaning no recording has shown yet.
const UNKNOWN: [u32; 3] = [0x10000004, 0x10000006, 0x1000000d];

/// The level group in a group byte.
const GROUP: u8 = 0x1f;
const MASTER: u8 = 0xff;
const NO_TAG: u8 = 0xff;
/// Unranked stops and updates outrank every sound below the top priorities.
const UNRANKED: u8 = 0x7f;
const NO_REVERB: u32 = 0xffff;

static MIXER_USERS: AtomicU32 = AtomicU32::new(0);
/// Sample addresses in commands are relative to it.
static BASE: AtomicU32 = AtomicU32::new(0);

pub fn enter(entry: u32) {
    match entry {
        INTAKE => intake_entry(),
        MIXER_INIT => mixer_init_entry(),
        DRIVER_INIT => driver_init_entry(),
        QUERY => query_entry(),
        OUTPUT => output_entry(),
        DRIVER_STEP => {
            DRIVER.lock().unwrap().step();
            seam::set_return(0, 0);
        }
        _ => fail(&format!("no native code for entry {entry:08x}")),
    }
}

fn fail(message: &str) -> ! {
    eprintln!("ERROR: sound_driver: {message}");
    std::process::exit(1)
}

fn read_u32(address: u32) -> u32 {
    let mut bytes = [0u8; 4];
    seam::read(address, &mut bytes);
    u32::from_le_bytes(bytes)
}

fn write_u32(address: u32, value: u32) {
    seam::write(address, &value.to_le_bytes());
}

fn read_u8(address: u32) -> u8 {
    let mut byte = [0u8; 1];
    seam::read(address, &mut byte);
    byte[0]
}

/// The output thread, which never returns.
fn output_entry() -> ! {
    let mut buffer = 0;
    loop {
        let gate = read_u32(OUTPUT_GATE);
        if gate != 0 {
            fail(&format!("output thread: the gate at {OUTPUT_GATE:08x} is {gate:08x} at vblank {}, which the driver does not handle", seam::vblank()));
        }
        if read_u32(PAUSE) != 0 {
            seam::call(SLEEP, &[read_u32(PAUSE_DELAY)]);
            continue;
        }
        let block = BUFFERS + buffer * BUFFER_SIZE;
        let mixed = read_u32(MIXER_ON) != 0;
        if mixed {
            let mut out = [0f32; BUFFER_SIZE as usize / 2];
            DRIVER.lock().unwrap().mix(&mut out);
            let bytes: Vec<u8> = out.iter().flat_map(|&sample| (sample.round().clamp(-32768.0, 32767.0) as i16).to_le_bytes()).collect();
            seam::write(block, &bytes);
        }
        if read_u8(OUTPUT_FLAG) & 1 != 0 {
            fail("output thread: the post-mix flag is set, which the driver does not handle");
        }
        DRIVER.lock().unwrap().end_block(mixed);
        buffer ^= 1;
        seam::call(AUDIO_OUTPUT, &[read_u32(CHANNEL), FULL_VOLUME, FULL_VOLUME, block]);
    }
}

/// Argument 1 is the command, argument 2 receives the response's first word.
fn intake_entry() {
    let mut bytes = [0u8; 64];
    seam::read(seam::arg(1), &mut bytes);
    if UNKNOWN.contains(&kind(&bytes)) {
        let hex: String = bytes.iter().map(|b| format!("{b:02x}")).collect();
        fail(&format!("intake: unknown command from caller {:08x} at vblank {}: {hex}", seam::caller(), seam::vblank()));
    }
    let response = intake(&mut DRIVER.lock().unwrap(), &bytes);
    seam::write(seam::arg(2), &response.to_le_bytes());
    seam::set_return(response, 0);
}

/// Queues a command; returns the commands waiting, 0 for commands that are not queued.
fn intake(driver: &mut Driver, bytes: &[u8; 64]) -> u32 {
    if !is_queued(kind(bytes)) {
        return 0;
    }
    driver.push(decode(bytes)) as u32
}

/// Queued commands are 0x10000000-0x1000000d, except 0x10000005.
fn is_queued(kind: u32) -> bool {
    (0x10000000..=0x1000000d).contains(&kind) && kind != 0x10000005
}

/// Turns the mixer on for its first user and counts its users.
fn mixer_init_entry() {
    if MIXER_USERS.load(Relaxed) == 0 {
        if read_u32(MIXER_ON) != 0 {
            eprintln!("WARNING: sound_driver: mixer init: the mixer is on before its first user");
            seam::set_return(MIXER_INIT_FAILED, 0);
            return;
        }
        write_u32(MIXER_ON, 1);
    }
    MIXER_USERS.fetch_add(1, Relaxed);
    seam::set_return(0, 0);
}

/// Answers a query whose tag is the first word of the input.
fn query_entry() {
    let mut input = [0u8; 64];
    seam::read(seam::arg(1), &mut input);
    let out = seam::arg(2);
    let tag = kind(&input);
    let driver = DRIVER.lock().unwrap();
    match tag {
        STATUS => {
            let mask = |indices: Vec<usize>| indices.into_iter().fold(0u32, |m, i| m | 1 << i);
            let (active, free) = (driver.channels.active(), driver.channels.free());
            seam::write(out + 0x10, &[free.len() as u8, active.len() as u8]);
            write_u32(out, 0);
            write_u32(out + 8, mask(free));
            write_u32(out + 12, mask(active));
        }
        COUNT => {
            let count = channel::count(&driver, &filter(&input), false);
            write_u32(out, 0);
            seam::write(out + 0x12, &[count as u8]);
        }
        _ => {
            eprintln!("WARNING: sound_driver: query tag {tag:08x} from caller {:08x} is unknown, answered with 0", seam::caller());
            write_u32(out, 0);
        }
    }
}

/// Argument 0 is the sample base.
fn driver_init_entry() {
    DRIVER.lock().unwrap().reset(usize::from(GROUP) + 1);
    BASE.store(seam::arg(0), Relaxed);
    seam::set_return(0, 0);
}

/// The kind of a 64-byte command or query: its first word.
fn kind(bytes: &[u8; 64]) -> u32 {
    u32::from_le_bytes([bytes[0], bytes[1], bytes[2], bytes[3]])
}

/// A 0-127 value as a gain, 1 at 127.
fn unit(value: i32) -> f32 {
    value.max(0) as f32 / 127.0
}

/// A 0-127 pan value as a position in -1..1, the middle at 64.
fn position(value: u8) -> f32 {
    (f32::from(value) - 64.0) / 64.0
}

/// The top bit of a pan mode.
fn invert_left(mode: u8) -> bool {
    mode & 0x80 != 0
}

/// A bend wheel position in -0x2000..0x2000 as -1..1.
fn bend(wheel: i16) -> f64 {
    let wheel = f64::from(wheel.clamp(-0x2000, 0x1fff));
    if wheel < 0.0 { wheel / 8192.0 } else { wheel / 8191.0 }
}

fn level(index: u8) -> Option<Level> {
    match index {
        MASTER => Some(Level::Master),
        0..=GROUP => Some(Level::Group(index)),
        _ => {
            eprintln!("WARNING: sound_driver: level index {index:#x} out of range, command ignored");
            None
        }
    }
}

/// The rate field of an ADSR word: the low two bits pick the step, the rest a shift; steps in 1/32768ths of full.
const fn rate(field: u16, increase: bool, exponential: bool) -> Rate {
    let shift = ((field >> 2) & 0x1f) as i32;
    let index = (field & 3) as i32;
    let step = if increase { 7 - index } else { -8 + index };
    let (step, period) = if shift > 11 { (step, 1 << (shift - 11)) } else { (step << (11 - shift), 1) };
    Rate { step: step as f32 / 32768.0, period, exponential }
}

/// The envelope of the two ADSR words.
const fn shape(adsr1: u16, adsr2: u16) -> Shape {
    Shape {
        attack: rate((adsr1 >> 8) & 0x7f, true, adsr1 & 0x8000 != 0),
        // decay has no step field: the shift alone, always an exponential fall
        decay: rate(((adsr1 >> 4) & 0xf) << 2, false, true),
        sustain_level: ((adsr1 & 0xf) + 1) as f32 / 16.0,
        sustain: rate((adsr2 >> 6) & 0x7f, adsr2 & 0x4000 == 0, adsr2 & 0x8000 != 0),
        release: rate((adsr2 & 0x1f) << 2, false, adsr2 & 0x20 != 0),
    }
}

/// The room of a reverb type; none for 0xffff.
fn room(kind: u32) -> Option<reverb::Room> {
    match kind {
        NO_REVERB => None,
        // types 4 and 5 are the ones the recordings show; by ear in big_hunt the hall beat a short room for 4 and a
        // long one for 5
        4 | 5 => Some(reverb::HALL),
        _ => {
            eprintln!("WARNING: sound_driver: reverb type {kind:#x} was never seen, it gets the room of types 4 and 5");
            Some(reverb::HALL)
        }
    }
}

struct Bytes<'a>(&'a [u8; 64]);

impl Bytes<'_> {
    fn u8(&self, at: usize) -> u8 {
        self.0[at]
    }
    fn u16(&self, at: usize) -> u16 {
        u16::from_le_bytes([self.0[at], self.0[at + 1]])
    }
    fn i16(&self, at: usize) -> i16 {
        self.u16(at) as i16
    }
    fn u32(&self, at: usize) -> u32 {
        u32::from_le_bytes([self.0[at], self.0[at + 1], self.0[at + 2], self.0[at + 3]])
    }
    fn bit(&self, mask: u16) -> bool {
        self.u16(8) & mask != 0
    }
    fn when<T>(&self, mask: u16, value: T) -> Option<T> {
        self.bit(mask).then_some(value)
    }
}

fn filter(bytes: &[u8; 64]) -> Filter {
    let b = Bytes(bytes);
    let group = b.u8(0xc) & GROUP;
    let (flagged, group) = if b.bit(0x2) {
        (Some(true), None)
    } else if b.bit(0x8) {
        (Some(false), Some(group))
    } else if b.bit(0x4) {
        (None, Some(group))
    } else {
        (None, None)
    };
    Filter {
        flagged,
        group,
        tags: [b.when(0x10, b.u8(0xd)), b.when(0x20, b.u8(0xe)), b.when(0x40, b.u8(0xf)), b.when(0x80, b.u8(0x1a))],
        id: b.when(0x100, b.u32(0x20)),
        priority: b.u8(0xb),
    }
}

fn decode(bytes: &[u8; 64]) -> Command {
    let b = Bytes(bytes);
    let ranked_filter = || Filter { priority: if b.bit(0x1) { b.u8(0xb) } else { UNRANKED }, ..filter(bytes) };
    let level_command = |make: &dyn Fn(Level) -> Command| level(b.u8(8)).map_or(Command::Ignored, make);
    match b.u32(0) {
        0x10000000 => Command::Play(play(bytes)),
        0x10000001 => Command::Stop { filter: ranked_filter(), at_once: false },
        0x10000002 => Command::Stop { filter: ranked_filter(), at_once: true },
        0x10000003 => Command::Update { filter: ranked_filter(), update: update(&b) },
        0x10000007 => Command::Effects(effects(&b)),
        0x10000008 => Command::Ignored,
        0x10000009 => Command::Mono(b.u8(8) & 1 != 0),
        0x1000000a => level_command(&|level| Command::Gain { level, gain: unit(i32::from(b.u8(9))) }),
        // the step is 16.16 fixed point on the 0-4095 scale, as a magnitude
        0x1000000b => level_command(&|level| Command::Fade { level, ramp: b.u32(12) as i32 as f32 / 65536.0 / 4095.0, target: unit(i32::from(b.u8(16))) }),
        0x1000000c => level_command(&Command::ResetLevel),
        kind => fail(&format!("the driver step does not know command {kind:08x}")),
    }
}

/// Words from byte 8: reverb type, delay, feedback, volume of both channels, dry, wet.
fn effects(b: &Bytes) -> Effects {
    let (delay, feedback) = (b.u32(12), b.u32(16));
    if delay != 0 || feedback != 0 {
        eprintln!("WARNING: sound_driver: reverb delay {delay:#x} and feedback {feedback:#x} have no meaning yet");
    }
    Effects { room: room(b.u32(8)), volume: b.u32(20) as f32 / 4096.0, dry: b.u32(24) != 0, wet: b.u32(28) != 0 }
}

fn play(bytes: &[u8; 64]) -> Play {
    let b = Bytes(bytes);
    let mut sound = Sound {
        state: State::Starting,
        age: 0,
        lifetime: b.u32(0x1c),
        // counts down by 16 per step
        recent: b.u8(0x3c).div_ceil(16),
        id: b.u32(4),
        flagged: b.bit(0x2),
        group: b.u8(0xc) & GROUP,
        tags: [b.u8(0xd), b.when(0x20, b.u8(0xe)).unwrap_or(NO_TAG), b.when(0x40, b.u8(0xf)).unwrap_or(NO_TAG), b.when(0x80, b.u8(0x1a)).unwrap_or(NO_TAG)],
        priority: b.u8(0xb),
        invert_left: invert_left(b.u8(0xa)),
        pan: position(b.u8(0x12)),
        pan_offset: position(b.u8(0x25)),
        volume: unit(i32::from(b.u8(0x24))),
        velocity: unit(i32::from(b.i16(0x10))),
        share: f32::from(b.u8(0x1b)) / 100.0,
        note: b.i16(0x26),
        pitch: b.i16(0x14),
        bend: 0,
        bend_up: b.u16(0x2a),
        bend_down: b.u16(0x28),
        rate: b.u32(0x30),
        source: b.u32(0x34).wrapping_add(BASE.load(Relaxed)),
        started: 0,
    };
    sound.bend = sound.bend_for(bend(b.i16(0x16)));
    Play { filter: filter(bytes), ranked: b.bit(0x1), limit: b.u8(0x18), size: b.u32(0x38), envelope: shape(b.u16(0x2c), b.u16(0x2e)), sound }
}

fn update(b: &Bytes) -> Update {
    let in_range = |at| (0..0x80).contains(&b.i16(at));
    Update {
        velocity: (b.bit(0x200) && in_range(0x10)).then(|| unit(i32::from(b.i16(0x10)))),
        pan: (b.bit(0x400) && in_range(0x12)).then(|| (position(b.u8(0x12)), invert_left(b.u8(0xa)))),
        pitch: b.when(0x800, b.i16(0x14)),
        bend: b.when(0x1000, bend(b.i16(0x16))),
        share: b.when(0x2000, f32::from(b.u8(0x1b)) / 100.0),
        priority: b.when(0x8000, b.u8(0xb)),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn bytes(kind: u32, fields: &[(usize, u8)]) -> [u8; 64] {
        let mut bytes = [0u8; 64];
        bytes[..4].copy_from_slice(&kind.to_le_bytes());
        for &(at, value) in fields {
            bytes[at] = value;
        }
        bytes
    }

    #[test]
    fn queued_commands() {
        assert!(is_queued(0x10000000));
        assert!(is_queued(0x1000000d));
        assert!(!is_queued(0x10000005));
        assert!(!is_queued(0x1000000e));
        assert!(!is_queued(0));
        assert!(!is_queued(0x30000000));
    }

    #[test]
    fn intake_responses() {
        let mut driver = Box::new(Driver::new());
        assert_eq!(intake(&mut driver, &bytes(0, &[])), 0);
        assert_eq!(intake(&mut driver, &bytes(0x10000005, &[])), 0);
        assert_eq!(intake(&mut driver, &bytes(0x10000002, &[])), 1);
        for _ in 1..99 {
            intake(&mut driver, &bytes(0x10000002, &[]));
        }
        assert_eq!(intake(&mut driver, &bytes(0x10000002, &[])), 100);
    }

    #[test]
    fn filter_takes_the_flagged_fields() {
        let f = filter(&bytes(0x10000001, &[(8, 0x18), (9, 0x01), (0xc, 0x23), (0xd, 5), (0x20, 9)]));
        assert_eq!((f.flagged, f.group), (Some(false), Some(3)));
        assert_eq!((f.tags, f.id), ([Some(5), None, None, None], Some(9)));
    }

    #[test]
    fn unranked_stops_take_priority_0x7f() {
        let Command::Stop { filter, at_once } = decode(&bytes(0x10000002, &[(0xb, 3)])) else { panic!() };
        assert_eq!((filter.priority, at_once), (0x7f, true));
        let Command::Stop { filter, at_once } = decode(&bytes(0x10000001, &[(8, 1), (0xb, 3)])) else { panic!() };
        assert_eq!((filter.priority, at_once), (3, false));
    }

    #[test]
    fn update_ignores_out_of_range_velocity_and_pan() {
        let Command::Update { update, .. } = decode(&bytes(0x10000003, &[(9, 0x06), (0x10, 0x80), (0x12, 0x40), (0xa, 0x80)])) else { panic!() };
        assert_eq!(update.velocity, None);
        assert_eq!(update.pan, Some((0.0, true)));
        assert_eq!(update.pitch, None);
    }

    #[test]
    fn play_fills_absent_tags_and_scales_volume() {
        let Command::Play(play) = decode(&bytes(0x10000000, &[(8, 0x22), (0xc, 5), (0xd, 1), (0xe, 2), (0xf, 3), (0x24, 127), (0x3c, 0x11)])) else { panic!() };
        assert!(play.sound.flagged && play.sound.group == 5);
        assert_eq!(play.sound.tags, [1, 2, 0xff, 0xff]);
        assert_eq!((play.sound.volume, play.sound.recent), (1.0, 2));
        assert!(play.sound.state == State::Starting);
    }

    #[test]
    fn bend_wheel_ends_at_full() {
        assert_eq!((bend(0x1fff), bend(0x7fff), bend(-0x2000), bend(-0x1000)), (1.0, 1.0, -1.0, -0.5));
    }

    #[test]
    fn effects_take_volume_from_word_three() {
        let Command::Effects(effects) = decode(&bytes(0x10000007, &[(8, 4), (21, 0x08), (24, 1), (28, 1)])) else { panic!() };
        assert!(effects.room == Some(reverb::HALL));
        assert_eq!((effects.volume, effects.dry, effects.wet), (0.5, true, true));
    }

    #[test]
    fn gain_is_a_fraction_of_127_and_0xff_is_master() {
        let Command::Gain { level: Level::Master, gain } = decode(&bytes(0x1000000a, &[(8, 0xff), (9, 0x40)])) else { panic!() };
        assert_eq!(gain, 64.0 / 127.0);
        assert!(matches!(decode(&bytes(0x1000000a, &[(8, 0x40)])), Command::Ignored));
    }

    #[test]
    fn rate_without_shift_moves_by_full_step() {
        let Rate { step, period, .. } = rate(0, true, false);
        assert_eq!((step, period), (7.0 / 16.0, 1));
    }
}
