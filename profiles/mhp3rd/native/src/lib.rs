//! Native replacements of cuts of the original code, called by host/seam.

mod seam;
mod sound_driver;

use std::ffi::{c_char, CStr};

/// The entries the native code of `cut` implements; none for an unknown cut.
#[no_mangle]
pub extern "C" fn native_entries(cut: *const c_char, entries: *mut *const u32) -> usize {
    let list: &[u32] = match unsafe { CStr::from_ptr(cut) }.to_bytes() {
        b"sound_driver" => sound_driver::ENTRIES,
        _ => &[],
    };
    unsafe { *entries = list.as_ptr() };
    list.len()
}

#[no_mangle]
pub extern "C" fn native_enter(entry: u32) {
    if sound_driver::ENTRIES.contains(&entry) {
        return sound_driver::enter(entry);
    }
    panic!("no native code for entry {entry:08x}");
}
