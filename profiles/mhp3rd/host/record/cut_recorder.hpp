#pragma once

#include "psprecomp/elf32.hpp"
#include "psprecomp/runtime.hpp"

#include <cstdint>
#include <span>
#include <vector>

// MHP3RD_RECORD_CUT=FILE records every crossing of a cut's interface while the
// game runs, into the directory MHP3RD_RECORD_DIR: events.jsonl, one JSON
// object per line, and audio.pcm, the samples the audio output events point
// into. FILE is a cut description (profiles/mhp3rd/cuts/README.md). Needs
// PSPRECOMP_NO_CHAIN=1, so every call and return goes through dispatch.
namespace mhp3rd::record {

void install_cut_recorder(psprecomp::Runtime &runtime, const std::vector<psprecomp::PspImport> &imports);
void finish_cut_recorder();

// The audio output measuring point: one block handed to a channel.
void audio_output(std::uint32_t channel, std::uint32_t left, std::uint32_t right, std::span<const std::int16_t> pcm);

} // namespace mhp3rd::record
