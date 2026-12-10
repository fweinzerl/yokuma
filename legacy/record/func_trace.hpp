#pragma once

// MHP3RD_TRACE_FUNCS=FILE writes at exit, per dispatched guest pc, its count and the first and last flip it ran in:
// {"0x08800000": [count, first, last], ...}. Return addresses are dispatched too; calls within one generated unit
// bypass dispatch. Needs PSPRECOMP_NO_CHAIN=1.
namespace mhp3rd::record {

void install_func_trace();

} // namespace mhp3rd::record
