// Native code runs on fibers: one host stack per call into the cut, switched to and from the dispatcher's stack on
// this same host thread. When the native code calls the original code, its fiber is parked and the dispatcher runs
// that code like any other guest code, blocking and thread switches included; the return comes back through
// kSeamReturnStub, which switches into the fiber again. A finished fiber returns to the entry's caller and is reused.
#include "seam/seam.hpp"

#include "gpu/game_hud.hpp"
#include "hle/hle_common.hpp"
#include "kernel/kernel.hpp"
#include "psprecomp/common.hpp"

#include <cstdlib>
#include <cstring>
#include <iostream>
#include <memory>
#include <set>
#include <unordered_map>
#include <vector>

#include <ucontext.h>

extern "C" {
// The native code (profiles/mhp3rd/native/src/lib.rs).
std::size_t native_entries(const std::uint32_t **entries);
void native_enter(std::uint32_t entry);
}

namespace mhp3rd::seam {
namespace {

constexpr std::size_t kStack = 1u << 20;

struct Fiber {
    ucontext_t context{};
    std::vector<std::uint8_t> stack = std::vector<std::uint8_t>(kStack);
    std::uint32_t entry{}, ra{};
    // the native code finished, or wants the entry's original code run instead of a call through dispatch
    bool done{}, original{};
};

struct Seam {
    std::set<std::uint32_t> entries;
    bool loaded{}, trace{};
    std::unordered_map<std::uint32_t, psprecomp::RegisteredFunction> originals;
    std::vector<std::unique_ptr<Fiber>> fibers;
    std::vector<Fiber *> idle;
    // per guest thread, its fibers waiting for the original code to return, innermost last
    std::unordered_map<std::int32_t, std::vector<Fiber *>> waiting;
    ucontext_t dispatcher{};
    Fiber *current{};
    psprecomp::Runtime *runtime{};
    psprecomp::AllegrexContext *ctx{};
};

Seam &seam() {
    static Seam s;
    if (!s.loaded) {
        s.loaded = true;
        const std::uint32_t *list = nullptr;
        const std::size_t count = native_entries(&list);
        s.entries.insert(list, list + count);
        s.trace = std::getenv("MHP3RD_TRACE_SEAM") != nullptr;
    }
    return s;
}

// Errors on a fiber cannot unwind through the native code.
[[noreturn]] void fail(const std::string &message) {
    std::cerr << "ERROR: seam: " << message << std::endl;
    std::exit(1);
}

void fiber_main() {
    for (;;) {
        Seam &s = seam();
        native_enter(s.current->entry);
        s.current->done = true;
        swapcontext(&s.current->context, &s.dispatcher);
    }
}

// Switches into a fiber until it finishes or calls out, then carries out what it asked for.
void run(Fiber *f, psprecomp::Runtime &runtime, psprecomp::AllegrexContext &ctx) {
    Seam &s = seam();
    s.current = f;
    s.runtime = &runtime;
    s.ctx = &ctx;
    f->original = false;
    swapcontext(&s.dispatcher, &f->context);
    s.current = nullptr;
    if (f->done) {
        ctx.pc = f->ra;
        s.idle.push_back(f);
        return;
    }
    s.waiting[psprecomp::runtime_thread_uid()].push_back(f);
    if (f->original) s.originals.at(f->entry)(runtime, ctx);
}

void enter(psprecomp::Runtime &runtime, psprecomp::AllegrexContext &ctx) {
    Seam &s = seam();
    if (s.idle.empty()) {
        auto f = std::make_unique<Fiber>();
        getcontext(&f->context);
        f->context.uc_stack.ss_sp = f->stack.data();
        f->context.uc_stack.ss_size = f->stack.size();
        f->context.uc_link = nullptr;
        makecontext(&f->context, &fiber_main, 0);
        s.idle.push_back(f.get());
        s.fibers.push_back(std::move(f));
    }
    Fiber *f = s.idle.back();
    s.idle.pop_back();
    f->entry = ctx.pc;
    f->ra = ctx.gpr[31];
    f->done = false;
    if (s.trace) std::cout << "[seam] enter " << psprecomp::hex32(f->entry) << "\n";
    run(f, runtime, ctx);
}

void resume(psprecomp::Runtime &runtime, psprecomp::AllegrexContext &ctx) {
    Seam &s = seam();
    const auto found = s.waiting.find(psprecomp::runtime_thread_uid());
    if (found == s.waiting.end() || found->second.empty())
        throw psprecomp::Error("seam: return to native code in a thread with none waiting");
    Fiber *f = found->second.back();
    found->second.pop_back();
    run(f, runtime, ctx);
}

// Parks the fiber while the dispatcher runs the original code at pc, which returns to kSeamReturnStub.
std::uint64_t leave(std::uint32_t pc, bool original) {
    Seam &s = seam();
    Fiber *f = s.current;
    if (f == nullptr) fail("called outside native code");
    s.ctx->gpr[31] = kSeamReturnStub;
    s.ctx->pc = pc;
    f->original = original;
    swapcontext(&f->context, &s.dispatcher);
    return static_cast<std::uint64_t>(s.ctx->gpr[3]) << 32u | s.ctx->gpr[2];
}

psprecomp::AllegrexContext &context() {
    Seam &s = seam();
    if (s.current == nullptr) fail("called outside native code");
    return *s.ctx;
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

void install_native_code(psprecomp::Runtime &runtime) {
    Seam &s = seam();
    for (const std::uint32_t entry : s.entries) runtime.register_function(entry, &enter, "seam_enter");
    runtime.register_function(kSeamReturnStub, &resume, "seam_return");
    std::cout << "[seam] " << s.entries.size() << " entries run native code\n";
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

std::uint32_t seam_caller() {
    context();
    return mhp3rd::seam::seam().current->ra;
}

std::uint64_t seam_vblank() {
    return mhp3rd::kernel().vblank_count();
}

std::uint64_t seam_flips() {
    mhp3rd::seam::context();
    return mhp3rd::native_flips();
}

void seam_set_return(std::uint32_t v0, std::uint32_t v1) {
    psprecomp::AllegrexContext &ctx = context();
    ctx.gpr[2] = v0;
    ctx.gpr[3] = v1;
}

std::uint64_t seam_call(std::uint32_t address, const std::uint32_t *args, std::uint32_t count) {
    psprecomp::AllegrexContext &ctx = context();
    if (count > 8u) mhp3rd::seam::fail("more than 8 arguments to " + psprecomp::hex32(address));
    for (std::uint32_t i = 0; i < count; ++i) ctx.gpr[4u + i] = args[i];
    if (mhp3rd::seam::seam().trace) std::cout << "[seam] call " << psprecomp::hex32(address) << "\n";
    return mhp3rd::seam::leave(address, false);
}

std::uint64_t seam_call_original() {
    context();
    const std::uint32_t entry = mhp3rd::seam::seam().current->entry;
    if (!mhp3rd::seam::seam().originals.contains(entry))
        mhp3rd::seam::fail("the original code at " + psprecomp::hex32(entry) + " is replaced and not built");
    if (mhp3rd::seam::seam().trace) std::cout << "[seam] original " << psprecomp::hex32(entry) << "\n";
    return mhp3rd::seam::leave(entry, true);
}

void seam_read(std::uint32_t address, std::uint8_t *out, std::uint32_t size) {
    if (mhp3rd::seam::seam().trace) std::cout << "[seam] read " << psprecomp::hex32(address) << " " << size << "\n";
    std::memcpy(out, mhp3rd::seam::guest(address, size), size);
}

void seam_ge_run(const std::uint32_t *runs, std::uint32_t count, bool jumped) {
    mhp3rd::seam::context();
    if (mhp3rd::seam::seam().trace) std::cout << "[seam] ge " << count << " parts\n";
    try {
        mhp3rd::run_native_list(*mhp3rd::seam::seam().runtime, {runs, 2u * count}, jumped);
    } catch (const std::exception &error) {
        mhp3rd::seam::fail(error.what());
    }
}

std::uint32_t seam_hud_part() {
    psprecomp::AllegrexContext calling = mhp3rd::seam::context();
    calling.gpr[31] = mhp3rd::seam::seam().current->ra;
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
    mhp3rd::seam::context();
    return mhp3rd::native_ui_scale();
}

void seam_atlas_upload(std::uint32_t page, std::uint32_t x, std::uint32_t y, std::uint32_t width, std::uint32_t height,
    const std::uint8_t *pixels) {
    mhp3rd::seam::context();
    constexpr std::uint32_t kSize = mhp3rd::seam::kAtlasPageSize;
    if (page >= mhp3rd::seam::kAtlasMaxPages || width == 0u || height == 0u || x >= kSize || y >= kSize ||
        width > kSize - x || height > kSize - y || pixels == nullptr)
        mhp3rd::seam::fail("atlas upload of " + std::to_string(width) + "x" + std::to_string(height) + " at " +
            std::to_string(x) + "," + std::to_string(y) + " in page " + std::to_string(page));
    mhp3rd::native_atlas_upload(page, x, y, width, height, pixels);
}

void seam_quads(std::uint32_t page, const SeamQuad *quads, std::uint32_t count, std::uint32_t part) {
    mhp3rd::seam::context();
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
