#include "mhp3rd_profile.hpp"

#include "app_paths.hpp"
#include "platform/utf8_path.hpp"

#include "adhoc/client.hpp"
#include "adhoc/discovery.hpp"
#include "adhoc/server.hpp"
#include "adhoc/session.hpp"

#include "record/cut_recorder.hpp"
#include "seam/seam.hpp"
#include "install/game_identity.hpp"
#include "install/user_data.hpp"
#include "hle/hle_common.hpp"
#include "kernel/kernel.hpp"
#include "camera/game_aspect.hpp"
#include "camera/game_camera.hpp"
#include "settings/settings.hpp"

#include "psprecomp/common.hpp"
#include "psprecomp/elf32.hpp"
#include "psprecomp/runtime.hpp"
#include "psprecomp/sha256.hpp"

#if defined(MHP3RD_CAMERA_HELPER_UNIT)
// Declared here rather than through generated_units.hpp, which corpora
// generated before that header existed do not have. Every generated unit has
// this signature.
namespace psprecomp {
void MHP3RD_CAMERA_HELPER_UNIT(Runtime &, AllegrexContext &);
}
#endif

#include <atomic>
#include <cerrno>
#include <chrono>
#include <csignal>
#include <cstdint>
#include <cstdlib>
#include <filesystem>
#include <iostream>
#include <limits>
#include <optional>
#include <string>
#include <thread>
#include <vector>

#if defined(__linux__)
#include <sys/resource.h>
#include <unistd.h>
#endif

namespace {

// configs/nids.csv, compiled in (see tools/embed_nids.cmake), so the program
// needs nothing from the checkout it was built in.
struct EmbeddedNid {
    const char *library;
    std::uint32_t nid;
    const char *name;
};
constexpr EmbeddedNid kEmbeddedNids[] = {
#include "nid_table.inc"
};

#if defined(__linux__)
// Chained AOT calls nest native frames deeply and need the 64 MiB stack the
// other platforms get from their linker. ELF has no such option: the main
// thread's stack is sized by RLIMIT_STACK when the program starts, so raise the
// limit and start again once. A launcher that already ran `ulimit -s 65536`
// never gets here.
void ensure_main_stack(char **argv) {
    constexpr rlim_t kWanted = 64ull * 1024u * 1024u;
    constexpr const char *kMarker = "MHP3RD_STACK_RAISED";
    rlimit limit{};
    if (getrlimit(RLIMIT_STACK, &limit) != 0) return;
    if (limit.rlim_cur == RLIM_INFINITY || limit.rlim_cur >= kWanted) return;
    if (std::getenv(kMarker) != nullptr) return;
    const rlim_t target = limit.rlim_max == RLIM_INFINITY || limit.rlim_max >= kWanted ? kWanted : limit.rlim_max;
    if (target <= limit.rlim_cur) {
        std::cerr << "warning: the stack is limited to " << (limit.rlim_cur >> 20)
                  << " MiB and cannot be raised to 64 MiB\n";
        return;
    }
    limit.rlim_cur = target;
    if (setrlimit(RLIMIT_STACK, &limit) != 0) return;
    setenv(kMarker, "1", 1);
    // Through the resolved path: executing /proc/self/exe itself would rename
    // the process to "exe".
    const std::filesystem::path self = mhp3rd::executable_path();
    execv(self.empty() ? "/proc/self/exe" : self.c_str(), argv);
    // Still here: carry on with the stack there is.
    std::cerr << "warning: could not restart with a larger stack; deep call chains may overflow\n";
}
#endif

std::uint64_t configured_max_dispatches() {
    constexpr std::uint64_t default_limit = 4'000'000'000ull;
    const char *text = std::getenv("PSPRECOMP_MAX_DISPATCHES");
    if (text == nullptr || *text == '\0') return default_limit;
    errno = 0;
    char *end = nullptr;
    const unsigned long long parsed = std::strtoull(text, &end, 0);
    if (errno == ERANGE || end == text || *end != '\0' || parsed == 0u)
        throw psprecomp::Error(std::string("Invalid PSPRECOMP_MAX_DISPATCHES value: ") + text);
    return static_cast<std::uint64_t>(parsed);
}

constexpr const char *kUsage = "usage: yokuma [game_dir]\n"
                               "       yokuma --adhoc-server [port]\n"
                               "  game_dir        the prepared game: EBOOT.ELF, disc.iso and ms0/ (default: MHP3RD_GAME_DIR);\n"
                               "                  settings, caches and logs are kept there too\n"
                               "  --adhoc-server  run only the ad hoc server that Network > Host a session\n"
                               "                  starts, on TCP port (default 27312) and the next one up,\n"
                               "                  announced on the local network, until Ctrl+C\n";

class UsageError final : public std::runtime_error {
public:
    explicit UsageError(const std::string &message) : std::runtime_error(message) {}
};

// The game directory: the argument, else MHP3RD_GAME_DIR. `arguments` are
// UTF-8 (utf8_arguments), the program's name first.
std::filesystem::path game_directory_from(const std::vector<std::string> &arguments) {
    if (arguments.size() > 2) throw UsageError("unexpected argument " + arguments[2]);
    if (arguments.size() == 2) {
        const std::string &arg = arguments[1];
        if (arg == "--help" || arg == "-h") throw UsageError("");
        if (!arg.empty() && arg[0] == '-') throw UsageError("unknown option " + arg);
        return mhp3rd::path_from_utf8(arg);
    }
    const std::filesystem::path dir = mhp3rd::environment_path("MHP3RD_GAME_DIR");
    if (dir.empty()) throw UsageError("no game directory: pass game_dir or set MHP3RD_GAME_DIR");
    return dir;
}

std::atomic<bool> stop_server{false};

extern "C" void on_stop_signal(int) {
    stop_server = true;
}

// The built-in ad hoc server without the game, for leaving it running.
int run_adhoc_server(int argc, char **argv) {
    using namespace mhp3rd::adhoc;
    ServerConfig config;
    config.print_events = true;
    if (argc > 2) {
        const unsigned long port = std::strtoul(argv[2], nullptr, 10);
        if (port < 1024u || port > 65534u) {
            std::cerr << "yokuma: --adhoc-server takes a port from 1024 to 65534\n";
            return 2;
        }
        config.adhocctl_port = static_cast<std::uint16_t>(port);
    }
    Server server;
    if (!server.start(config)) {
        std::cerr << "Cannot start the ad hoc server: " << server.status().error << "\n";
        return 1;
    }
    std::string name = local_host_name();
    if (name.empty()) name = "yokuma server";
    Discovery::get().start_announcing(config.adhocctl_port, [&server, name] {
        Announcement info;
        info.name = name;
        const ServerStatus status = server.status();
        info.players = static_cast<unsigned>(status.players.size());
        info.product = status.players.empty() ? "ULJM05800" : status.players.front().product;
        return info;
    });
    const std::string suffix =
        config.adhocctl_port == kAdhocctlPort ? std::string() : ":" + std::to_string(config.adhocctl_port);
    std::cout << "Ad hoc server on TCP " << config.adhocctl_port << " and " << relay_port_for(config.adhocctl_port)
              << ", announced on the local network as \"" << name << "\".\nPlayers join with one of:\n";
    for (const LocalAddress &address : local_addresses())
        std::cout << "  " << address.address << suffix << "   (" << address.network << ", "
                  << address.interface << ")\n";
    std::cout << "Ctrl+C stops it." << std::endl;
    std::signal(SIGINT, on_stop_signal);
    std::signal(SIGTERM, on_stop_signal);
    while (!stop_server) std::this_thread::sleep_for(std::chrono::milliseconds(200));
    Discovery::get().shutdown();
    server.stop();
    Client::get().shutdown();
    return 0;
}

} // namespace

int main(int argc, char **argv) {
#if defined(__linux__)
    ensure_main_stack(argv);
#endif
    mhp3rd::use_utf8_console();
    try {
        if (argc > 1 && std::string(argv[1]) == "--adhoc-server") return run_adhoc_server(argc, argv);
        std::filesystem::path game_dir;
        try {
            game_dir = game_directory_from(mhp3rd::utf8_arguments(argc, argv));
        } catch (const UsageError &e) {
            if (*e.what() == '\0') {
                std::cout << kUsage;
                return 0;
            }
            std::cerr << "ERROR: startup: " << e.what() << "\n" << kUsage;
            return 2;
        }
        mhp3rd::install::set_game_directory(game_dir);
        const std::filesystem::path executable = game_dir / mhp3rd::install::kExecutableFile;
        mhp3rd::ProfilePaths paths;
        paths.disc_image = game_dir / mhp3rd::install::kDiscImageFile;
        paths.memory_stick = mhp3rd::memory_stick_directory(game_dir);
        for (const std::filesystem::path &needed : {executable, paths.disc_image})
            if (!std::filesystem::is_regular_file(needed))
                throw psprecomp::Error("missing " + mhp3rd::path_to_utf8(needed) +
                    " (prepare the game directory with profiles/mhp3rd/scripts/prepare_game.sh)");

        const std::string sha256 = psprecomp::sha256_file(executable);
        if (sha256 != mhp3rd::install::kExecutableSha256)
            std::cerr << "warning: unsupported executable hash " << sha256 << "\n";

        const psprecomp::Elf32Image elf = psprecomp::Elf32Image::from_file(executable);
        if (elf.required_ram_size(mhp3rd::kLoadBase) != mhp3rd::kGuestRamBytes)
            throw psprecomp::Error("Executable does not match the 64 MiB MHP3rd HD layout");

        psprecomp::Runtime runtime(mhp3rd::kGuestRamBytes);
        for (const EmbeddedNid &entry : kEmbeddedNids) runtime.nids().add(entry.library, entry.nid, entry.name);
        (void)elf.load_and_relocate(runtime.memory(), mhp3rd::kLoadBase);
        {
            psprecomp::FunctionRegistrationScope scope(runtime, &mhp3rd::seam::observe_registration);
            psprecomp::register_generated_functions(runtime);
        }
        mhp3rd::install_profile(runtime, elf, paths);
        if (sha256 == mhp3rd::install::kExecutableSha256) (void)mhp3rd::camera::prepare_game_aspect(runtime);
#if defined(MHP3RD_CAMERA_HELPER_UNIT)
        // CMake names the generated unit that holds the camera's rotation
        // helper, so a new partition of the code cannot hand the camera the
        // wrong one.
        if (sha256 == mhp3rd::install::kExecutableSha256)
            (void)mhp3rd::camera::prepare_game_camera(runtime, &psprecomp::MHP3RD_CAMERA_HELPER_UNIT);
#endif

        std::cout << "yokuma PSP bootstrap\n"
                  << "Executable: " << mhp3rd::path_to_utf8(executable) << "\n"
                  << "SHA-256:    " << sha256 << "\n"
                  << "Disc image: " << (paths.disc_image.empty() ? "<none>" : mhp3rd::path_to_utf8(paths.disc_image))
                  << "\n"
                  << "Entry:      " << psprecomp::hex32(elf.runtime_entry(mhp3rd::kLoadBase)) << "\n"
                  << "Functions:  " << runtime.function_count() << "\n";
        if (runtime.function_count() == 0u) {
            std::cout << "No generated functions are linked. Run profiles/mhp3rd/scripts/generate.sh and rebuild.\n";
            return 3;
        }

        runtime.run(elf.runtime_entry(mhp3rd::kLoadBase), configured_max_dispatches());
        mhp3rd::record::finish_cut_recorder();
        // The network threads stop here, while everything they use still exists.
        mhp3rd::adhoc_shutdown();
        const std::string &reason = runtime.stop_reason();
        if (reason == mhp3rd::kStopQuitFromMenu || reason == mhp3rd::kStopWindowClosed ||
            reason == mhp3rd::kStopGameExited || reason == mhp3rd::kStopPadReplayComplete) {
            std::cout << "Stopped: " << reason << "\n";
            return 0;
        }
        std::cerr << "ERROR: runtime: " << reason << "\n" << mhp3rd::kernel().describe_threads() << "\n";
        runtime.report_hle_histogram();
        return 4;
    } catch (const std::exception &e) {
        mhp3rd::adhoc_shutdown();
        std::cerr << "ERROR: yokuma: " << e.what() << "\n";
        return 1;
    }
}
