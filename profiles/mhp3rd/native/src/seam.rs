//! The only way native code reaches the rest of the game: the seam functions of host/seam/seam.hpp.

// Cuts use the parts they need; the rest stays offered.
#![allow(dead_code)]

extern "C" {
    fn seam_arg(i: u32) -> u32;
    fn seam_caller() -> u32;
    fn seam_vblank() -> u64;
    fn seam_set_return(v0: u32, v1: u32);
    fn seam_call(address: u32, args: *const u32, count: u32) -> u64;
    fn seam_call_original() -> u64;
    fn seam_read(address: u32, out: *mut u8, size: u32);
    fn seam_write(address: u32, data: *const u8, size: u32);
    fn seam_ge_run(runs: *const u32, count: u32, jumped: bool);
    fn seam_packet_filed(packet: u32);
}

/// Argument `i` of the entry: a0-a3, then t0-t3.
pub fn arg(i: u32) -> u32 {
    unsafe { seam_arg(i) }
}

/// Return address of the entry's caller.
pub fn caller() -> u32 {
    unsafe { seam_caller() }
}

/// Vertical blanks since start, to place a report in time.
pub fn vblank() -> u64 {
    unsafe { seam_vblank() }
}

pub fn set_return(v0: u32, v1: u32) {
    unsafe { seam_set_return(v0, v1) }
}

/// Calls the game code at `address`; returns (v0, v1).
pub fn call(address: u32, args: &[u32]) -> (u32, u32) {
    split(unsafe { seam_call(address, args.as_ptr(), args.len() as u32) })
}

/// Runs the game's own code of the entry with its arguments; returns (v0, v1).
pub fn call_original() -> (u32, u32) {
    split(unsafe { seam_call_original() })
}

pub fn read(address: u32, out: &mut [u8]) {
    unsafe { seam_read(address, out.as_mut_ptr(), out.len() as u32) }
}

pub fn write(address: u32, data: &[u8]) {
    unsafe { seam_write(address, data.as_ptr(), data.len() as u32) }
}

/// Runs `[start, stall]` parts on the GE as one display list; a stall of 0 runs up to END. `jumped`: each part is
/// entered the way a BASE/JUMP pair enters it.
pub fn ge_run(runs: &[[u32; 2]], jumped: bool) {
    unsafe { seam_ge_run(runs.as_ptr().cast(), runs.len() as u32, jumped) }
}

/// The entry files the GE packet at `packet`, for the HUD to tell whose it is from the guest stack.
pub fn packet_filed(packet: u32) {
    unsafe { seam_packet_filed(packet) }
}

pub fn read_u32(address: u32) -> u32 {
    let mut bytes = [0u8; 4];
    read(address, &mut bytes);
    u32::from_le_bytes(bytes)
}

pub fn write_u32(address: u32, value: u32) {
    write(address, &value.to_le_bytes());
}

pub fn read_u8(address: u32) -> u8 {
    let mut byte = [0u8; 1];
    read(address, &mut byte);
    byte[0]
}

fn split(v: u64) -> (u32, u32) {
    (v as u32, (v >> 32) as u32)
}
