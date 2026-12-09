// The handlers at the native entries and at kSeamReturnStub pause dispatch; the native code, which drives the run loop
// (profiles/mhp3rd/native/src/start.rs), asks what halted it and answers with the next call.
#include "seam/seam.hpp"

#include "gpu/game_hud.hpp"
#include "hle/hle_common.hpp"
#include "kernel/kernel.hpp"
#include "psprecomp/common.hpp"

#include <cstdlib>
#include <cstring>
#include <iostream>
#include <set>
#include <unordered_map>

namespace mhp3rd::seam {
namespace {

struct Seam {
    std::set<std::uint32_t> entries;
    bool trace = std::getenv("MHP3RD_TRACE_SEAM") != nullptr;
    // the next dispatch of the entry runs its original code
    bool original{};
    std::unordered_map<std::uint32_t, psprecomp::RegisteredFunction> originals;
    Halt halt{};
    std::uint32_t caller{};
    psprecomp::Runtime *runtime{};
};

Seam &seam() {
    static Seam s;
    return s;
}

// Errors in a seam function cannot unwind through the native code.
[[noreturn]] void fail(const std::string &message) {
    std::cerr << "ERROR: seam: " << message << std::endl;
    std::exit(1);
}

void enter(psprecomp::Runtime &runtime, psprecomp::AllegrexContext &ctx) {
    Seam &s = seam();
    if (s.original) {
        s.original = false;
        s.originals.at(ctx.pc)(runtime, ctx);
        return;
    }
    s.halt = {kHaltNative, ctx.pc};
    s.caller = ctx.gpr[31];
    runtime.pause();
}

void resume(psprecomp::Runtime &runtime, psprecomp::AllegrexContext &) {
    seam().halt = {kHaltReturn, 0};
    runtime.pause();
}

psprecomp::AllegrexContext &context() {
    return seam().runtime->cpu();
}

std::uint8_t *guest(std::uint32_t address, std::uint32_t size) {
    psprecomp::GuestMemory &memory = seam().runtime->memory();
    if (!memory.contains(address, size))
        fail(std::to_string(size) + " bytes at " + psprecomp::hex32(address) + " are not guest memory");
    return memory.raw_pointer(address, size);
}

} // namespace

void observe_registration(
    psprecomp::Runtime &, std::uint32_t address, psprecomp::RegisteredFunction function, std::string_view) {
    Seam &s = seam();
    if (s.entries.contains(address)) s.originals[address] = function;
}

void set_entries(const std::uint32_t *entries, std::size_t count) {
    seam().entries.insert(entries, entries + count);
}

void install_native_code(psprecomp::Runtime &runtime) {
    Seam &s = seam();
    s.runtime = &runtime;
    for (const std::uint32_t entry : s.entries) runtime.register_function(entry, &enter, "seam_enter");
    runtime.register_function(kSeamReturnStub, &resume, "seam_return");
    std::cout << "[seam] " << s.entries.size() << " entries run native code\n";
}

Halt halted() {
    return seam().halt;
}

std::uint32_t caller() {
    return seam().caller;
}

void call(std::uint32_t address, const std::uint32_t *args, std::uint32_t count) {
    psprecomp::AllegrexContext &ctx = seam().runtime->cpu();
    if (count > 8u) fail("more than 8 arguments to " + psprecomp::hex32(address));
    for (std::uint32_t i = 0; i < count; ++i) ctx.gpr[4u + i] = args[i];
    ctx.gpr[31] = kSeamReturnStub;
    ctx.pc = address;
}

void call_original(std::uint32_t entry) {
    Seam &s = seam();
    if (!s.originals.contains(entry)) fail("the original code at " + psprecomp::hex32(entry) + " is replaced and not built");
    psprecomp::AllegrexContext &ctx = s.runtime->cpu();
    ctx.gpr[31] = kSeamReturnStub;
    ctx.pc = entry;
    s.original = true;
}

} // namespace mhp3rd::seam

using mhp3rd::seam::context;

extern "C" {

std::uint32_t seam_arg(std::uint32_t i) {
    if (i >= 8u) mhp3rd::seam::fail("argument " + std::to_string(i) + " beyond t3");
    return context().gpr[4u + i];
}

std::uint32_t seam_stack_arg(std::uint32_t i) {
    std::uint32_t word;
    std::memcpy(&word, mhp3rd::seam::guest(context().gpr[29] + 4u * i, 4u), sizeof(word));
    return word;
}

std::uint64_t seam_vblank() {
    return mhp3rd::kernel().vblank_count();
}

std::uint64_t seam_flips() {
    return mhp3rd::native_flips();
}

void seam_set_return(std::uint32_t v0, std::uint32_t v1) {
    psprecomp::AllegrexContext &ctx = context();
    ctx.gpr[2] = v0;
    ctx.gpr[3] = v1;
}

void seam_read(std::uint32_t address, std::uint8_t *out, std::uint32_t size) {
    if (mhp3rd::seam::seam().trace) std::cout << "[seam] read " << psprecomp::hex32(address) << " " << size << "\n";
    std::memcpy(out, mhp3rd::seam::guest(address, size), size);
}

void seam_ge_run(const std::uint32_t *runs, std::uint32_t count, bool jumped) {
    if (mhp3rd::seam::seam().trace) std::cout << "[seam] ge " << count << " parts\n";
    try {
        mhp3rd::run_native_list(*mhp3rd::seam::seam().runtime, {runs, 2u * count}, jumped);
    } catch (const std::exception &error) {
        mhp3rd::seam::fail(error.what());
    }
}

std::uint32_t seam_hud_part(std::uint32_t caller) {
    psprecomp::AllegrexContext calling = context();
    calling.gpr[31] = caller;
    return static_cast<std::uint32_t>(mhp3rd::gpu::hud::classify(*mhp3rd::seam::seam().runtime, calling));
}

void seam_packet_filed(std::uint32_t packet, std::uint32_t part) {
    psprecomp::AllegrexContext filing = mhp3rd::seam::context();
    filing.gpr[5] = packet;
    mhp3rd::gpu::hud::file_packet(filing, static_cast<mhp3rd::gpu::hud::Part>(part));
}

void seam_write(std::uint32_t address, const std::uint8_t *in, std::uint32_t size) {
    if (mhp3rd::seam::seam().trace) std::cout << "[seam] write " << psprecomp::hex32(address) << " " << size << "\n";
    std::memcpy(mhp3rd::seam::guest(address, size), in, size);
}

std::uint32_t seam_ui_scale() {
    return mhp3rd::native_ui_scale();
}

void seam_atlas_upload(std::uint32_t page, std::uint32_t x, std::uint32_t y, std::uint32_t width, std::uint32_t height,
    const std::uint8_t *pixels) {
    constexpr std::uint32_t kSize = mhp3rd::seam::kAtlasPageSize;
    if (page >= mhp3rd::seam::kAtlasMaxPages || width == 0u || height == 0u || x >= kSize || y >= kSize ||
        width > kSize - x || height > kSize - y || pixels == nullptr)
        mhp3rd::seam::fail("atlas upload of " + std::to_string(width) + "x" + std::to_string(height) + " at " +
            std::to_string(x) + "," + std::to_string(y) + " in page " + std::to_string(page));
    mhp3rd::native_atlas_upload(page, x, y, width, height, pixels);
}

void seam_quads(std::uint32_t page, const SeamQuad *quads, std::uint32_t count, std::uint32_t part) {
    if (mhp3rd::seam::seam().trace) std::cout << "[seam] quads " << count << " page " << page << " part " << part << "\n";
    if (page >= mhp3rd::seam::kAtlasMaxPages || count == 0u || quads == nullptr)
        mhp3rd::seam::fail("quads of " + std::to_string(count) + " in page " + std::to_string(page));
    try {
        mhp3rd::native_quads(*mhp3rd::seam::seam().runtime, page, static_cast<std::uint8_t>(part), {quads, count});
    } catch (const std::exception &error) {
        mhp3rd::seam::fail(error.what());
    }
}

}
