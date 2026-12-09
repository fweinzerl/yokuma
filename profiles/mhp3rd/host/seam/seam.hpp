#pragma once

#include "psprecomp/function_registration.hpp"
#include "psprecomp/runtime.hpp"

#include <cstddef>
#include <cstdint>
#include <string_view>

// Every entry the native code (profiles/mhp3rd/native) lists runs it instead of the original code: dispatch pauses
// there and the native code, which drives the run loop, takes over. Native code reaches the rest of the game only
// through the seam functions below; MHP3RD_TRACE_SEAM=1 prints each use.
namespace mhp3rd::seam {

// Why a run returned to the native code.
enum HaltKind : std::uint32_t {
    kHaltNative, // dispatch reached a native entry; value: the entry
    kHaltReturn, // original code called by native code returned
    kHaltExit,   // the game stopped; value: the exit code
};
struct Halt {
    std::uint32_t kind, value;
};

// The entries that run native code; to be set before the recompiled code registers.
void set_entries(const std::uint32_t *entries, std::size_t count);
// The halt a seam handler noted, and the caller of the entry it halted at.
Halt halted();
std::uint32_t caller();
// Sets up the call of original code at address with up to 8 arguments, to be run next; it halts again on return.
void call(std::uint32_t address, const std::uint32_t *args, std::uint32_t count);
// Sets up the original code of `entry` with the entry's own arguments, to be run next.
void call_original(std::uint32_t entry);

// Notes the original functions at the native entries while the recompiled code registers.
void observe_registration(psprecomp::Runtime &runtime, std::uint32_t address, psprecomp::RegisteredFunction function,
    std::string_view name);
void install_native_code(psprecomp::Runtime &runtime);

// The glyph atlas the native code packs: square pages of 8-bit coverage, at most kAtlasMaxPages.
inline constexpr std::uint32_t kAtlasPageSize = 2048;
inline constexpr std::uint32_t kAtlasMaxPages = 4;

} // namespace mhp3rd::seam

// The seam as the native code sees it.
extern "C" {
// A textured rectangle: corners in PSP screen pixels, atlas texel corners normalised, colour as the GE's ABGR.
struct SeamQuad {
    float x0, y0, x1, y1;
    float u0, v0, u1, v1;
    std::uint32_t color;
};
// Argument i of the entry: a0-a3, then t0-t3.
std::uint32_t seam_arg(std::uint32_t i);
// Word i of the entry's stack arguments: the i-th word above its stack pointer.
std::uint32_t seam_stack_arg(std::uint32_t i);
// Vertical blanks since start, to place a report in time.
std::uint64_t seam_vblank();
// Frames presented since start.
std::uint64_t seam_flips();
void seam_set_return(std::uint32_t v0, std::uint32_t v1);
void seam_read(std::uint32_t address, std::uint8_t *out, std::uint32_t size);
void seam_write(std::uint32_t address, const std::uint8_t *in, std::uint32_t size);
// Runs `count` pairs of start and stall address (0: up to END) on the GE as one display list; `jumped`: each is
// entered the way a BASE/JUMP pair enters it.
void seam_ge_run(const std::uint32_t *runs, std::uint32_t count, bool jumped);
// The HUD part (hud::Part, 0 outside the HUD) of the guest call from `caller` that entered the entry, from the guest
// stack.
std::uint32_t seam_hud_part(std::uint32_t caller);
// The entry files the GE packet at `packet` (its length in a2) for HUD part `part`.
void seam_packet_filed(std::uint32_t packet, std::uint32_t part);
// The renderer's UI scale: renderer pixels per PSP pixel of the interface; 1 without a renderer.
std::uint32_t seam_ui_scale();
// Writes the width x height coverage bytes (rows tightly packed) at (x, y) of atlas page `page`.
void seam_atlas_upload(std::uint32_t page, std::uint32_t x, std::uint32_t y, std::uint32_t width, std::uint32_t height,
    const std::uint8_t *pixels);
// Draws quads sampling atlas page `page` into the render target the GE holds now, as through-mode sprites; the
// renderer leaves them out while the HUD is hidden when `part` is not 0.
void seam_quads(std::uint32_t page, const SeamQuad *quads, std::uint32_t count, std::uint32_t part);
}
