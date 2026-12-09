//! yokuma's native code: it starts the program (start.rs) and replaces cuts of
//! the original code, which host/seam enters.

mod frame_list;
mod glyphs;
mod seam;
mod sound_driver;
mod start;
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
#[no_mangle]
pub extern "C" fn native_entries(entries: *mut *const u32) -> usize {
    unsafe { *entries = ENTRIES.as_ptr() };
    COUNT
}

/// The bundled font, for the host's own interface.
#[no_mangle]
pub extern "C" fn native_font(size: *mut usize) -> *const u8 {
    unsafe { *size = glyphs::FONT.len() };
    glyphs::FONT.as_ptr()
}

#[no_mangle]
pub extern "C" fn native_enter(entry: u32) {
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
