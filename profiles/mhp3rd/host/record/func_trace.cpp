#include "record/func_trace.hpp"

#include "hle/hle_common.hpp"
#include "psprecomp/common.hpp"
#include "psprecomp/runtime.hpp"

#include <cstdlib>
#include <fstream>
#include <iostream>
#include <unordered_map>

namespace mhp3rd::record {
namespace {

struct Seen {
    std::uint64_t count, first, last;
};

std::unordered_map<std::uint32_t, Seen> g_seen;
std::string g_path;

void on_dispatch(psprecomp::Runtime &, psprecomp::AllegrexContext &, std::uint32_t pc, std::int32_t) {
    const std::uint64_t flip = native_flips();
    const auto it = g_seen.try_emplace(pc, Seen{0u, flip, flip}).first;
    ++it->second.count;
    it->second.last = flip;
}

void write_trace() {
    std::ofstream out(g_path);
    out << "{";
    bool first = true;
    for (const auto &[pc, s] : g_seen) {
        out << (first ? "\n" : ",\n") << "\"" << psprecomp::hex32(pc) << "\": [" << s.count << ", " << s.first << ", "
            << s.last << "]";
        first = false;
    }
    out << "\n}\n";
    std::cout << "[funcs] " << g_seen.size() << " dispatched pcs to " << g_path << "\n";
}

} // namespace

void install_func_trace() {
    const char *path = std::getenv("MHP3RD_TRACE_FUNCS");
    if (path == nullptr) return;
    if (std::getenv("PSPRECOMP_NO_CHAIN") == nullptr)
        throw psprecomp::Error("func trace: needs PSPRECOMP_NO_CHAIN=1, or calls bypass dispatch");
    if (std::getenv("MHP3RD_RECORD_CUT") != nullptr)
        throw psprecomp::Error("func trace: MHP3RD_RECORD_CUT uses the same dispatch hook");
    g_path = path;
    psprecomp::set_runtime_pre_dispatch_hook(&on_dispatch);
    std::atexit(&write_trace);
}

} // namespace mhp3rd::record
