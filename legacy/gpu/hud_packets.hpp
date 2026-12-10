#pragma once

#include "gpu/hud_layout.hpp"

#include <cstdint>
#include <map>

namespace mhp3rd::gpu::hud {

// Semantic origin inside the checked NPJB-40001 quest HUD function, paired
// with rendered packets in a quest trace.
[[nodiscard]] Part quest_part(std::uint32_t return_address);

class PacketTags {
public:
    // Overwriting even a non-HUD packet invalidates every overlapping old tag.
    void file(std::uint32_t packet, std::uint32_t words, Part part);
    [[nodiscard]] Part at(std::uint32_t command, std::uint32_t call_return = 0u) const;

private:
    struct Packet {
        std::uint32_t end;
        Part part;
    };
    std::map<std::uint32_t, Packet> packets_;
};

} // namespace mhp3rd::gpu::hud