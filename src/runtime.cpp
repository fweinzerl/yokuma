#include "psprecomp/runtime.hpp"
#include "psprecomp/function_registration.hpp"
#include "psprecomp/common.hpp"
#include "psprecomp/interpreter.hpp"

#include <algorithm>
#include <array>
#include <cstdlib>
#include <cstring>
#include <iostream>
#include <sstream>
#include <vector>

namespace psprecomp {

// See Runtime::invoke_chained_direct(). Diagnostics deliberately make this
// sticky: once instrumentation has been requested, correctness matters more
// than returning to the production fast path later in the process.
bool g_runtime_chain_observers_active = false;
std::uint64_t g_runtime_starvation_interval_fast = 0u;
std::uint64_t g_runtime_thread_switch_generation_fast = 0u;

namespace {
RuntimePreImportHook g_pre_import_hook = nullptr;
RuntimePostImportHook g_post_import_hook = nullptr;
std::int32_t g_runtime_thread_uid = -1;
std::array<char, 64> g_runtime_thread_name{};
std::uint32_t g_runtime_dispatch_pc = 0u;
// The context a dispatched function or the interpreter runs in, while it
// runs: the write watch names its ra and sp, which say who stored when the
// dispatch PC only names the outermost function.
const AllegrexContext *g_runtime_dispatch_cpu = nullptr;
struct DispatchContext {
    const AllegrexContext *previous;
    explicit DispatchContext(const AllegrexContext &cpu) noexcept : previous(g_runtime_dispatch_cpu) {
        g_runtime_dispatch_cpu = &cpu;
    }
    ~DispatchContext() { g_runtime_dispatch_cpu = previous; }
    DispatchContext(const DispatchContext &) = delete;
    DispatchContext &operator=(const DispatchContext &) = delete;
};
RuntimeHeartbeatHook g_heartbeat_hook = nullptr;
std::uint64_t g_heartbeat_interval = 0u;
RuntimeStarvationHook g_starvation_hook = nullptr;
RuntimeMissingFunctionHook g_missing_function_hook = nullptr;
RuntimeUnsupportedHook g_unsupported_hook = nullptr;
std::uint64_t g_starvation_interval = 0u;
RuntimePreDispatchHook g_pre_dispatch_hook = nullptr;
RuntimePostDispatchHook g_post_dispatch_hook = nullptr;
RuntimePreChainedCallHook g_pre_chained_call_hook = nullptr;
RuntimePostChainedCallHook g_post_chained_call_hook = nullptr;
}

// Execution counter for a handful of guest addresses, armed by
// PSPRECOMP_COUNT_PC as a comma-separated list.
//
// Answering "is this routine ever reached?" needed an instrument that costs
// nothing: the existing chain tracer pushes a frame on every chained call and
// perturbed the run enough that it died before reaching the window under
// investigation.  This is a linear scan over at most eight addresses, and it
// covers both entry paths -- the outer dispatch loop and invoke_chained_call --
// because a routine reached only through chaining never appears in the outer
// dispatch profile.
namespace {
constexpr std::size_t kMaxCountedPcs = 8u;
std::array<std::uint32_t, kMaxCountedPcs> g_counted_pcs{};
std::array<std::uint64_t, kMaxCountedPcs> g_counted_pc_hits{};
std::size_t g_counted_pc_size = 0u;
bool g_counted_pcs_loaded = false;

void load_counted_pcs() {
    if (g_counted_pcs_loaded) return;
    g_counted_pcs_loaded = true;
    const char *text = std::getenv("PSPRECOMP_COUNT_PC");
    if (text == nullptr || *text == '\0') return;
    const std::string list(text);
    std::size_t begin = 0u;
    while (begin < list.size() && g_counted_pc_size < kMaxCountedPcs) {
        const std::size_t comma = list.find(',', begin);
        const std::string item = list.substr(begin, comma == std::string::npos ? std::string::npos : comma - begin);
        char *end = nullptr;
        const unsigned long value = std::strtoul(item.c_str(), &end, 0);
        if (end != item.c_str() && *end == '\0') g_counted_pcs[g_counted_pc_size++] = static_cast<std::uint32_t>(value);
        if (comma == std::string::npos) break;
        begin = comma + 1u;
    }
    if (g_counted_pc_size != 0u) g_runtime_chain_observers_active = true;
}

inline void count_pc(std::uint32_t pc) noexcept {
    for (std::size_t index = 0u; index < g_counted_pc_size; ++index)
        if (g_counted_pcs[index] == pc) {
            ++g_counted_pc_hits[index];
            return;
        }
}
}

void report_counted_pcs() {
    for (std::size_t index = 0u; index < g_counted_pc_size; ++index)
        std::cerr << "[count-pc] pc=" << hex32(g_counted_pcs[index]) << " hits=" << g_counted_pc_hits[index] << "\n";
}

void set_runtime_heartbeat_hook(RuntimeHeartbeatHook hook, std::uint64_t interval) noexcept {
    g_heartbeat_hook = interval != 0u ? hook : nullptr;
    g_heartbeat_interval = interval;
}

void set_runtime_unsupported_hook(RuntimeUnsupportedHook hook) noexcept {
    g_unsupported_hook = hook;
}

void set_runtime_missing_function_hook(RuntimeMissingFunctionHook hook) noexcept {
    g_missing_function_hook = hook;
}

void set_runtime_starvation_hook(RuntimeStarvationHook hook, std::uint64_t interval) noexcept {
    g_starvation_hook = interval != 0u ? hook : nullptr;
    g_starvation_interval = interval;
    g_runtime_starvation_interval_fast = g_starvation_hook != nullptr ? interval : 0u;
}

void set_runtime_pre_dispatch_hook(RuntimePreDispatchHook hook) noexcept {
    g_pre_dispatch_hook = hook;
}
void set_runtime_post_dispatch_hook(RuntimePostDispatchHook hook) noexcept {
    g_post_dispatch_hook = hook;
}
void set_runtime_pre_chained_call_hook(RuntimePreChainedCallHook hook) noexcept {
    g_pre_chained_call_hook = hook;
    if (hook != nullptr) g_runtime_chain_observers_active = true;
}
void set_runtime_post_chained_call_hook(RuntimePostChainedCallHook hook) noexcept {
    g_post_chained_call_hook = hook;
    if (hook != nullptr) g_runtime_chain_observers_active = true;
}

void set_runtime_pre_import_hook(RuntimePreImportHook hook) noexcept {
    g_pre_import_hook = hook;
}
void set_runtime_post_import_hook(RuntimePostImportHook hook) noexcept {
    g_post_import_hook = hook;
}
void set_runtime_thread_identity(std::int32_t uid, const std::string &name) noexcept {
    if (uid != g_runtime_thread_uid) ++g_runtime_thread_switch_generation_fast;
    g_runtime_thread_uid = uid;
    g_runtime_thread_name.fill('\0');
    const std::size_t count = std::min(name.size(), g_runtime_thread_name.size() - 1u);
    std::memcpy(g_runtime_thread_name.data(), name.data(), count);
}
std::int32_t runtime_thread_uid() noexcept {
    return g_runtime_thread_uid;
}
const char *runtime_thread_name() noexcept {
    return g_runtime_thread_name.data();
}
std::uint32_t runtime_dispatch_pc() noexcept {
    return g_runtime_dispatch_pc;
}
std::uint32_t runtime_dispatch_register(unsigned index) noexcept {
    return g_runtime_dispatch_cpu != nullptr && index < 32u ? g_runtime_dispatch_cpu->gpr[index] : 0u;
}
RuntimeExecutionContextToken capture_runtime_execution_context() noexcept {
    return RuntimeExecutionContextToken{g_runtime_thread_uid, g_runtime_thread_switch_generation_fast};
}
bool runtime_execution_context_matches(RuntimeExecutionContextToken token) noexcept {
    return token.thread_uid == g_runtime_thread_uid &&
        token.switch_generation == g_runtime_thread_switch_generation_fast;
}
std::uint64_t runtime_thread_switch_generation() noexcept {
    return g_runtime_thread_switch_generation_fast;
}
bool runtime_thread_switch_generation_matches(std::uint64_t generation) noexcept {
    return generation == g_runtime_thread_switch_generation_fast;
}

namespace {
thread_local Runtime *registration_runtime{};
thread_local FunctionRegistrationObserver registration_observer{};
}
FunctionRegistrationScope::FunctionRegistrationScope(Runtime &runtime, FunctionRegistrationObserver observer)
    : previous_runtime_(registration_runtime), previous_observer_(registration_observer) {
    registration_runtime = &runtime;
    registration_observer = observer;
}
FunctionRegistrationScope::~FunctionRegistrationScope() {
    registration_runtime = previous_runtime_;
    registration_observer = previous_observer_;
}

Runtime::Runtime(std::uint32_t ram_size) : memory_(ram_size) {
    // Most commercial PSP titles use a few hundred import stubs. Seed a small
    // binding table so first use of a late-numbered import does not reallocate
    // in the middle of guest execution; larger profiles can still grow it.
    import_bindings_.resize(256u, nullptr);
    hle_histogram_enabled_ = std::getenv("PSPRECOMP_HLE_HISTOGRAM") != nullptr;
#if defined(PSPRECOMP_AOT_PRODUCTION_FASTPATHS)
    track_dispatch_counters_ = false;
#else
    track_dispatch_counters_ = std::getenv("PSPRECOMP_COUNT_PC") != nullptr;
#endif
    // PSPRECOMP_NO_CHAIN disables cross-unit chaining outright.
    chain_depth_limit_ = 48u;
    if (std::getenv("PSPRECOMP_NO_CHAIN") != nullptr) chain_depth_limit_ = 0u;
}

namespace {
// The six registers the dispatch error messages print are rarely enough to tell
// which operand produced a bad guest address.  Note that the hot-register cache
// (r2/r4-r7/r29/r31) is only materialized back into AllegrexContext by the
// generated outer wrapper on a normal return -- an exception unwinds past that
// flush, so exactly those six read stale here.  Every other register, including
// the callee-saved ones, is current.
void append_gpr_dump(std::ostringstream &message, const AllegrexContext &ctx) {
    static const char *const kGprNames[32] = {"zero", "at", "v0", "v1", "a0", "a1", "a2", "a3", "t0", "t1", "t2", "t3",
        "t4", "t5", "t6", "t7", "s0", "s1", "s2", "s3", "s4", "s5", "s6", "s7", "t8", "t9", "k0", "k1", "gp", "sp",
        "fp", "ra"};
    message << "\n  gpr:";
    for (std::size_t index = 0u; index < 32u; ++index) {
        if (index % 8u == 0u) message << "\n   ";
        message << ' ' << kGprNames[index] << '=' << hex32(ctx.gpr[index]);
    }
    message << "\n  (r2/r4-r7/r29/r31 may be stale: hot-register cache not flushed on unwind)";
}
}

bool Runtime::run_starvation_boundary(AllegrexContext &ctx) {
    const std::uint64_t interval = g_runtime_starvation_interval_fast;
    // A pause keeps the registers of the dispatch that paused, so no preemption
    if (g_starvation_hook == nullptr || interval == 0u || paused_) return true;
    // Preserve excess work if a context switch deferred several boundaries.
    dispatches_since_import_ -= std::min(dispatches_since_import_, interval);
    const RuntimeExecutionContextToken before = capture_runtime_execution_context();
    g_starvation_hook(*this, ctx);
    const bool same_context = runtime_execution_context_matches(before);
    if (!same_context) chain_context_invalidated_ = true;
    return same_context;
}

bool Runtime::run_interpreter_fallback(AllegrexContext &ctx) {
    if (!interpreter_fallback_enabled()) return false;
    // Each entry is bounded, so a long interpreted stretch still returns to the
    // dispatcher often enough for the starvation hook to preempt the thread.
    const DispatchContext dispatching(ctx);
    return interpret_allegrex(*this, ctx) != InterpreterExit::Unreachable;
}

bool Runtime::account_dispatch_work(AllegrexContext &ctx, bool allow_preemption) {
#if !defined(PSPRECOMP_AOT_PRODUCTION_FASTPATHS)
    if (track_dispatch_counters_) ++dispatch_work_count_;
#endif
    const std::uint64_t interval = g_runtime_starvation_interval_fast;
    if (interval == 0u) return true;
    ++dispatches_since_import_;
    if (!allow_preemption || dispatches_since_import_ < interval) return true;
    return run_starvation_boundary(ctx);
}

bool Runtime::invoke_chained_call(AllegrexContext &ctx, GuestMemory::AotFastView *shared_aot_mem) {
#if !defined(PSPRECOMP_AOT_PRODUCTION_FASTPATHS)
    count_pc(ctx.pc);
#endif
    if (chain_depth_ >= chain_depth_limit_) return false;

    // Indirect jalr/vcall targets usually land in ordinary generated code too.
    // Prefer the tiny dense unit table. Units overlapped by a host/import
    // replacement are poisoned and fall back to exact PC lookup. Ownership is
    // still guarded on every native chain frame because a nested descendant
    // can cross the scheduler boundary even when this immediate unit is clean.
    // dynamic JR/JALR chains used to canonicalize the same target
    // twice: once in lookup_generated_unit() and again to locate the compact
    // direct-entry function. Do the dense generated-unit probe once and reuse
    // its unit index for both function and entry lookup.
    RecompiledFunction function = nullptr;
    RecompiledEntryFunction entry_function = nullptr;
    if (generated_unit_layout_valid_ && generated_unit_span_ != 0u) {
        const std::uint32_t canonical_pc = memory_.canonical(ctx.pc);
        if (canonical_pc >= generated_unit_base_) {
            const std::uint32_t unit_delta = canonical_pc - generated_unit_base_;
            const std::uint32_t unit_index =
                generated_unit_span_ == 16384u ? (unit_delta >> 14u) : (unit_delta / generated_unit_span_);
            if (unit_index < kGeneratedUnitFastCapacity) {
                function = generated_units_[unit_index];
                if (function != nullptr && shared_aot_mem != nullptr && generated_unit_disabled_[unit_index] == 0u)
                    entry_function = generated_unit_entries_[unit_index];
            }
        }
    }
    if (function == nullptr) {
        const std::uint32_t delta = memory_.canonical(ctx.pc) - direct_base_;
        if ((delta & 3u) != 0u) return false;
        const std::size_t index = static_cast<std::size_t>(delta) / 4u;
        if (index >= direct_chainable_.size()) return false;
        function = direct_chainable_[index];
        if (function == nullptr) return false;
    }

    const std::uint32_t target_pc = ctx.pc;
    const std::uint32_t native_depth = chain_depth_;
    // Always guard execution-context ownership. Even a clean generated unit can
    // reach a nested direct chain whose scheduler boundary switches PSP thread.
    // guarded every native chain frame; accidentally weakened
    // that invariant for the dense generated-unit path.
    // Generation alone is sufficient: it increments on every PSP thread
    // ownership change. Avoid constructing/checking a two-field token on every
    // dynamic native chain boundary in the city hot path.
    const std::uint64_t caller_generation = g_runtime_thread_switch_generation_fast;
#if !defined(PSPRECOMP_AOT_PRODUCTION_FASTPATHS)
    if (g_pre_chained_call_hook != nullptr) g_pre_chained_call_hook(*this, ctx, target_pc, native_depth);
#endif
    struct DepthGuard {
        std::uint32_t &depth;
        explicit DepthGuard(std::uint32_t &value) : depth(value) { ++depth; }
        ~DepthGuard() { --depth; }
    } guard(chain_depth_);
    if (entry_function != nullptr && shared_aot_mem != nullptr) {
        entry_function(*this, ctx, 0u, *shared_aot_mem);
    } else {
        function(*this, ctx);
    }
#if !defined(PSPRECOMP_AOT_PRODUCTION_FASTPATHS)
    if (g_post_chained_call_hook != nullptr) g_post_chained_call_hook(*this, ctx, target_pc, native_depth);
#endif

    // Dynamic targets may enter a profile/native function which switches PSP
    // ownership without passing through run_starvation_boundary(). Keep the
    // generation guard here even in production; compile-time direct chains use
    // chain_context_invalidated_ and retain their cheaper hot path.
    if (caller_generation != g_runtime_thread_switch_generation_fast) {
        (void)account_dispatch_work(ctx, false);
        return false;
    }
    return account_dispatch_work(ctx, true);
}

bool Runtime::invoke_chained_unit(
    AllegrexContext &ctx, std::uint32_t unit_index, GuestMemory::AotFastView *shared_aot_mem) {
#if !defined(PSPRECOMP_AOT_PRODUCTION_FASTPATHS)
    count_pc(ctx.pc);
#endif
    if (chain_depth_ >= chain_depth_limit_) return false;
    if (unit_index >= kGeneratedUnitFastCapacity || !generated_unit_layout_valid_) return false;
    RecompiledFunction function = generated_units_[unit_index];
    if (function == nullptr) return false;

    const std::uint32_t target_pc = ctx.pc;
    const std::uint32_t native_depth = chain_depth_;
    const std::uint64_t caller_generation = g_runtime_thread_switch_generation_fast;
#if !defined(PSPRECOMP_AOT_PRODUCTION_FASTPATHS)
    if (g_pre_chained_call_hook != nullptr) g_pre_chained_call_hook(*this, ctx, target_pc, native_depth);
#endif
    struct DepthGuard {
        std::uint32_t &depth;
        explicit DepthGuard(std::uint32_t &value) : depth(value) { ++depth; }
        ~DepthGuard() { --depth; }
    } guard(chain_depth_);
    if (shared_aot_mem != nullptr && generated_unit_entries_[unit_index] != nullptr) {
        generated_unit_entries_[unit_index](*this, ctx, 0u, *shared_aot_mem);
    } else {
        function(*this, ctx);
    }
#if !defined(PSPRECOMP_AOT_PRODUCTION_FASTPATHS)
    if (g_post_chained_call_hook != nullptr) g_post_chained_call_hook(*this, ctx, target_pc, native_depth);
#endif

    // A descendant scheduler boundary may have switched the PSP context while
    // this frame was active. Never let a stale native caller resume it.
    if (caller_generation != g_runtime_thread_switch_generation_fast) {
        (void)account_dispatch_work(ctx, false);
        return false;
    }
    return account_dispatch_work(ctx, true);
}

void Runtime::register_generated_unit(std::uint32_t unit_index, std::uint32_t unit_address, std::uint32_t unit_span,
    RecompiledFunction function, RecompiledEntryFunction entry_function) {
    if (function == nullptr || unit_span == 0u || !generated_unit_layout_valid_) return;
    if (unit_index >= kGeneratedUnitFastCapacity) return;
    const std::uint32_t canonical_address = memory_.canonical(unit_address);
    const std::uint64_t offset = static_cast<std::uint64_t>(unit_index) * unit_span;
    if (canonical_address < offset) return;
    const std::uint32_t base = canonical_address - static_cast<std::uint32_t>(offset);
    if (generated_unit_span_ == 0u) {
        generated_unit_base_ = base;
        generated_unit_span_ = unit_span;
    } else if (generated_unit_base_ != base || generated_unit_span_ != unit_span) {
        // Mixed automatic-codegen layouts are unsupported. Permanently disable
        // the optional dense path for this Runtime; exact PC dispatch remains.
        generated_units_.fill(nullptr);
        generated_unit_disabled_.fill(0u);
        generated_unit_base_ = 0u;
        generated_unit_span_ = 0u;
        generated_unit_layout_valid_ = false;
        return;
    }
    if (generated_unit_disabled_[unit_index] == 0u) generated_units_[unit_index] = function;
    generated_unit_entries_[unit_index] = entry_function;
}

bool Runtime::invoke_isolated_aot(std::uint32_t address, AllegrexContext &ctx) {
    const RecompiledFunction function = lookup_function(address);
    if (function == nullptr) return false;
    ctx.pc = address;
    function(*this, ctx);
    ctx.gpr[0] = 0u;
    return true;
}

std::vector<std::pair<std::string, std::uint64_t>> Runtime::hle_histogram() const {
    std::vector<std::pair<std::string, std::uint64_t>> entries(hle_histogram_.begin(), hle_histogram_.end());
    std::sort(entries.begin(), entries.end(), [](const auto &left, const auto &right) {
        if (left.second != right.second) return left.second > right.second;
        return left.first < right.first;
    });
    return entries;
}

void Runtime::report_hle_histogram(std::size_t limit) const {
    if (!hle_histogram_enabled_) return;
    const auto entries = hle_histogram();
    std::uint64_t total = 0u;
    for (const auto &entry : entries) total += entry.second;
    std::cerr << "[hle-histogram] unique=" << entries.size() << " calls=" << total << "\n";
    for (std::size_t index = 0; index < std::min(limit, entries.size()); ++index) {
        const auto &entry = entries[index];
        std::cerr << "[hle-histogram] " << entry.first << " count=" << entry.second << " name="
                  << nids_
                         .resolve(entry.first.substr(0, entry.first.find(':')),
                             static_cast<std::uint32_t>(
                                 std::strtoul(entry.first.substr(entry.first.find(':') + 1u).c_str(), nullptr, 16)))
                         .value_or("unknown")
                  << "\n";
    }
}
NidRegistry &Runtime::nids() noexcept {
    return nids_;
}
const NidRegistry &Runtime::nids() const noexcept {
    return nids_;
}

void Runtime::register_function(std::uint32_t address, RecompiledFunction function, std::string name) {
    if (!function) throw Error("Attempted to register a null recompiled function");
    if (registration_runtime == this && registration_observer) registration_observer(*this, address, function, name);
    functions_[address] = FunctionEntry{function, std::move(name)};
    const std::uint32_t c = memory_.canonical(address);
    if ((c & 3u) != 0u || c < GuestMemory::kPhysicalBase) return;

    // The direct table covers only the window that actually holds registered
    // code.  Spanning the whole 32 MiB of guest RAM made it a 64 MiB array that
    // every outer dispatch probed at an effectively random offset, so the hot
    // path took a cache/TLB miss per dispatch.  Growing on demand keeps it at
    // the size of the executable image instead.
    constexpr std::size_t chunk = 1024u * 1024u / 4u;
    const auto shift_forward = [](std::vector<RecompiledFunction> &table, std::size_t slots) {
        std::vector<RecompiledFunction> grown(table.size() + slots, nullptr);
        std::copy(table.begin(), table.end(), grown.begin() + static_cast<std::ptrdiff_t>(slots));
        table = std::move(grown);
    };
    if (direct_functions_.empty()) {
        direct_base_ = c & ~0xFFFFFu; // 1 MiB-aligned window start
        direct_functions_.assign(chunk, nullptr);
        direct_chainable_.assign(chunk, nullptr);
    } else if (c < direct_base_) {
        const std::size_t slots = static_cast<std::size_t>(direct_base_ - (c & ~0xFFFFFu)) / 4u;
        shift_forward(direct_functions_, slots);
        shift_forward(direct_chainable_, slots);
        direct_base_ = c & ~0xFFFFFu;
    }
    const std::size_t index = static_cast<std::size_t>(c - direct_base_) / 4u;
    if (index >= direct_functions_.size()) {
        const std::size_t grown = ((index / chunk) + 1u) * chunk;
        direct_functions_.resize(grown, nullptr);
        direct_chainable_.resize(grown, nullptr);
    }
    direct_functions_[index] = function;
    // Import wrappers and HLE entries are deliberately excluded: chaining must
    // never run one inline, because they are where thread switches happen.
    // Assign unconditionally -- an import stub can also be covered by a unit,
    // and a later import registration has to clear the earlier unit pointer or
    // chaining would keep running the raw code instead of the wrapper.
    const auto &registered = functions_[address].name;
    const bool chainable = registered.starts_with("recomp_unit_");
    direct_chainable_[index] = chainable ? function : nullptr;

    if (!chainable && generated_unit_span_ != 0u && c >= generated_unit_base_) {
        const std::uint32_t unit_delta = c - generated_unit_base_;
        const std::size_t unit_index = static_cast<std::size_t>(unit_delta / generated_unit_span_);
        if (unit_index < kGeneratedUnitFastCapacity) {
            generated_unit_disabled_[unit_index] = 1u;
            generated_units_[unit_index] = nullptr;
        }
    }
}

Runtime::RecompiledFunction Runtime::lookup_function(std::uint32_t address) const noexcept {
    const std::uint32_t c = memory_.canonical(address);
    const std::uint32_t delta = c - direct_base_;
    if ((delta & 3u) == 0u) {
        const std::size_t index = static_cast<std::size_t>(delta) / 4u;
        if (index < direct_functions_.size()) return direct_functions_[index];
    }
    const auto found = functions_.find(address);
    return found != functions_.end() ? found->second.function : nullptr;
}

Runtime::RecompiledFunction Runtime::lookup_generated_unit(std::uint32_t address) const noexcept {
    if (!generated_unit_layout_valid_ || generated_unit_span_ == 0u) return nullptr;
    const std::uint32_t c = memory_.canonical(address);
    if (c < generated_unit_base_) return nullptr;
    const std::uint32_t delta = c - generated_unit_base_;
    const std::size_t unit_index = generated_unit_span_ == 16384u
        ? static_cast<std::size_t>(delta >> 14u)
        : static_cast<std::size_t>(delta / generated_unit_span_);
    if (unit_index >= kGeneratedUnitFastCapacity) return nullptr;
    return generated_units_[unit_index];
}

const Runtime::FunctionEntry *Runtime::lookup_entry(std::uint32_t address) const noexcept {
    const auto found = functions_.find(address);
    return found != functions_.end() ? &found->second : nullptr;
}

std::string Runtime::hle_key(std::string_view library, std::uint32_t nid) {
    std::string key;
    key.reserve(library.size() + 11u);
    key.append(library);
    key.push_back(':');
    key.append(hex32(nid));
    return key;
}

void Runtime::register_hle(std::string library, std::uint32_t nid, HleFunction function) {
    hle_[std::move(library)][nid] = std::move(function);
}

bool Runtime::has_function(std::uint32_t address) const {
    return lookup_function(address) != nullptr;
}
std::size_t Runtime::function_count() const noexcept {
    return functions_.size();
}

void Runtime::set_game_root(std::filesystem::path root) {
    game_root_ = std::filesystem::weakly_canonical(std::move(root));
}
const std::filesystem::path &Runtime::game_root() const noexcept {
    return game_root_;
}

std::filesystem::path Runtime::translate_path(const std::string &psp_path) const {
    std::string relative = psp_path;
    const auto colon = relative.find(':');
    if (colon != std::string::npos) relative.erase(0, colon + 1u);
    while (!relative.empty() && (relative.front() == '/' || relative.front() == '\\')) relative.erase(relative.begin());
    std::replace(relative.begin(), relative.end(), '\\', '/');
    std::filesystem::path clean;
    for (const auto &part : std::filesystem::path(relative)) {
        if (part == "..") throw Error("Rejected PSP path traversal: " + psp_path);
        if (part != ".") clean /= part;
    }
    return game_root_ / clean;
}

void Runtime::run(std::uint32_t entry, std::uint64_t max_dispatches) {
    stopped_ = paused_ = false;
    stop_reason_.clear();
    cpu_.pc = entry;
    load_counted_pcs();
    const RuntimeHeartbeatHook heartbeat = g_heartbeat_hook;
    const std::uint64_t heartbeat_every = heartbeat != nullptr ? g_heartbeat_interval : 0u;
    std::uint64_t next_heartbeat = heartbeat_every;
    const RuntimeStarvationHook starvation = g_starvation_hook;
    const std::uint64_t starvation_every = starvation != nullptr ? g_starvation_interval : 0u;
    for (std::uint64_t executed_dispatches = 0u; executed_dispatches < max_dispatches && !stopped_;
         ++executed_dispatches) {
        const std::uint32_t before = cpu_.pc;
        chain_context_invalidated_ = false;
        const std::int32_t dispatch_thread_uid = g_runtime_thread_uid;
        // Most outer dispatches are ordinary AOT PCs.  Resolve those
        // through the tiny generated-unit table first; the old per-PC
        // table spans several MiB and an effectively random probe here can
        // cost a cache/TLB miss at every outer return.  Any unit containing
        // a host/import override is poisoned at registration and falls
        // back to exact per-PC dispatch automatically.
        RecompiledFunction function = lookup_generated_unit(before);
        if (function == nullptr) function = lookup_function(before);
        if (function == nullptr && g_missing_function_hook != nullptr && g_missing_function_hook(*this, cpu_, before)) {
            function = lookup_function(before);
        }
        if (function == nullptr) {
            if (!run_interpreter_fallback(cpu_)) {
                stop("No recompiled function registered at " + hex32(before));
                break;
            }
        } else {
            g_runtime_dispatch_pc = before;
            count_pc(before);
            if (g_pre_dispatch_hook != nullptr) g_pre_dispatch_hook(*this, cpu_, before, dispatch_thread_uid);
            try {
                const DispatchContext dispatching(cpu_);
                function(*this, cpu_);
            } catch (const Error &e) {
                const FunctionEntry *function_entry = lookup_entry(before);
                const std::string name = function_entry != nullptr ? function_entry->name : "unknown";
                std::ostringstream message;
                message << e.what() << " while executing " << name << " dispatch=" << hex32(before)
                        << " guest_pc=" << hex32(cpu_.pc) << " (a0=" << hex32(cpu_.gpr[4])
                        << ", a1=" << hex32(cpu_.gpr[5]) << ", a2=" << hex32(cpu_.gpr[6])
                        << ", a3=" << hex32(cpu_.gpr[7]) << ", sp=" << hex32(cpu_.gpr[29])
                        << ", ra=" << hex32(cpu_.gpr[31]) << ")";
                append_gpr_dump(message, cpu_);
                throw Error(message.str());
            }
            // `$zero` is enforced at every generated/HLE write site, so the
            // outer dispatch leaves the context register cache line clean.
            if (!stopped_ && g_post_dispatch_hook != nullptr)
                g_post_dispatch_hook(*this, cpu_, before, dispatch_thread_uid);
        }
        if (heartbeat_every != 0u && executed_dispatches + 1u >= next_heartbeat) {
            heartbeat(executed_dispatches + 1u, cpu_.pc);
            next_heartbeat += heartbeat_every;
        }
        if (starvation_every != 0u) (void)account_dispatch_work(cpu_, true);
    }
    if (paused_) stopped_ = false;
    else if (!stopped_ && max_dispatches != 0u) stop("Dispatch limit reached at " + hex32(cpu_.pc));
}

void Runtime::stop(std::string reason) {
    stopped_ = true;
    paused_ = false;
    stop_reason_ = std::move(reason);
}
void Runtime::pause() noexcept {
    stopped_ = paused_ = true;
}
bool Runtime::paused() const noexcept {
    return paused_;
}
bool Runtime::stopped() const noexcept {
    return stopped_;
}
const std::string &Runtime::stop_reason() const noexcept {
    return stop_reason_;
}

void Runtime::unsupported(std::uint32_t pc, std::uint32_t instruction, const std::string &reason) {
    // Overlaid code can make a previously generated address invalid. Give the
    // profile a chance to replace it and resume at the same guest PC.
    if (g_unsupported_hook != nullptr && g_unsupported_hook(*this, cpu_, pc, instruction)) {
        cpu_.pc = pc;
        return;
    }
    stop("Unsupported Allegrex instruction " + hex32(instruction) + " at " + hex32(pc) + ": " + reason);
}

void Runtime::arithmetic_overflow(std::uint32_t pc, std::uint32_t instruction) {
    stop("Allegrex arithmetic overflow for " + hex32(instruction) + " at " + hex32(pc));
}

void Runtime::unregister_functions(std::uint32_t start, std::uint32_t end) {
    for (auto it = functions_.begin(); it != functions_.end();) {
        if (it->first < start || it->first >= end) {
            ++it;
            continue;
        }
        const std::uint32_t c = memory_.canonical(it->first);
        if (c >= direct_base_) {
            const std::size_t index = static_cast<std::size_t>(c - direct_base_) / 4u;
            if (index < direct_functions_.size()) {
                direct_functions_[index] = nullptr;
                direct_chainable_[index] = nullptr;
            }
        }
        it = functions_.erase(it);
    }
}

void Runtime::register_native_fast_path(std::uint32_t address, NativeFastPath function) {
    const std::uint32_t canonical_address = memory_.canonical(address);
    if (!function) {
        native_fast_paths_.erase(canonical_address);
        return;
    }
    native_fast_paths_[canonical_address] = std::move(function);
}

void Runtime::invoke_native_fast_path(std::uint32_t address, AllegrexContext &ctx) {
    const std::uint32_t canonical_address = memory_.canonical(address);
    const std::uint32_t current_pc = memory_.canonical(ctx.pc);

    // A profile may use this entry at an indirect call site whose target varies.
    // If the current target is not the registered native leaf, preserve the old
    // low-overhead direct-chainable fallback without exposing profile details.
    if (current_pc != canonical_address) {
        if (current_pc < direct_base_) return;
        const std::uint32_t delta = current_pc - direct_base_;
        if ((delta & 3u) != 0u) return;
        const std::size_t index = static_cast<std::size_t>(delta) / 4u;
        if (index >= direct_chainable_.size()) return;
        const RecompiledFunction target_function = direct_chainable_[index];
        if (target_function == nullptr) return;
        target_function(*this, ctx);
        ctx.gpr[0] = 0u;
        return;
    }

    const auto fast = native_fast_paths_.find(canonical_address);
    if (fast != native_fast_paths_.end()) {
        fast->second(*this, ctx);
        ctx.gpr[0] = 0u;
        return;
    }

    // Missing profile registration is safe: execute the generated AOT body.
    const RecompiledFunction original = lookup_function(canonical_address);
    if (original == nullptr) throw Error("Missing AOT function for native fast path " + hex32(canonical_address));
    original(*this, ctx);
    ctx.gpr[0] = 0u;
}

void Runtime::invoke_import_cached(
    std::uint32_t slot, std::string_view library, std::uint32_t nid, AllegrexContext &ctx) {
    if (hle_histogram_enabled_) ++hle_histogram_[hle_key(library, nid)];
    if (g_pre_import_hook != nullptr && g_pre_import_hook(*this, ctx)) return;

    const HleFunction *bound = slot < import_bindings_.size() ? import_bindings_[slot] : nullptr;
    if (bound == nullptr) {
        const auto library_it = hle_.find(library);
        const auto function_it = library_it != hle_.end() ? library_it->second.find(nid) : HleLibrary::const_iterator{};
        if (library_it == hle_.end() || function_it == library_it->second.end()) {
            const std::string library_name(library);
            const auto name = nids_.resolve(library_name, nid).value_or(hex32(nid));
            stop("Missing HLE import " + library_name + "::" + name);
            return;
        }
        if (slot >= import_bindings_.size()) import_bindings_.resize(static_cast<std::size_t>(slot) + 1u, nullptr);
        bound = &function_it->second;
        import_bindings_[slot] = bound;
    }

    (*bound)(*this, ctx);
    if (!stopped_ && g_post_import_hook != nullptr) g_post_import_hook(*this, ctx);
}

void Runtime::invoke_import(std::string_view library, std::uint32_t nid, AllegrexContext &ctx) {
    // PSPRECOMP_HLE_HISTOGRAM distinguishes a genuine synchronous workload from
    // a kernel-wait livelock: real translated work barely calls into the HLE,
    // while a thread spinning on an operation the host never completes shows up
    // as a huge count on one or two wait imports.
    if (hle_histogram_enabled_) ++hle_histogram_[hle_key(library, nid)];
    if (g_pre_import_hook != nullptr && g_pre_import_hook(*this, ctx)) return;
    const auto library_it = hle_.find(library);
    const auto function_it = library_it != hle_.end() ? library_it->second.find(nid) : HleLibrary::const_iterator{};
    if (library_it == hle_.end() || function_it == library_it->second.end()) {
        const std::string library_name(library);
        const auto name = nids_.resolve(library_name, nid).value_or(hex32(nid));
        stop("Missing HLE import " + library_name + "::" + name);
        return;
    }
    function_it->second(*this, ctx);
    if (!stopped_ && g_post_import_hook != nullptr) g_post_import_hook(*this, ctx);
}

AllegrexContext &Runtime::cpu() noexcept {
    return cpu_;
}
const AllegrexContext &Runtime::cpu() const noexcept {
    return cpu_;
}

} // namespace psprecomp
