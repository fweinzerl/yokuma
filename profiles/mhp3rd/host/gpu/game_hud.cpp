#include "gpu/game_hud.hpp"
#include "gpu/hud_packets.hpp"

#include "settings/settings.hpp"

#include "psprecomp/runtime.hpp"

#include <algorithm>
#include <array>
#include <chrono>
#include <cstdio>
#include <cstdlib>
#include <iostream>
#include <string_view>
#include <unordered_map>
#include <utility>
#include <vector>

namespace mhp3rd::gpu::hud {
namespace {

using Clock = std::chrono::steady_clock;

// The functions everything of the HUD is drawn from. The quest's is overlay
// code (game_task.ovl in the slot at 0x0A05E600), so its first words are
// checked too before a match counts.
constexpr std::uint32_t kHubHud = 0x08945D78u;
constexpr std::uint32_t kQuestHud = 0x0A17370Cu;
constexpr std::array<std::uint32_t, 2> kQuestHudWords = {0x27BDFFD0u, 0xAFBF0020u};

struct CodeWord {
    std::uint32_t address;
    std::uint32_t word;
};
// What the addresses above were read off; the switch stays off if any differs.
constexpr CodeWord kSignature[] = {
    {0x08876874u, 0x00073880u}, // sll a3, a3, 2: the ordering table insert
    {0x088768B8u, 0xACE20144u}, // sw v0, 0x144(a3)
    {0x08945D78u, 0x27BDFFE0u}, // addiu sp, sp, -32: the hub HUD
    {0x08945D9Cu, 0xAFBF0010u}, // sw ra, 16(sp)
    {0x0890077Cu, 0x0E21DA1Du}, // jal 0x08876874
};

// Where a function starts, found from a return address into it.
struct Frame {
    std::uint32_t start;
    std::uint32_t size;
    std::uint32_t ra_offset; // ~0u: the function does not save ra
    std::uint32_t start_word;
};

struct State {
    bool hidden{};
    bool free_camera{};
    bool shown_in_flight{}; // the player showed the HUD while the free camera hid it
    bool installed{};
    bool checked{};
    bool quest_drawn{};
    bool quest_visible{};
    bool available{};
    std::string note;
    Clock::time_point note_until{};
    // HUD packets by start address, to their end. The GE draws a list while
    // the game fills the next one elsewhere, and the photo mode draws the last
    // shown one again, so a packet's range is kept until another packet is
    // filed over it.
    PacketTags packets;
    std::uint32_t quest_hud_mismatches{};
    std::unordered_map<std::uint32_t, Frame> frames;
    // MHP3RD_TRACE_HUD
    std::uint64_t frame{};
    std::uint64_t trace_first{~0ull};
    std::uint64_t trace_every{};
};

State &state() {
    static State s;
    return s;
}

bool tracing(const State &s) {
    if (s.frame == s.trace_first) return true;
    return s.trace_every != 0u && s.frame > s.trace_first && (s.frame - s.trace_first) % s.trace_every == 0u;
}

// The frame of the function a return address points into: the nearest
// addiu sp, sp, -N before it, and where after that it saves ra.
const Frame *frame_of(State &s, const psprecomp::GuestMemory &memory, std::uint32_t ra) {
    if (auto found = s.frames.find(ra); found != s.frames.end()) {
        // Overlays replace code: the cached start must still hold what it did.
        if (memory.load32(found->second.start) == found->second.start_word) return &found->second;
        s.frames.erase(found);
    }
    Frame frame{};
    std::uint32_t at = (ra - 8u) & ~3u;
    for (std::uint32_t steps = 0u;; at -= 4u, ++steps) {
        if (steps == 4096u || !memory.contains(at, 4u)) return nullptr;
        const std::uint32_t word = memory.load32(at);
        if ((word >> 16u) == 0x27BDu && (word & 0x8000u) != 0u) {
            frame.start = at;
            frame.start_word = word;
            frame.size = 0x10000u - (word & 0xFFFFu);
            break;
        }
    }
    frame.ra_offset = ~0u;
    for (std::uint32_t pc = frame.start + 4u, steps = 0u; steps < 64u && memory.contains(pc, 4u); pc += 4u, ++steps) {
        const std::uint32_t word = memory.load32(pc);
        if ((word >> 16u) == 0xAFBFu) {
            frame.ra_offset = word & 0xFFFFu;
            break;
        }
        if (word == 0x03E00008u) break; // jr ra: returns without saving it
    }
    if (s.frames.size() > 4096u) s.frames.clear();
    return &s.frames.emplace(ra, frame).first->second;
}

bool quest_hud_here(State &s, const psprecomp::GuestMemory &memory) {
    for (std::uint32_t i = 0; i < kQuestHudWords.size(); ++i) {
        const std::uint32_t word = memory.load32(kQuestHud + i * 4u);
        if (word == kQuestHudWords[i]) continue;
        if (s.quest_hud_mismatches++ == 0u)
            std::cout << "[hud] unexpected code at 0x" << std::hex << kQuestHud + i * 4u << ": 0x" << word << std::dec
                      << "; not counted as the quest HUD\n";
        return false;
    }
    return true;
}

// Whether a HUD function is on the guest's call stack; the chain of return
// addresses and function starts goes to `line` when one is given.
Part from_hud(
    State &s, const psprecomp::GuestMemory &memory, const psprecomp::AllegrexContext &ctx, std::string *line) {
    std::uint32_t ra = ctx.gpr[31];
    std::uint32_t sp = ctx.gpr[29];
    Part part = Part::None;
    for (int depth = 0; depth < 12; ++depth) {
        const Frame *frame = frame_of(s, memory, ra);
        if (frame == nullptr) break;
        if (line != nullptr) {
            char text[24];
            std::snprintf(text, sizeof(text), " %08X@%08X", ra, frame->start);
            *line += text;
        }
        if (frame->start == kHubHud || (frame->start == kQuestHud && quest_hud_here(s, memory))) {
            part = frame->start == kQuestHud ? quest_part(ra) : Part::Other;
            if (line == nullptr) break;
        }
        if (frame->ra_offset == ~0u || !memory.contains(sp + frame->ra_offset, 4u)) break;
        ra = memory.load32(sp + frame->ra_offset);
        sp += frame->size;
    }
    return part;
}

void on_file_packet(const psprecomp::AllegrexContext &ctx, Part part) {
    State &s = state();
    if (part == Part::Status || part == Part::Map || part == Part::Items) s.quest_drawn = true;
    s.packets.file(ctx.gpr[5], ctx.gpr[6], part);
    if (tracing(s)) {
        char line[160];
        std::snprintf(line, sizeof(line), "[hud] f=%llu packet=%08X words=%u bucket=%u list=%08X %s part=%d\n",
            static_cast<unsigned long long>(s.frame), ctx.gpr[5], ctx.gpr[6], ctx.gpr[7], ctx.gpr[4],
            part != Part::None ? "HUD" : "-", static_cast<int>(part));
        std::cout << line;
    }
}

bool check_code(const psprecomp::Runtime &runtime) {
    for (const CodeWord &expected : kSignature) {
        const std::uint32_t found = runtime.memory().load32(expected.address);
        if (found == expected.word) continue;
        std::cout << "[hud] game code differs at 0x" << std::hex << expected.address << ": 0x" << found
                  << ", expected 0x" << expected.word << std::dec << "; hiding the HUD is unavailable\n";
        return false;
    }
    return true;
}

bool free_camera_hides() {
    return settings::current().free_camera_hide_hud;
}

} // namespace

void frame(psprecomp::Runtime &runtime, std::uint64_t presented_frames) {
    State &s = state();
    s.frame = presented_frames;
    s.quest_visible = std::exchange(s.quest_drawn, false);
    if (!s.checked) {
        s.checked = true;
        if (const char *text = std::getenv("MHP3RD_TRACE_HUD"); text != nullptr && *text != '\0') {
            char *end = nullptr;
            s.trace_first = std::strtoull(text, &end, 10);
            s.trace_every = end != nullptr && *end == '/' ? std::strtoull(end + 1, nullptr, 10) : 0ull;
        }
        if (const char *text = std::getenv("MHP3RD_HIDE_HUD"); text != nullptr && *text == '1') s.hidden = true;
        s.available = check_code(runtime);
    }
    // Watching starts once first needed and stays, so that hiding and showing the HUD again works at once, in the
    // photo mode too, whose frame was sorted when it was drawn.
    const bool wanted =
        layout_enabled() || s.hidden || (s.free_camera && free_camera_hides()) || s.trace_first != ~0ull;
    if (!s.installed && wanted && s.available) {
        s.installed = true;
        std::cout << "[hud] watching the game's 2D draws" << std::endl;
    }
}

namespace {

bool hidden_now(const State &s) {
    return s.hidden || (s.free_camera && free_camera_hides() && !s.shown_in_flight);
}

void note_change(State &s, bool before) {
    const bool after = hidden_now(s);
    if (after == before) return;
    s.note = after ? "HUD hidden" : "HUD shown";
    s.note_until = Clock::now() + std::chrono::milliseconds(1500);
    std::cout << "[hud] " << (after ? "hidden" : "shown") << std::endl;
}

} // namespace

void set_hidden(bool hidden) {
    State &s = state();
    const bool before = hidden_now(s);
    s.hidden = hidden;
    if (!hidden && s.free_camera && free_camera_hides()) s.shown_in_flight = true;
    note_change(s, before);
}

// Turns what is on screen around: while the free camera hides the HUD,
// the key shows it for the rest of the flight.
void toggle() {
    set_hidden(!hidden_now(state()));
}

bool hidden() {
    return hidden_now(state());
}

void set_free_camera(bool active) {
    State &s = state();
    // No note: the free camera's own line says it flies.
    s.free_camera = active;
    if (!active) s.shown_in_flight = false;
}

bool active() {
    const State &s = state();
    return s.installed && s.available && hidden_now(s);
}

bool available() {
    const State &s = state();
    return !s.checked || s.available;
}

Part classify(psprecomp::Runtime &runtime, const psprecomp::AllegrexContext &ctx) {
    State &s = state();
    if (!s.installed || !s.available) return Part::None;
    std::string chain;
    const bool trace = tracing(s);
    const Part part = from_hud(s, runtime.memory(), ctx, trace ? &chain : nullptr);
    if (trace) std::cout << "[hud] f=" << s.frame << " call " << (part != Part::None ? "HUD" : "-")
                         << " part=" << static_cast<int>(part) << " |" << chain << "\n";
    return part;
}

void file_packet(const psprecomp::AllegrexContext &ctx, Part part) {
    const State &s = state();
    if (s.installed && s.available) on_file_packet(ctx, part);
}

double note_seconds_left() {
    const State &s = state();
    return std::chrono::duration<double>(s.note_until - Clock::now()).count();
}

std::string note_text() {
    return state().note;
}

bool hides(std::uint32_t command_address, std::uint32_t call_return) {
    if (!active()) return false;
    return state().packets.at(command_address, call_return) != Part::None;
}

Part part(std::uint8_t hud_part, std::uint32_t command_address, std::uint32_t call_return) {
    if (!layout_enabled()) return Part::None;
    return hud_part != 0u ? static_cast<Part>(hud_part) : state().packets.at(command_address, call_return);
}

bool quest_visible() {
    return state().quest_visible;
}

bool layout_enabled() {
    const char *value = std::getenv("MHP3RD_HUD_LAYOUT");
    return value == nullptr || std::string_view(value) != "0";
}

} // namespace mhp3rd::gpu::hud
