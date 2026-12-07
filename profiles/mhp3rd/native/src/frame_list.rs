//! The frame list: gathers a frame's draws by layer while the game's code runs the frame, and ends each frame.

pub mod game;

use std::sync::Mutex;

/// GE commands the game wrote, from `start` up to `end`, drawn in `layer`.
struct Packet {
    layer: u8,
    start: u32,
    end: u32,
}

/// The draws of the frame being gathered, in the order they came.
static PACKETS: Mutex<Vec<Packet>> = Mutex::new(Vec::new());

fn file(packet: Packet) {
    PACKETS.lock().unwrap().push(packet);
}

/// The frame's draws as `[start, end]` in drawing order: by layer, each layer in the order it was filled. The next
/// frame starts empty.
fn take() -> Vec<[u32; 2]> {
    let mut packets = PACKETS.lock().unwrap();
    packets.sort_by_key(|packet| packet.layer);
    packets.drain(..).map(|packet| [packet.start, packet.end]).collect()
}

/// The end of a frame: shows the last one drawn, waits for the next to start and draws this one.
fn frame() {
    game::end_frame();
    game::flip();
    game::wait();
    game::next_buffer();
    game::draw(take());
}
