//! yokuma's native code: it starts the program (start.rs) and replaces cuts of
//! the original code, which the loop in start.rs enters.

mod frame_list;
mod glyphs;
pub mod seam;
mod sound_driver;
pub mod start;
mod text;

const COUNT: usize = sound_driver::game::ENTRIES.len() + frame_list::game::ENTRIES.len() + text::game::ENTRIES.len();
static ENTRIES: [u32; COUNT] = concat([sound_driver::game::ENTRIES, frame_list::game::ENTRIES, text::game::ENTRIES]);

const fn concat(parts: [&[u32]; 3]) -> [u32; COUNT] {
    let (mut out, mut n, mut part) = ([0; COUNT], 0, 0);
    while part < parts.len() {
        let mut i = 0;
        while i < parts[part].len() {
            out[n] = parts[part][i];
            n += 1;
            i += 1;
        }
        part += 1;
    }
    out
}

/// The entries the native code implements.
pub fn entries() -> &'static [u32] {
    &ENTRIES
}

/// The bundled font, for the host's own interface.
pub fn font() -> &'static [u8] {
    glyphs::FONT
}

/// Runs the native code of `entry`.
pub fn enter(entry: u32) {
    if sound_driver::game::ENTRIES.contains(&entry) {
        return sound_driver::game::enter(entry);
    }
    if frame_list::game::ENTRIES.contains(&entry) {
        return frame_list::game::enter(entry);
    }
    if text::game::ENTRIES.contains(&entry) {
        return text::game::enter(entry);
    }
    panic!("no native code for entry {entry:08x}");
}
