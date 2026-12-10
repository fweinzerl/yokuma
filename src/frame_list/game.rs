//! The game's side of the frame list: its entries, its list object in guest memory, the GE packets the game's code
//! files into buckets and the game code a frame calls. Everything that only keeps the original code working lives
//! here; it shrinks as that code becomes native.

use super::Part;
use crate::seam;
use crate::seam::{read_u32, read_u8, write_u32};

pub const ENTRIES: &[u32] = &[SETUP, VBLANK_SETUP, VBLANK, WAIT, FRAME, FILE_PACKET, COPY_PACKET];

/// Sets the display up and starts the first list.
const SETUP: u32 = 0x08876538;
/// Registers VBLANK.
const VBLANK_SETUP: u32 = 0x08876684;
const VBLANK: u32 = 0x0887669c;
/// The frame's code waits for the next frame to start.
const WAIT: u32 = 0x0887673c;
/// The end of a frame, which the main loop calls: flips, waits and draws the frame.
const FRAME: u32 = 0x0887678c;
/// Files a packet the caller wrote (a0 the list object, a1 the packet, a2 its words, a3 the bucket).
const FILE_PACKET: u32 = 0x08876874;
/// Copies a packet into the list's buffer and files it; v0 1 when done, 0 when the bucket or the room is lacking.
const COPY_PACKET: u32 = 0x088768d0;

/// The list object's buffer index, which the game reads too.
const INDEX: u32 = 0;
/// The list object's write cursor into its current buffer, which the game's packet writers move on.
const CURSOR: u32 = 0x70194;
/// The list object's first buffer; the second follows it.
const BUFFERS: u32 = 0x194;
const BUFFER_BYTES: u32 = 0x38000;
/// The words a buffer holds before COPY_PACKET refuses.
const BUFFER_WORDS: u32 = 0xdfff;
/// A byte of the list object: the frame is not flipped while it is set.
const NO_FLIP: u32 = 0x7019c;
const BUCKETS: u32 = 20;
/// Words at a packet's end the original links buckets with: the writers leave them free.
const LINK_WORDS: u32 = 2;

/// The game's GE lists: the display's state at start, each buffer's clear (48 bytes apart) and the frame's end.
const SETUP_LIST: u32 = 0x089cfd34;
const CLEAR_LISTS: u32 = 0x089d0080;
const CLEAR_LIST_BYTES: u32 = 48;
const END_LIST: u32 = 0x089cfd2c;

/// The game object: what VBLANK and FRAME read from it.
const GAME: u32 = 0x09fc8be8;
const GAME_FLAGS: u32 = 0x014fa824;
const MAIN_THREAD: u32 = 0x01501ab0;
/// The vblanks the last frame started after, which the game reads.
const STARTED_AFTER: u32 = 0x08ab365c;
/// Set at every vblank no frame starts at; the movie player waits for it.
const IDLE_VBLANK: u32 = 0x08ab3658;

/// The game code a frame calls, with the pointer each reads its object from.
const FRAME_START: u32 = 0x088e8334;
const BEFORE_FLIP: [[u32; 2]; 1] = [[0x088a46b4, 0x09fbe760]];
const WHEN_FLAGGED: [[u32; 2]; 3] = [[0x088a0d88, 0x09fbe758], [0x088c3518, 0x09fbe8d4], [0x0888bee8, 0x08abae00]];
const AFTER_FLAGGED: [[u32; 2]; 1] = [[0x08890a08, 0x09fbc940]];
/// Picks the framebuffer to show (a0 the object at the pointer, a1 1 for the second buffer).
const FRAMEBUFFER: [u32; 2] = [0x088f2424, 0x09ff1dd0];
const REGISTER_VBLANK: u32 = 0x08804698;

/// Firmware stubs.
const SET_MODE: u32 = 0x089659c0;
const SET_FRAME_BUF: u32 = 0x089659c8;
const SLEEP: u32 = 0x089658b8;
const WAKEUP: u32 = 0x089657b8;
const SCREEN: [u32; 3] = [0, 480, 272];
const FRAME_BUF_WIDTH: u32 = 512;
/// sceDisplaySetFrameBuf's pixel format and sync mode, as the game passes them.
const PIXEL_FORMAT: u32 = 0;
const SYNC: u32 = 1;

/// The list object, which of its buffers the game fills and the pace frames start at. One process has one list
/// object.
struct List {
    object: u32,
    index: u32,
    /// Vblanks since the last frame started.
    vblanks: u32,
    /// A frame has started and its code has not yet waited for the next.
    running: bool,
}

static LIST: std::sync::Mutex<List> = std::sync::Mutex::new(List { object: 0, index: 0, vblanks: 0, running: false });

pub fn enter(entry: u32) {
    match entry {
        SETUP => setup(seam::arg(0)),
        VBLANK_SETUP => {
            let (v0, v1) = seam::call(REGISTER_VBLANK, &[0, VBLANK, 0]);
            seam::set_return(v0, v1);
        }
        VBLANK => vblank(),
        WAIT => wait(),
        FRAME => {
            check_object(seam::arg(0));
            super::frame();
        }
        FILE_PACKET => {
            check_object(seam::arg(0));
            file(seam::arg(1), seam::arg(2), seam::arg(3));
        }
        COPY_PACKET => {
            check_object(seam::arg(0));
            let done = copy(seam::arg(1), seam::arg(2), seam::arg(3));
            seam::set_return(done as u32, 0);
        }
        _ => fail(&format!("no native code for entry {entry:08x}")),
    }
}

fn fail(message: &str) -> ! {
    eprintln!("ERROR: frame_list: {message}");
    std::process::exit(1)
}

fn check_object(object: u32) {
    let known = LIST.lock().unwrap().object;
    if object != known {
        fail(&format!("a packet for the list object {object:08x}, not {known:08x}"));
    }
}

fn setup(object: u32) {
    seam::call(SET_MODE, &SCREEN);
    *LIST.lock().unwrap() = List { object, index: 0, vblanks: 0, running: false };
    write_u32(object + INDEX, 0);
    seam::ge_run(&[[SETUP_LIST, 0]], false);
    next_buffer();
    seam::write(object + NO_FLIP, &[0]);
}

/// Hands the game the other buffer to fill and clears it on the GE.
pub(super) fn next_buffer() {
    let (object, index) = {
        let mut list = LIST.lock().unwrap();
        list.index ^= 1;
        (list.object, list.index)
    };
    write_u32(object + INDEX, index);
    seam::ge_run(&[[CLEAR_LISTS + index * CLEAR_LIST_BYTES, 0]], false);
    write_u32(object + CURSOR, object + BUFFERS + index * BUFFER_BYTES);
}

/// A frame starts at every second vblank, once the last has waited.
fn vblank() {
    let vblanks = {
        let mut list = LIST.lock().unwrap();
        list.vblanks += 1;
        if list.vblanks < 2 || list.running {
            drop(list);
            write_u32(IDLE_VBLANK, 1);
            return;
        }
        list.running = true;
        std::mem::take(&mut list.vblanks)
    };
    write_u32(STARTED_AFTER, vblanks);
    seam::call(FRAME_START, &[read_u32(GAME), vblanks]);
    let (v0, v1) = seam::call(WAKEUP, &[read_u32(read_u32(GAME) + MAIN_THREAD)]);
    seam::set_return(v0, v1);
}

/// The frame's code waits for the next frame to start.
pub(super) fn wait() {
    LIST.lock().unwrap().running = false;
    let (v0, v1) = seam::call(SLEEP, &[]);
    seam::set_return(v0, v1);
}

fn call_each(calls: &[[u32; 2]]) {
    for [function, object] in calls {
        seam::call(*function, &[read_u32(*object)]);
    }
}

/// The game's code at a frame's end.
pub(super) fn end_frame() {
    call_each(&BEFORE_FLIP);
    if read_u32(read_u32(GAME) + GAME_FLAGS) & 1 != 0 {
        call_each(&WHEN_FLAGGED);
    }
    call_each(&AFTER_FLAGGED);
}

/// Shows the buffer drawn last, unless the game holds the picture.
pub(super) fn flip() {
    let (object, index) = {
        let list = LIST.lock().unwrap();
        (list.object, list.index)
    };
    if read_u8(object + NO_FLIP) == 0 {
        let (framebuffer, _) = seam::call(FRAMEBUFFER[0], &[read_u32(FRAMEBUFFER[1]), (index != 0) as u32]);
        seam::call(SET_FRAME_BUF, &[framebuffer, FRAME_BUF_WIDTH, PIXEL_FORMAT, SYNC]);
    }
}

/// Draws the frame's parts and the game's end of a frame; consecutive GE packets run as one list.
pub(super) fn draw(parts: Vec<Part>) {
    let mut run = Vec::new();
    for part in parts {
        match part {
            Part::Packet(packet) => run.push(packet),
            Part::Quads(page, group, quads) => {
                if !run.is_empty() {
                    seam::ge_run(&run, true);
                    run.clear();
                }
                seam::quads(page, &quads, group);
            }
        }
    }
    run.push([END_LIST, 0]);
    seam::ge_run(&run, true);
}

/// The HUD part packets are filed with while `filed_as` runs, instead of the one the guest's call stack gives.
static FILED_AS: std::sync::Mutex<Option<u8>> = std::sync::Mutex::new(None);

/// Runs `f`, whose packets belong to HUD part `part`.
pub fn filed_as<R>(part: u8, f: impl FnOnce() -> R) -> R {
    *FILED_AS.lock().unwrap() = Some(part);
    let result = f();
    *FILED_AS.lock().unwrap() = None;
    result
}

fn file(packet: u32, words: u32, bucket: u32) {
    if bucket >= BUCKETS || (words as i32) < LINK_WORDS as i32 {
        fail(&format!("packet {packet:08x} of {} words into bucket {bucket}", words as i32));
    }
    let part = (*FILED_AS.lock().unwrap()).unwrap_or_else(seam::hud_part);
    seam::packet_filed(packet, part);
    super::file(bucket as u8, Part::Packet([packet, packet + 4 * (words - LINK_WORDS)]));
}

fn copy(source: u32, words: u32, bucket: u32) -> bool {
    if bucket >= BUCKETS {
        return false;
    }
    let (object, index) = {
        let list = LIST.lock().unwrap();
        (list.object, list.index)
    };
    let cursor = read_u32(object + CURSOR);
    let used = (cursor.wrapping_sub(object + BUFFERS + index * BUFFER_BYTES) as i32 >> 2) as u32;
    if used.wrapping_add(words) > BUFFER_WORDS {
        return false;
    }
    if (words as i32) > 0 {
        let mut bytes = vec![0u8; 4 * words as usize];
        seam::read(source, &mut bytes);
        seam::write(cursor, &bytes);
        write_u32(object + CURSOR, cursor + 4 * words);
    }
    file(cursor, words, bucket);
    true
}
