#include "install/user_data.hpp"

#include "psprecomp/common.hpp"

#include <fstream>
#include <string>
#include <utility>

namespace mhp3rd::install {
namespace {

std::filesystem::path &directory() {
    static std::filesystem::path value;
    return value;
}

std::string trim(const std::string &text) {
    const auto first = text.find_first_not_of(" \t\r\n");
    if (first == std::string::npos) return {};
    const auto last = text.find_last_not_of(" \t\r\n");
    return text.substr(first, last - first + 1u);
}

} // namespace

void set_game_directory(std::filesystem::path dir) {
    directory() = std::move(dir);
}

const std::filesystem::path &game_directory() {
    if (directory().empty()) throw psprecomp::Error("game directory used before it was set");
    return directory();
}

SettingsEntries read_settings_file(const std::filesystem::path &dir) {
    SettingsEntries entries;
    std::ifstream in(dir / kSettingsFile);
    std::string line;
    while (std::getline(in, line)) {
        line = trim(line);
        if (line.empty() || line[0] == '#') continue;
        const auto equals = line.find('=');
        if (equals == std::string::npos) continue;
        const std::string key = trim(line.substr(0, equals));
        if (!key.empty()) entries[key] = trim(line.substr(equals + 1u));
    }
    return entries;
}

void write_settings_file(const std::filesystem::path &dir, const SettingsEntries &entries) {
    const std::filesystem::path target = dir / kSettingsFile;
    const std::filesystem::path partial = dir / (std::string(kSettingsFile) + ".part");
    {
        std::ofstream out(partial, std::ios::trunc);
        out << "# Written by yokuma's in-game menu (Esc, or L3+R3 on a gamepad).\n";
        for (const auto &[key, value] : entries) out << key << "=" << value << "\n";
        if (!out) throw psprecomp::Error("Cannot write " + path_to_utf8(partial));
    }
    std::filesystem::rename(partial, target);
}

} // namespace mhp3rd::install
