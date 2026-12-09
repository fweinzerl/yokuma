#pragma once

#include "psprecomp/function_registration.hpp"
#include "psprecomp/runtime.hpp"

#include <cstdint>
#include <string_view>

// Every entry the native code (profiles/mhp3rd/native) lists runs it instead of the original code. Native code
// reaches the rest of the game only through the seam functions below; MHP3RD_TRACE_SEAM=1 prints each use.
namespace mhp3rd::seam {

// Notes the original functions at the native entries while the recompiled code registers.
void observe_registration(psprecomp::Runtime &runtime, std::uint32_t address, psprecomp::RegisteredFunction function,
    std::string_view name);
void install_native_code(psprecomp::Runtime &runtime);

// The glyph atlas the native code packs: square pages of 8-bit coverage, at most kAtlasMaxPages.
inline constexpr std::uint32_t kAtlasPageSize = 2048;
inline constexpr std::uint32_t kAtlasMaxPages = 4;

} // namespace mhp3rd::seam

// The seam as the native code sees it. Each runs on the fiber of the entry the native code was called through.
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
// Return address of the entry's caller.
std::uint32_t seam_caller();
// Vertical blanks since start, to place a report in time.
std::uint64_t seam_vblank();
// Frames presented since start.
std::uint64_t seam_flips();
void seam_set_return(std::uint32_t v0, std::uint32_t v1);
// Calls the original code at address with up to 8 arguments; returns v1:v0.
std::uint64_t seam_call(std::uint32_t address, const std::uint32_t *args, std::uint32_t count);
// Runs the original code of this entry with the entry's own arguments; returns v1:v0. Fails for code that
// profiles/mhp3rd/native/replaced.json left out of the build.
std::uint64_t seam_call_original();
void seam_read(std::uint32_t address, std::uint8_t *out, std::uint32_t size);
void seam_write(std::uint32_t address, const std::uint8_t *in, std::uint32_t size);
// Runs `count` pairs of start and stall address (0: up to END) on the GE as one display list; `jumped`: each is
// entered the way a BASE/JUMP pair enters it.
void seam_ge_run(const std::uint32_t *runs, std::uint32_t count, bool jumped);
// The HUD part (hud::Part, 0 outside the HUD) of the guest call that entered the entry, from the guest stack.
std::uint32_t seam_hud_part();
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
