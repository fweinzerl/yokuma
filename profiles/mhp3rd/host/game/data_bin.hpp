#pragma once

#include <cstdint>
#include <optional>
#include <span>
#include <vector>

// DATA.BIN, the archive every asset and code overlay of this game comes from
// (docs/DATA_BIN.md): its directory and its obfuscation.
namespace mhp3rd::data_bin {

inline constexpr std::uint32_t kBlock = 2048u;

// The obfuscation (docs/DATA_BIN.md): an XOR keystream seeded from the block
// address at which an entry starts, then a byte substitution. `offset` is the
// position of data[0] inside the entry, so any part of an entry can be done on
// its own.
void encrypt(std::span<std::uint8_t> data, std::uint32_t block, std::uint64_t offset);
void decrypt(std::span<std::uint8_t> data, std::uint32_t block, std::uint64_t offset);
// Entries stored as they are, not obfuscated: PRX stubs and PSMF movies. The
// game tells them by their first four bytes, and so does this.
[[nodiscard]] bool verbatim_magic(std::span<const std::uint8_t> head);

// The archive's directory: where each entry starts, and the exact size of the
// entries whose size is not a whole number of blocks.
struct Directory {
    std::vector<std::uint32_t> blocks;                          // entries + 1: the last is the archive's size in blocks
    std::vector<std::pair<std::uint32_t, std::uint32_t>> sizes; // (entry, bytes), by entry
    std::uint32_t directory_blocks{};                           // blocks the directory itself takes; blocks[0]

    [[nodiscard]] std::size_t entries() const { return blocks.empty() ? 0u : blocks.size() - 1u; }
    [[nodiscard]] std::uint64_t span(std::uint32_t entry) const {
        return static_cast<std::uint64_t>(blocks[entry + 1u] - blocks[entry]) * kBlock;
    }
    [[nodiscard]] std::uint64_t size(std::uint32_t entry) const;
    [[nodiscard]] bool has_exact_size(std::uint32_t entry) const;
    [[nodiscard]] std::uint64_t archive_bytes() const {
        return blocks.empty() ? 0u : static_cast<std::uint64_t>(blocks.back()) * kBlock;
    }
    // The entry that holds archive block `block`, or -1 for the directory.
    [[nodiscard]] std::int64_t entry_at(std::uint32_t block) const;

    // Parses the archive's first `directory_blocks` blocks as stored.
    [[nodiscard]] static std::optional<Directory> parse(
        std::span<const std::uint8_t> encrypted, std::uint64_t archive_bytes);
};

} // namespace mhp3rd::data_bin
