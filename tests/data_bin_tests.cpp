// DATA.BIN's obfuscation and directory (game/data_bin.hpp) on synthetic bytes.
#include "game/data_bin.hpp"

#include <cstdio>
#include <random>
#include <vector>

namespace db = mhp3rd::data_bin;
using Bytes = std::vector<std::uint8_t>;

namespace {

int failures = 0;

void check(bool condition, const char *what) {
    std::printf("%s %s\n", condition ? "ok  " : "FAIL", what);
    if (!condition) ++failures;
}

Bytes pattern(std::size_t size, std::uint32_t seed) {
    std::mt19937 random(seed);
    Bytes bytes(size);
    for (std::uint8_t &b : bytes) b = static_cast<std::uint8_t>(random());
    return bytes;
}

void put32(Bytes &bytes, std::size_t at, std::uint32_t value) {
    for (unsigned i = 0; i < 4u; ++i) bytes[at + i] = static_cast<std::uint8_t>(value >> (8u * i));
}

void test_cipher() {
    const Bytes plain = pattern(10007, 3);
    Bytes data = plain;
    db::encrypt(data, 0x12345u, 0u);
    check(data != plain, "encrypting changes the bytes");
    // Any split into pieces, even unaligned, gives the same bytes.
    Bytes pieces = plain;
    std::size_t at = 0u;
    for (const std::size_t size : {3u, 1u, 4096u, 5u, 131u}) {
        db::encrypt(std::span(pieces).subspan(at, size), 0x12345u, at);
        at += size;
    }
    db::encrypt(std::span(pieces).subspan(at), 0x12345u, at);
    check(pieces == data, "a keystream started at any byte matches");
    db::decrypt(data, 0x12345u, 0u);
    check(data == plain, "decrypting restores the bytes");
    Bytes zero = plain, seeded = plain;
    db::encrypt(zero, 0u, 0u);
    db::encrypt(seeded, 0x10000u, 0u); // low half 0: its default seed
    check(zero != seeded, "each half has its own default seed");
    const std::uint8_t psmf[] = {'P', 'S', 'M', 'F', '0'};
    check(db::verbatim_magic(psmf) && !db::verbatim_magic(std::span(psmf, 3)), "verbatim entries by magic");
}

void test_directory() {
    // Two directory blocks, entries at blocks 2, 3 and 5, archive ends at 8;
    // entry 1 is 3000 bytes.
    Bytes plain(2u * db::kBlock, 0u);
    const std::uint32_t words[] = {2u, 3u, 5u, 8u, 1u, 3000u};
    for (std::size_t i = 0; i < std::size(words); ++i) put32(plain, i * 4u, words[i]);
    Bytes stored = plain;
    db::encrypt(stored, 0u, 0u);
    const auto d = db::Directory::parse(stored, 8u * db::kBlock);
    check(d && d->entries() == 3u, "three entries");
    check(d && d->size(0) == db::kBlock && d->size(1) == 3000u && d->size(2) == 3u * db::kBlock,
        "whole-block and exact sizes");
    check(d && d->entry_at(1) == -1 && d->entry_at(4) == 1 && d->entry_at(7) == 2, "entry at a block");
    check(!db::Directory::parse(stored, 9u * db::kBlock), "a directory not ending at the archive's size is refused");
    check(!db::Directory::parse(std::span(stored).first(100), 8u * db::kBlock), "a truncated directory is refused");
}

} // namespace

int main() {
    test_cipher();
    test_directory();
    std::printf("%s\n", failures == 0 ? "all DATA.BIN checks passed" : "DATA.BIN checks FAILED");
    return failures == 0 ? 0 : 1;
}
