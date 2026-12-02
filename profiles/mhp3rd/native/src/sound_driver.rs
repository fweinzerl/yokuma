//! The sound driver (specs/sound_driver.md in the reimplementation notes). Passes every entry on to the original code.

use crate::seam;

pub const ENTRIES: &[u32] = &[
    0x08866ba8, 0x0889b210, 0x0889b3d0, 0x0889c440, 0x0889d3b8, 0x088f1568,
];

pub fn enter(_entry: u32) {
    seam::call_original();
}
