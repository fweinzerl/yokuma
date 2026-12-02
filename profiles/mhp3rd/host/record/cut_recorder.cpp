// Events, all with "seq" (order across threads), "us" (emulated time) and "thread":
//   enter        a call from outside into one of the cut's entries: pc, ra, args a0-a3 t0-t3, f12-f15, mem
//   return       that entry returning: pc, v0 v1 f0, mem (the entry's pointer arguments again)
//   call         the cut calling code outside it: pc (target), ra, args, f12-f15
//   call_return  that call returning: pc, v0 v1 f0
//   tail         the cut jumping to code outside it without a call; that code returns for the entry
//   import       the cut calling firmware: stub, name, args; import_return: v0 v1 as the firmware left them
//   stray        code of the cut entered from outside other than through an entry: pc, ra
//   escape       an open call left without returning (its thread unwound past it): pc
//   audio_output channel, left, right, frames, offset (into audio.pcm, in samples), cut (made while the cut ran)
//   access       code outside the cut touching the cut's data: pc (the function last dispatched), addr, write, value
//                (the aligned word after the access), call (inside a call the cut made, so with the cut's own pointers)
//   foreign      the cut touching memory outside its data and its own stack frames: pc, addr, size, write, value
// Pointer bytes in mem are hex strings, null where the register does not point into guest memory.
// The pages of the cut's data stay closed while the running thread is outside the cut. An access faults, the page opens
// for that one instruction (the trap flag single-steps it) and closes again; the access is kept and written out at the
// next dispatch. Accesses to the rest of those pages are let through unrecorded. x86-64 Linux only.
// The cut's own accesses come from its code recompiled for recording (make trace), loaded from bin/cuts/NAME.so.
#include "record/cut_recorder.hpp"
#include "record/traced_memory.hpp"

#include "app_paths.hpp"
#include "kernel/kernel.hpp"
#include "psprecomp/common.hpp"

#include <csignal>
#include <cstdio>
#include <cstdlib>
#include <algorithm>
#include <array>
#include <cstring>
#include <fstream>
#include <iostream>
#include <map>
#include <sstream>
#include <string>
#include <unordered_map>
#include <variant>
#include <vector>

#include <dlfcn.h>
#include <sys/mman.h>
#include <ucontext.h>

namespace mhp3rd::record {
namespace {

// One return address per thread and depth of open calls, all below the EBOOT's code: a return to one tells whose it is.
constexpr std::uint32_t kSentinel = 0x08800100u;
constexpr std::uint32_t kDepth = 64u;
constexpr std::uint32_t kThreads = 48u;
constexpr std::uint32_t kPage = 4096u;
constexpr greg_t kTrapFlag = 0x100;
// accesses kept between two dispatches; one guest function touching the data more often fails the recording
constexpr std::size_t kAccesses = 1u << 18;

// The few JSON shapes a cut description uses: objects, arrays, strings, integers.
struct Json {
    std::variant<std::string, long long, std::vector<Json>, std::map<std::string, Json>> value;
    const std::string &str() const { return std::get<std::string>(value); }
    const std::vector<Json> &array() const { return std::get<std::vector<Json>>(value); }
    const std::map<std::string, Json> &object() const { return std::get<std::map<std::string, Json>>(value); }
    const Json &at(const std::string &key) const {
        const auto found = object().find(key);
        if (found == object().end()) throw psprecomp::Error("cut recorder: cut description lacks \"" + key + "\"");
        return found->second;
    }
};

Json parse(const std::string &text, std::size_t &i) {
    const auto skip = [&] {
        while (i < text.size() && std::strchr(" \t\r\n", text[i]) != nullptr) ++i;
    };
    const auto expect = [&](char c) {
        skip();
        if (i >= text.size() || text[i] != c)
            throw psprecomp::Error(std::string("cut recorder: expected '") + c + "' at byte " + std::to_string(i));
        ++i;
    };
    skip();
    if (i >= text.size()) throw psprecomp::Error("cut recorder: cut description ends early");
    if (text[i] == '"') {
        const std::size_t end = text.find('"', i + 1);
        if (end == std::string::npos) throw psprecomp::Error("cut recorder: unterminated string");
        std::string s = text.substr(i + 1, end - i - 1);
        i = end + 1;
        return {s};
    }
    if (text[i] == '[') {
        ++i;
        std::vector<Json> items;
        skip();
        if (text[i] == ']') return ++i, Json{items};
        for (;;) {
            items.push_back(parse(text, i));
            skip();
            if (text[i] == ']') return ++i, Json{items};
            expect(',');
        }
    }
    if (text[i] == '{') {
        ++i;
        std::map<std::string, Json> items;
        skip();
        if (text[i] == '}') return ++i, Json{items};
        for (;;) {
            const std::string key = parse(text, i).str();
            expect(':');
            items.emplace(key, parse(text, i));
            skip();
            if (text[i] == '}') return ++i, Json{items};
            expect(',');
        }
    }
    std::size_t used = 0u;
    const long long n = std::stoll(text.substr(i), &used);
    i += used;
    return {n};
}

std::uint32_t address(const Json &j) {
    const std::string &s = j.str();
    std::size_t used = 0u;
    const unsigned long value = std::stoul(s, &used, 16);
    if (used != s.size() || s.size() != 8u) throw psprecomp::Error("cut recorder: not an address: " + s);
    return static_cast<std::uint32_t>(value);
}

struct Range {
    std::uint32_t start, end;
};

enum class Kind { Entry, Tail, Call };

struct Frame {
    Kind kind;
    std::uint32_t pc, ra, sp;
};

// host pages around one range of the cut's data
struct Span {
    std::uint8_t *host;
    std::uint32_t guest, size;
};

struct Access {
    std::uint32_t pc, addr, value;
    std::int32_t thread;
    bool write, call;
};

struct Recorder {
    psprecomp::Runtime *runtime{};
    std::vector<Range> code;
    // per entry, argument register to bytes to record
    std::unordered_map<std::uint32_t, std::vector<std::pair<int, std::uint32_t>>> entries;
    // import stub to firmware function name
    std::unordered_map<std::uint32_t, std::string> imports;
    std::unordered_map<std::int32_t, std::vector<Frame>> stacks;
    std::unordered_map<std::int32_t, std::uint32_t> slots;
    std::ofstream events, pcm;
    std::uint64_t seq{}, samples{};
    std::string ranges;

    std::vector<Range> data;
    std::vector<Span> spans;
    bool open{true};
    // the running thread, its last dispatched pc and whether it is inside a call the cut made
    std::int32_t thread{};
    std::uint32_t pc{};
    bool call{};
    // the access being single-stepped
    std::uint8_t *page{};
    std::uint32_t addr{};
    bool write{}, stepping{};
    std::array<Access, kAccesses> accesses;
    std::size_t kept{};
    bool overflow{};
};

Recorder &rec() {
    static Recorder r;
    return r;
}

bool in(const std::vector<Range> &ranges, std::uint32_t pc) {
    for (const Range &r : ranges)
        if (pc >= r.start && pc < r.end) return true;
    return false;
}

std::string hex(std::uint32_t v) {
    char text[16];
    std::snprintf(text, sizeof text, "\"%08x\"", v);
    return text;
}

std::string bytes(std::uint32_t at, std::uint32_t size) {
    const psprecomp::GuestMemory &memory = rec().runtime->memory();
    if (!memory.contains(at, size)) return "null";
    const std::uint8_t *p = memory.raw_pointer(at, size);
    std::string out = "\"";
    char two[3];
    for (std::uint32_t k = 0; k < size; ++k) {
        std::snprintf(two, sizeof two, "%02x", p[k]);
        out += two;
    }
    return out + "\"";
}

std::ostringstream begin(const char *kind, std::int32_t thread) {
    std::ostringstream line;
    line << "{\"seq\": " << rec().seq++ << ", \"us\": " << kernel().now_us() << ", \"thread\": " << thread
         << ", \"kind\": \"" << kind << "\"";
    return line;
}

void end(std::ostringstream &line) {
    line << "}\n";
    rec().events << line.str();
}

void args(std::ostringstream &line, const psprecomp::AllegrexContext &ctx) {
    line << ", \"args\": [";
    for (int r = 4; r < 12; ++r) line << (r > 4 ? ", " : "") << hex(ctx.gpr[r]);
    line << "], \"f12\": [";
    for (std::uint32_t f = 12; f < 16; ++f) line << (f > 12 ? ", " : "") << hex(ctx.fpr_bits(f));
    line << "]";
}

void results(std::ostringstream &line, const psprecomp::AllegrexContext &ctx) {
    line << ", \"v\": [" << hex(ctx.gpr[2]) << ", " << hex(ctx.gpr[3]) << "], \"f0\": " << hex(ctx.fpr_bits(0));
}

void set_open(bool open) {
    Recorder &r = rec();
    if (r.open == open) return;
    for (const Span &span : r.spans)
        if (mprotect(span.host, span.size, open ? PROT_READ | PROT_WRITE : PROT_NONE) != 0)
            throw psprecomp::Error("cut recorder: mprotect failed");
    r.open = open;
}

void on_fault(int, siginfo_t *info, void *context) {
    Recorder &r = rec();
    auto *at = static_cast<std::uint8_t *>(info->si_addr);
    const auto span = std::find_if(r.spans.begin(), r.spans.end(),
        [&](const Span &s) { return at >= s.host && at < s.host + s.size; });
    if (r.stepping || span == r.spans.end()) {
        std::signal(SIGSEGV, SIG_DFL);
        return;
    }
    auto &regs = static_cast<ucontext_t *>(context)->uc_mcontext.gregs;
    r.page = span->host + (at - span->host) / kPage * kPage;
    r.addr = span->guest + static_cast<std::uint32_t>(at - span->host);
    r.write = (regs[REG_ERR] & 2) != 0;
    r.stepping = true;
    mprotect(r.page, kPage, PROT_READ | PROT_WRITE);
    regs[REG_EFL] |= kTrapFlag;
}

void on_trap(int, siginfo_t *, void *context) {
    Recorder &r = rec();
    if (!r.stepping) {
        std::signal(SIGTRAP, SIG_DFL);
        std::raise(SIGTRAP);
        return;
    }
    static_cast<ucontext_t *>(context)->uc_mcontext.gregs[REG_EFL] &= ~kTrapFlag;
    if (in(r.data, r.addr)) {
        if (r.kept == kAccesses) {
            r.overflow = true;
        } else {
            std::uint32_t value;
            std::memcpy(&value, r.page + (r.addr & (kPage - 4u)), 4);
            r.accesses[r.kept++] = {r.pc, r.addr, value, r.thread, r.write, r.call};
        }
    }
    mprotect(r.page, kPage, PROT_NONE);
    r.stepping = false;
}

void flush() {
    Recorder &r = rec();
    if (r.overflow) throw psprecomp::Error("cut recorder: more than 262144 accesses to the cut's data in one dispatch");
    for (std::size_t k = 0; k < r.kept; ++k) {
        const Access &a = r.accesses[k];
        auto line = begin("access", a.thread);
        line << ", \"pc\": " << hex(a.pc) << ", \"addr\": " << hex(a.addr) << ", \"write\": "
             << (a.write ? "true" : "false") << ", \"value\": " << hex(a.value) << ", \"call\": "
             << (a.call ? "true" : "false");
        end(line);
    }
    r.kept = 0u;
}

// Pages follow the running thread: open inside the cut, closed outside.
void follow(std::int32_t thread) {
    const std::vector<Frame> &stack = rec().stacks[thread];
    rec().call = !stack.empty() && stack.back().kind == Kind::Call;
    set_open(!stack.empty() && stack.back().kind == Kind::Entry);
}

void memory(std::ostringstream &line, std::uint32_t entry, const psprecomp::AllegrexContext &ctx) {
    const bool was = rec().open;
    set_open(true);
    line << ", \"mem\": {";
    bool first = true;
    for (const auto &[reg, size] : rec().entries.at(entry)) {
        line << (first ? "" : ", ") << "\"a" << reg - 4 << "\": " << bytes(ctx.gpr[reg], size);
        first = false;
    }
    line << "}";
    set_open(was);
}

std::uint32_t sentinel_of(std::int32_t thread, std::size_t depth) {
    const auto slot = rec().slots.try_emplace(thread, static_cast<std::uint32_t>(rec().slots.size())).first->second;
    if (slot >= kThreads) throw psprecomp::Error("cut recorder: more than 48 threads in the cut");
    if (depth >= kDepth) throw psprecomp::Error("cut recorder: more than 64 nested calls across the cut");
    return kSentinel + 4u * (slot * kDepth + static_cast<std::uint32_t>(depth));
}

void push(std::int32_t thread, psprecomp::AllegrexContext &ctx, Kind kind, std::uint32_t pc) {
    std::vector<Frame> &stack = rec().stacks[thread];
    const std::uint32_t mark = sentinel_of(thread, stack.size());
    stack.push_back({kind, pc, ctx.gpr[31], ctx.gpr[29]});
    ctx.gpr[31] = mark;
}

bool inside(std::int32_t thread) {
    const std::vector<Frame> &stack = rec().stacks[thread];
    return !stack.empty() && stack.back().kind == Kind::Entry;
}

void dispatch(psprecomp::AllegrexContext &ctx, std::uint32_t pc, std::int32_t thread) {
    if (pc >= kSentinel && pc < kSentinel + 4u * kThreads * kDepth) return;
    std::vector<Frame> &stack = rec().stacks[thread];
    // a thread back above an open call's stack pointer unwound past it without returning
    while (!stack.empty() && ctx.gpr[29] > stack.back().sp) {
        auto line = begin("escape", thread);
        line << ", \"pc\": " << hex(stack.back().pc);
        end(line);
        stack.pop_back();
    }
    const bool cut = in(rec().code, pc);
    if (!inside(thread)) {
        if (!cut) return;
        if (!rec().entries.contains(pc)) {
            auto line = begin("stray", thread);
            line << ", \"pc\": " << hex(pc) << ", \"ra\": " << hex(ctx.gpr[31]);
            end(line);
            return;
        }
        auto line = begin("enter", thread);
        line << ", \"pc\": " << hex(pc) << ", \"ra\": " << hex(ctx.gpr[31]);
        args(line, ctx);
        memory(line, pc, ctx);
        end(line);
        push(thread, ctx, Kind::Entry, pc);
        return;
    }
    if (cut || rec().imports.contains(pc)) return;
    if (in(rec().code, ctx.gpr[31])) {
        auto line = begin("call", thread);
        line << ", \"pc\": " << hex(pc) << ", \"ra\": " << hex(ctx.gpr[31]);
        args(line, ctx);
        end(line);
        push(thread, ctx, Kind::Call, pc);
        return;
    }
    auto line = begin("tail", thread);
    line << ", \"pc\": " << hex(pc);
    args(line, ctx);
    end(line);
    stack.back().kind = Kind::Tail;
}

void on_dispatch(psprecomp::Runtime &, psprecomp::AllegrexContext &ctx, std::uint32_t pc, std::int32_t thread) {
    flush();
    rec().thread = thread;
    rec().pc = pc;
    dispatch(ctx, pc, thread);
    follow(thread);
}

void sentinel(psprecomp::Runtime &, psprecomp::AllegrexContext &ctx) {
    flush();
    const std::int32_t thread = psprecomp::runtime_thread_uid();
    std::vector<Frame> &stack = rec().stacks[thread];
    const std::uint32_t depth = (ctx.pc - kSentinel) / 4u % kDepth;
    if (sentinel_of(thread, depth) != ctx.pc || stack.size() <= depth)
        throw psprecomp::Error("cut recorder: return to another thread's or a closed call's sentinel " +
            psprecomp::hex32(ctx.pc));
    while (stack.size() > depth + 1u) {
        auto line = begin("escape", thread);
        line << ", \"pc\": " << hex(stack.back().pc);
        end(line);
        stack.pop_back();
    }
    const Frame frame = stack.back();
    stack.pop_back();
    auto line = begin(frame.kind == Kind::Call ? "call_return" : "return", thread);
    line << ", \"pc\": " << hex(frame.pc);
    results(line, ctx);
    if (frame.kind != Kind::Call) memory(line, frame.pc, ctx);
    end(line);
    ctx.gpr[31] = frame.ra;
    ctx.pc = frame.ra;
    follow(thread);
}

bool pre_import(psprecomp::Runtime &, psprecomp::AllegrexContext &ctx) {
    flush();
    const std::int32_t thread = psprecomp::runtime_thread_uid();
    if (!inside(thread)) return false;
    auto line = begin("import", thread);
    line << ", \"stub\": " << hex(ctx.pc) << ", \"name\": \"" << rec().imports.at(ctx.pc) << "\"";
    args(line, ctx);
    end(line);
    return false;
}

void post_import(psprecomp::Runtime &, psprecomp::AllegrexContext &ctx) {
    flush();
    const std::int32_t thread = psprecomp::runtime_thread_uid();
    if (!inside(thread)) return;
    auto line = begin("import_return", thread);
    results(line, ctx);
    end(line);
}

void load_traced(psprecomp::Runtime &runtime, const std::string &name) {
    const std::string path = (executable_path().parent_path() / "cuts" / (name + ".so")).string();
    void *library = dlopen(path.c_str(), RTLD_NOW | RTLD_LOCAL);
    if (library == nullptr)
        throw psprecomp::Error("cut recorder: " + std::string(dlerror()) + "; build it with make trace CUT=" + name);
    const auto code = reinterpret_cast<const char *(*)()>(dlsym(library, "mhp3rd_traced_code"));
    const auto install = reinterpret_cast<void (*)(psprecomp::Runtime &)>(dlsym(library, "mhp3rd_register_traced"));
    if (code == nullptr || install == nullptr) throw psprecomp::Error("cut recorder: " + path + " is no traced cut");
    if (code() != rec().ranges)
        throw psprecomp::Error("cut recorder: " + path + " holds other code ranges; rebuild it with make trace CUT=" + name);
    install(runtime);
}

} // namespace

void traced_access(std::uint32_t pc, const psprecomp::AllegrexContext &ctx, std::uint32_t addr, std::uint32_t size,
    bool write, std::uint32_t value) {
    Recorder &r = rec();
    const std::int32_t thread = psprecomp::runtime_thread_uid();
    if (!inside(thread) || in(r.data, addr)) return;
    // the frames the cut's code built below its entry's stack pointer
    if (addr >= ctx.gpr[29] && addr < r.stacks[thread].back().sp) return;
    auto line = begin("foreign", thread);
    line << ", \"pc\": " << hex(pc) << ", \"addr\": " << hex(addr) << ", \"size\": " << size << ", \"write\": "
         << (write ? "true" : "false") << ", \"value\": " << hex(value);
    end(line);
}

void install_cut_recorder(psprecomp::Runtime &runtime, const std::vector<psprecomp::PspImport> &imports) {
    const char *cut_path = std::getenv("MHP3RD_RECORD_CUT");
    if (cut_path == nullptr) return;
    const char *dir = std::getenv("MHP3RD_RECORD_DIR");
    if (dir == nullptr) throw psprecomp::Error("cut recorder: MHP3RD_RECORD_CUT needs MHP3RD_RECORD_DIR");
    if (std::getenv("PSPRECOMP_NO_CHAIN") == nullptr)
        throw psprecomp::Error("cut recorder: needs PSPRECOMP_NO_CHAIN=1, or calls bypass dispatch");
    std::ifstream in(cut_path);
    if (!in) throw psprecomp::Error(std::string("cut recorder: cannot read ") + cut_path);
    std::stringstream text;
    text << in.rdbuf();
    std::size_t i = 0u;
    const Json cut = parse(text.str(), i);

    Recorder &r = rec();
    r.runtime = &runtime;
    for (const Json &range : cut.at("code").array()) {
        r.code.push_back({address(range.array().at(0)), address(range.array().at(1))});
        r.ranges += (r.ranges.empty() ? "" : ",") + range.array().at(0).str() + "-" + range.array().at(1).str();
    }
    for (const auto &[entry, pointers] : cut.at("entries").object()) {
        auto &list = r.entries[address(Json{entry})];
        for (const auto &[reg, size] : pointers.object()) {
            if (reg.size() != 2u || reg[0] != 'a' || reg[1] < '0' || reg[1] > '3')
                throw psprecomp::Error("cut recorder: pointer argument must be a0-a3, not " + reg);
            list.push_back({4 + (reg[1] - '0'), static_cast<std::uint32_t>(std::get<long long>(size.value))});
        }
    }
    for (const Json &range : cut.at("data").array())
        r.data.push_back({address(range.array().at(0)), address(range.array().at(1))});
    for (const psprecomp::PspImport &import : imports)
        r.imports[import.stub_address] = runtime.nids().resolve(import.library, import.nid).value_or(
            import.library + "_" + psprecomp::hex32(import.nid));
    const std::string base = dir;
    r.events.open(base + "/events.jsonl");
    r.pcm.open(base + "/audio.pcm", std::ios::binary);
    if (!r.events || !r.pcm) throw psprecomp::Error("cut recorder: cannot write into " + base);

    load_traced(runtime, cut.at("name").str());
    for (std::uint32_t d = 0; d < kThreads * kDepth; ++d)
        runtime.register_function(kSentinel + 4u * d, &sentinel, "cut_recorder_return");
    psprecomp::set_runtime_pre_dispatch_hook(&on_dispatch);
    psprecomp::set_runtime_pre_import_hook(&pre_import);
    psprecomp::set_runtime_post_import_hook(&post_import);
    for (const Range &d : r.data) {
        const std::uint32_t guest = d.start / kPage * kPage, size = (d.end + kPage - 1u) / kPage * kPage - guest;
        std::uint8_t *host = runtime.memory().raw_pointer(guest, size);
        if (host == nullptr || reinterpret_cast<std::uintptr_t>(host) % kPage != 0u)
            throw psprecomp::Error("cut recorder: the cut's data does not map to whole host pages");
        r.spans.push_back({host, guest, size});
    }
    if (!r.spans.empty()) {
        struct sigaction action{};
        action.sa_sigaction = &on_fault;
        action.sa_flags = SA_SIGINFO;
        sigaction(SIGSEGV, &action, nullptr);
        action.sa_sigaction = &on_trap;
        sigaction(SIGTRAP, &action, nullptr);
        set_open(false);
    }
    std::cout << "[record] cut " << cut.at("name").str() << ": " << r.code.size() << " code ranges, "
              << r.entries.size() << " entries, into " << base << "\n";
}

void finish_cut_recorder() {
    Recorder &r = rec();
    if (r.runtime == nullptr) return;
    flush();
    // guest memory is freed later, which writes into its pages
    set_open(true);
    r.events.close();
    r.pcm.close();
    std::cout << "[record] " << r.seq << " events, " << r.samples << " audio samples\n";
}

void audio_output(std::uint32_t channel, std::uint32_t left, std::uint32_t right, std::span<const std::int16_t> pcm) {
    Recorder &r = rec();
    if (r.runtime == nullptr) return;
    flush();
    const std::int32_t thread = psprecomp::runtime_thread_uid();
    auto line = begin("audio_output", thread);
    line << ", \"channel\": " << channel << ", \"left\": " << left << ", \"right\": " << right
         << ", \"frames\": " << pcm.size() / 2u << ", \"offset\": " << r.samples
         << ", \"cut\": " << (r.stacks[thread].empty() ? "false" : "true");
    end(line);
    r.pcm.write(reinterpret_cast<const char *>(pcm.data()), static_cast<std::streamsize>(pcm.size_bytes()));
    r.samples += pcm.size();
}

} // namespace mhp3rd::record
