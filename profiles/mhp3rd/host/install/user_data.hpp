#pragma once

#include "platform/utf8_path.hpp"

#include <filesystem>
#include <map>
#include <string>

namespace mhp3rd::install {

// The game directory holds the prepared game (scripts/prepare_game.sh) and
// everything the port keeps:
//
//   EBOOT.ELF      the decrypted executable
//   disc.iso       the disc image
//   ms0/           the memory stick, with the saves
//   settings.ini   the player's settings
//
// and the pipeline caches, logs/, screenshots/, textures/ and save-backups/.
inline constexpr const char *kExecutableFile = "EBOOT.ELF";
inline constexpr const char *kDiscImageFile = "disc.iso";
inline constexpr const char *kSettingsFile = "settings.ini";

// Set once at start, from the game_dir argument or MHP3RD_GAME_DIR.
void set_game_directory(std::filesystem::path directory);
[[nodiscard]] const std::filesystem::path &game_directory();

// Every key=value line of settings.ini; writing replaces the file.
using SettingsEntries = std::map<std::string, std::string>;
[[nodiscard]] SettingsEntries read_settings_file(const std::filesystem::path &dir);
void write_settings_file(const std::filesystem::path &dir, const SettingsEntries &entries);

// UTF-8 conversions for paths shown on screen or stored in settings.
using mhp3rd::path_from_utf8;
using mhp3rd::path_to_utf8;

} // namespace mhp3rd::install
