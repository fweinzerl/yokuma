#pragma once

// A cut description (profiles/mhp3rd/cuts/README.md), read once at startup.
#include <cstdint>
#include <map>
#include <string>
#include <utility>
#include <vector>

namespace mhp3rd::seam {

struct Range {
    std::uint32_t start, end;
};

struct Cut {
    std::string name;
    std::vector<Range> code, data;
    // per entry, argument register and the bytes it points at
    std::map<std::uint32_t, std::vector<std::pair<int, std::uint32_t>>> entries;
    // the code ranges as written, "start-end,start-end"
    std::string code_text;
};

Cut load_cut(const std::string &path);

inline bool in(const std::vector<Range> &ranges, std::uint32_t address) {
    for (const Range &r : ranges)
        if (address >= r.start && address < r.end) return true;
    return false;
}

} // namespace mhp3rd::seam
