#pragma once

#include <filesystem>

namespace mhp3rd {

// The running executable, resolved through the operating system rather than
// argv[0]; empty if it cannot be determined.
[[nodiscard]] std::filesystem::path executable_path();

} // namespace mhp3rd
