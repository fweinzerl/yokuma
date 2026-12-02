//! The only way native code reaches the rest of the game: the seam functions of host/seam/seam.hpp.

// Cuts use the parts they need; the rest stays offered.
#![allow(dead_code)]

extern "C" {
    fn seam_arg(i: u32) -> u32;
    fn seam_set_return(v0: u32, v1: u32);
    fn seam_call(address: u32, args: *const u32, count: u32) -> u64;
    fn seam_call_original() -> u64;
    fn seam_read(address: u32, out: *mut u8, size: u32);
    fn seam_write(address: u32, data: *const u8, size: u32);
}

/// Argument `i` of the entry: a0-a3, then t0-t3.
pub fn arg(i: u32) -> u32 {
    unsafe { seam_arg(i) }
}

pub fn set_return(v0: u32, v1: u32) {
    unsafe { seam_set_return(v0, v1) }
}

/// Calls the original code at `address`; returns (v0, v1).
pub fn call(address: u32, args: &[u32]) -> (u32, u32) {
    split(unsafe { seam_call(address, args.as_ptr(), args.len() as u32) })
}

/// Runs the entry's original code with the entry's own arguments; returns (v0, v1).
pub fn call_original() -> (u32, u32) {
    split(unsafe { seam_call_original() })
}

pub fn read(address: u32, out: &mut [u8]) {
    unsafe { seam_read(address, out.as_mut_ptr(), out.len() as u32) }
}

pub fn write(address: u32, data: &[u8]) {
    unsafe { seam_write(address, data.as_ptr(), data.len() as u32) }
}

fn split(v: u64) -> (u32, u32) {
    (v as u32, (v >> 32) as u32)
}
