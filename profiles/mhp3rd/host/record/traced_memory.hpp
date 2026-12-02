#pragma once

// The memory view of a cut's code recompiled for recording (scripts/trace_cut.py): every access also goes to the
// recorder, with the address of the instruction and the context it ran in.
#include "psprecomp/guest_memory.hpp"
#include "psprecomp/runtime.hpp"

#include <cstdint>

#define MHP3RD_TRACED_EXPORT extern "C" __attribute__((visibility("default")))

namespace mhp3rd::record {

void traced_access(std::uint32_t pc, const psprecomp::AllegrexContext &ctx, std::uint32_t addr, std::uint32_t size,
    bool write, std::uint32_t value);

class TracedMemory {
public:
    explicit TracedMemory(psprecomp::GuestMemory &memory) : memory_(memory), view_(memory.aot_fast_view()) {}

    std::uint8_t aot_load8(std::uint32_t pc, const psprecomp::AllegrexContext &ctx, std::uint32_t addr) {
        return load(pc, ctx, addr, view_.aot_load8(addr));
    }
    std::uint16_t aot_load16(std::uint32_t pc, const psprecomp::AllegrexContext &ctx, std::uint32_t addr) {
        return load(pc, ctx, addr, view_.aot_load16(addr));
    }
    std::uint32_t aot_load32(std::uint32_t pc, const psprecomp::AllegrexContext &ctx, std::uint32_t addr) {
        return load(pc, ctx, addr, view_.aot_load32(addr));
    }
    void aot_store8(std::uint32_t pc, const psprecomp::AllegrexContext &ctx, std::uint32_t addr, std::uint8_t v) {
        view_.aot_store8(addr, v);
        traced_access(pc, ctx, addr, 1u, true, v);
    }
    void aot_store16(std::uint32_t pc, const psprecomp::AllegrexContext &ctx, std::uint32_t addr, std::uint16_t v) {
        view_.aot_store16(addr, v);
        traced_access(pc, ctx, addr, 2u, true, v);
    }
    void aot_store32(std::uint32_t pc, const psprecomp::AllegrexContext &ctx, std::uint32_t addr, std::uint32_t v) {
        view_.aot_store32(addr, v);
        traced_access(pc, ctx, addr, 4u, true, v);
    }
    // Unaligned halves report the aligned word they touch, as it is after the access.
    std::uint32_t aot_load_word_left(
        std::uint32_t pc, const psprecomp::AllegrexContext &ctx, std::uint32_t addr, std::uint32_t existing) {
        const std::uint32_t v = memory_.aot_load_word_left(addr, existing);
        traced_access(pc, ctx, addr & ~3u, 4u, false, view_.aot_load32(addr & ~3u));
        return v;
    }
    std::uint32_t aot_load_word_right(
        std::uint32_t pc, const psprecomp::AllegrexContext &ctx, std::uint32_t addr, std::uint32_t existing) {
        const std::uint32_t v = memory_.aot_load_word_right(addr, existing);
        traced_access(pc, ctx, addr & ~3u, 4u, false, view_.aot_load32(addr & ~3u));
        return v;
    }
    void aot_store_word_left(std::uint32_t pc, const psprecomp::AllegrexContext &ctx, std::uint32_t addr, std::uint32_t v) {
        memory_.aot_store_word_left(addr, v);
        traced_access(pc, ctx, addr & ~3u, 4u, true, view_.aot_load32(addr & ~3u));
    }
    void aot_store_word_right(std::uint32_t pc, const psprecomp::AllegrexContext &ctx, std::uint32_t addr, std::uint32_t v) {
        memory_.aot_store_word_right(addr, v);
        traced_access(pc, ctx, addr & ~3u, 4u, true, view_.aot_load32(addr & ~3u));
    }

private:
    template <typename T> T load(std::uint32_t pc, const psprecomp::AllegrexContext &ctx, std::uint32_t addr, T v) {
        traced_access(pc, ctx, addr, sizeof(T), false, v);
        return v;
    }

    psprecomp::GuestMemory &memory_;
    psprecomp::GuestMemory::AotFastView view_;
};

} // namespace mhp3rd::record
