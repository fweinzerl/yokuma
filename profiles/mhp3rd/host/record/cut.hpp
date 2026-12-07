#pragma once

// A cut description (profiles/mhp3rd/cuts/README.md), read once at startup.
#include <cstdint>
#include <map>
#include <string>
#include <utility>
#include <vector>

namespace mhp3rd::record {

struct Range {
    std::uint32_t start, end;
};

struct Cut {
    std::string name;
    std::vector<Range> code, data;
    // read-only game data the native code reads; the recorder writes it into the recording once
    std::vector<Range> constants;
    // per entry, argument register and the bytes it points at
    std::map<std::uint32_t, std::vector<std::pair<int, std::uint32_t>>> entries;
    // per call target outside the cut, argument register and the bytes it points at
    std::map<std::uint32_t, std::vector<std::pair<int, std::uint32_t>>> calls;
    // per firmware function of B, the registers of a pointer and of the size of the guest memory it reads for A
    std::map<std::string, std::vector<std::pair<int, int>>> reads;
    // the code ranges as written, "start-end,start-end"
    std::string code_text;
};

Cut load_cut(const std::string &path);

inline bool in(const std::vector<Range> &ranges, std::uint32_t address) {
    for (const Range &r : ranges)
        if (address >= r.start && address < r.end) return true;
    return false;
}

} // namespace mhp3rd::record
