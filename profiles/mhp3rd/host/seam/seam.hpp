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

} // namespace mhp3rd::seam

// The seam as the native code sees it. Each runs on the fiber of the entry the native code was called through.
extern "C" {
// Argument i of the entry: a0-a3, then t0-t3.
std::uint32_t seam_arg(std::uint32_t i);
// Return address of the entry's caller.
std::uint32_t seam_caller();
// Vertical blanks since start, to place a report in time.
std::uint64_t seam_vblank();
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
// The entry files the GE packet at `packet` (its length in a2): the HUD tells from the guest stack whose it is.
void seam_packet_filed(std::uint32_t packet);
}
