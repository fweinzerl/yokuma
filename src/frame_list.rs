//! The frame list: gathers a frame's draws by layer while the game's code runs the frame, and ends each frame.

pub mod game;

use crate::seam::Quad;
use std::sync::Mutex;

/// What a frame draws: GE commands the game wrote as `[start, end]`, or textured quads of an atlas page and their group.
enum Part {
    Packet([u32; 2]),
    Quads(u32, u8, Vec<Quad>),
}

/// A part drawn in `layer`.
struct Item {
    layer: u8,
    part: Part,
}

/// The draws of the frame being gathered, in the order they came.
static ITEMS: Mutex<Vec<Item>> = Mutex::new(Vec::new());

fn file(layer: u8, part: Part) {
    ITEMS.lock().unwrap().push(Item { layer, part });
}

/// Files `quads` sampling atlas page `page` into `layer`; the renderer leaves them out with the HUD when `group` is not 0.
pub fn file_quads(layer: u8, page: u32, group: u8, quads: Vec<Quad>) {
    file(layer, Part::Quads(page, group, quads));
}

/// Files the GE commands `[start, end]` into `layer`.
pub fn file_packet(layer: u8, packet: [u32; 2]) {
    file(layer, Part::Packet(packet));
}

/// The frame's parts in drawing order: by layer, each layer in the order it was filled. The next frame starts empty.
fn take() -> Vec<Part> {
    let mut items = ITEMS.lock().unwrap();
    items.sort_by_key(|item| item.layer);
    items.drain(..).map(|item| item.part).collect()
}

/// The end of a frame: shows the last one drawn, waits for the next to start and draws this one.
fn frame() {
    game::end_frame();
    game::flip();
    game::wait();
    game::next_buffer();
    game::draw(take());
}
