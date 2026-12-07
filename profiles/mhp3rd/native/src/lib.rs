//! yokuma's native code: it starts the program (start.rs) and replaces cuts of
//! the original code, which host/seam enters.

mod frame_list;
mod seam;
mod sound_driver;
mod start;

const COUNT: usize = sound_driver::game::ENTRIES.len() + frame_list::game::ENTRIES.len();
static ENTRIES: [u32; COUNT] = concat(sound_driver::game::ENTRIES, frame_list::game::ENTRIES);

const fn concat(a: &[u32], b: &[u32]) -> [u32; COUNT] {
    let mut out = [0; COUNT];
    let mut i = 0;
    while i < COUNT {
        out[i] = if i < a.len() { a[i] } else { b[i - a.len()] };
        i += 1;
    }
    out
}

/// The entries the native code implements.
#[no_mangle]
pub extern "C" fn native_entries(entries: *mut *const u32) -> usize {
    unsafe { *entries = ENTRIES.as_ptr() };
    COUNT
}

#[no_mangle]
pub extern "C" fn native_enter(entry: u32) {
    if sound_driver::game::ENTRIES.contains(&entry) {
        return sound_driver::game::enter(entry);
    }
    if frame_list::game::ENTRIES.contains(&entry) {
        return frame_list::game::enter(entry);
    }
    panic!("no native code for entry {entry:08x}");
}
