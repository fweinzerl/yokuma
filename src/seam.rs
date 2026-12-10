//! The only way native code reaches the rest of the game: the seam functions of legacy/seam/seam.hpp, and the fibers
//! native code runs on. A call into the original code suspends the fiber; its driver (start.rs, the test bench)
//! carries the call out and resumes the fiber with the result.

// Cuts use the parts they need; the rest stays offered.
#![allow(dead_code)]

use corosensei::stack::DefaultStack;
use corosensei::{Coroutine, CoroutineResult, Yielder};
use std::cell::Cell;
use std::collections::HashMap;

const STACK: usize = 1 << 20;

extern "C" {
    fn seam_arg(i: u32) -> u32;
    fn seam_stack_arg(i: u32) -> u32;
    fn seam_vblank() -> u64;
    fn seam_flips() -> u64;
    fn seam_set_return(v0: u32, v1: u32);
    fn seam_read(address: u32, out: *mut u8, size: u32);
    fn seam_write(address: u32, data: *const u8, size: u32);
    fn seam_ge_run(runs: *const u32, count: u32, jumped: bool);
    fn seam_hud_part(caller: u32) -> u32;
    fn seam_packet_filed(packet: u32, part: u32);
    fn seam_ui_scale() -> u32;
    fn seam_atlas_upload(page: u32, x: u32, y: u32, width: u32, height: u32, pixels: *const u8);
    fn seam_quads(page: u32, quads: *const Quad, count: u32, part: u32);
}

/// A textured rectangle: corners in PSP screen pixels, atlas texel corners normalised, colour as the GE's ABGR.
#[repr(C)]
#[derive(Clone, Copy)]
pub struct Quad {
    pub x0: f32,
    pub y0: f32,
    pub x1: f32,
    pub y1: f32,
    pub u0: f32,
    pub v0: f32,
    pub u1: f32,
    pub v1: f32,
    pub color: u32,
}

/// Argument `i` of the entry: a0-a3, then t0-t3.
pub fn arg(i: u32) -> u32 {
    unsafe { seam_arg(i) }
}

/// Word `i` of the entry's stack arguments: the `i`-th word above its stack pointer.
pub fn stack_arg(i: u32) -> u32 {
    unsafe { seam_stack_arg(i) }
}

/// Return address of the entry's caller.
pub fn caller() -> u32 {
    RUNNING.get().caller.unwrap_or_else(|| fail("the entry has no caller"))
}

/// Vertical blanks since start, to place a report in time.
pub fn vblank() -> u64 {
    unsafe { seam_vblank() }
}

/// Frames presented since start.
pub fn flips() -> u64 {
    unsafe { seam_flips() }
}

pub fn set_return(v0: u32, v1: u32) {
    unsafe { seam_set_return(v0, v1) }
}

/// Calls the game code at `address`; returns (v0, v1).
pub fn call(address: u32, args: &[u32]) -> (u32, u32) {
    suspend(Yield::Call(address, args.to_vec()))
}

/// Runs the game's own code of the entry with its arguments; returns (v0, v1).
pub fn call_original() -> (u32, u32) {
    suspend(Yield::Original)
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

/// The HUD part of the guest call that entered the entry, from the guest stack; 0 outside the HUD.
pub fn hud_part() -> u8 {
    unsafe { seam_hud_part(caller()) as u8 }
}

/// The entry files the GE packet at `packet` for HUD part `part`.
pub fn packet_filed(packet: u32, part: u8) {
    unsafe { seam_packet_filed(packet, part as u32) }
}

/// The renderer's UI scale: how many pixels it draws per PSP pixel of the interface; 1 without a renderer.
pub fn ui_scale() -> u32 {
    unsafe { seam_ui_scale() }
}

/// Writes the `width` x `height` coverage bytes (rows tightly packed) at (`x`, `y`) of atlas page `page`.
pub fn atlas_upload(page: u32, x: u32, y: u32, width: u32, height: u32, pixels: &[u8]) {
    unsafe { seam_atlas_upload(page, x, y, width, height, pixels.as_ptr()) }
}

/// Draws `quads` sampling atlas page `page`, into the render target the GE holds now; left out with the HUD when `part`
/// is not 0.
pub fn quads(page: u32, quads: &[Quad], part: u8) {
    unsafe { seam_quads(page, quads.as_ptr(), quads.len() as u32, part as u32) }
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

pub fn fail(message: &str) -> ! {
    eprintln!("ERROR: seam: {message}");
    std::process::exit(1)
}

/// What a fiber asks its driver for.
pub enum Yield {
    Call(u32, Vec<u32>),
    Original,
    Done,
}

type Co = Coroutine<(u32, u32), Yield, (), DefaultStack>;

#[derive(Clone, Copy)]
struct Running {
    yielder: *const Yielder<(u32, u32), Yield>,
    caller: Option<u32>,
}

thread_local! {
    static RUNNING: Cell<Running> = const { Cell::new(Running { yielder: std::ptr::null(), caller: None }) };
}

fn suspend(ask: Yield) -> (u32, u32) {
    let me = RUNNING.get();
    let back = unsafe { &*me.yielder }.suspend(ask);
    RUNNING.set(me);
    back
}

struct Fiber {
    co: Co,
    entry: u32,
    caller: Option<u32>,
}

/// The native code's calls in flight: per guest thread, the fibers waiting for the original code to return,
/// innermost last.
#[derive(Default)]
pub struct Fibers {
    waiting: HashMap<i32, Vec<Fiber>>,
    idle: Vec<DefaultStack>,
    last: (u32, Option<u32>),
}

impl Fibers {
    /// Runs the native code of `entry` on a fiber of `thread` until it asks for something.
    pub fn enter(&mut self, thread: i32, entry: u32, caller: Option<u32>) -> Yield {
        let stack = self.idle.pop().unwrap_or_else(|| DefaultStack::new(STACK).unwrap_or_else(|e| fail(&format!("no stack: {e}"))));
        let co = Coroutine::with_stack(stack, move |yielder, _| {
            RUNNING.set(Running { yielder, caller });
            crate::enter(entry);
        });
        self.run(thread, Fiber { co, entry, caller }, (0, 0))
    }

    /// Resumes the innermost fiber of `thread` with the results of the call it waits for.
    pub fn resume(&mut self, thread: i32, v0: u32, v1: u32) -> Yield {
        let fiber = self.waiting.get_mut(&thread).and_then(Vec::pop).unwrap_or_else(|| fail("return to native code in a thread with none waiting"));
        self.run(thread, fiber, (v0, v1))
    }

    /// The entry of the fiber that last asked for something.
    pub fn entry(&self) -> u32 {
        self.last.0
    }

    /// The caller of the entry of the fiber that last asked for something.
    pub fn caller(&self) -> Option<u32> {
        self.last.1
    }

    fn run(&mut self, thread: i32, mut fiber: Fiber, input: (u32, u32)) -> Yield {
        self.last = (fiber.entry, fiber.caller);
        match fiber.co.resume(input) {
            CoroutineResult::Yield(ask) => {
                self.waiting.entry(thread).or_default().push(fiber);
                ask
            }
            CoroutineResult::Return(()) => {
                self.idle.push(fiber.co.into_stack());
                Yield::Done
            }
        }
    }
}
