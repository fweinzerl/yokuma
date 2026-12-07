//! Native replacements of cuts of the original code, called by host/seam.

mod seam;
mod sound_driver;

/// The entries the native code implements.
#[no_mangle]
pub extern "C" fn native_entries(entries: *mut *const u32) -> usize {
    unsafe { *entries = sound_driver::game::ENTRIES.as_ptr() };
    sound_driver::game::ENTRIES.len()
}

#[no_mangle]
pub extern "C" fn native_enter(entry: u32) {
    if sound_driver::game::ENTRIES.contains(&entry) {
        return sound_driver::game::enter(entry);
    }
    panic!("no native code for entry {entry:08x}");
}
