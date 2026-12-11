#include "mhp3rd_profile.hpp"

#include "platform/utf8_path.hpp"

#include "adhoc/client.hpp"
#include "adhoc/discovery.hpp"
#include "adhoc/server.hpp"
#include "adhoc/session.hpp"

#include "record/cut_recorder.hpp"
#include "seam/seam.hpp"
#if defined(MHP3RD_HAS_RENDERER)
#include "ui/layer.hpp"
#endif
#include "install/game_identity.hpp"
#include "install/user_data.hpp"
#include "hle/hle_common.hpp"
#include "kernel/kernel.hpp"
#include "camera/game_aspect.hpp"
#include "camera/game_camera.hpp"
#include "settings/settings.hpp"

#include "psprecomp/common.hpp"
#include "psprecomp/elf32.hpp"
#include "psprecomp/interpreter.hpp"
#include "psprecomp/runtime.hpp"

#if defined(MHP3RD_CAMERA_HELPER_UNIT)
// Declared here rather than through generated_units.hpp, which corpora
// generated before that header existed do not have. Every generated unit has
// this signature.
namespace psprecomp {
void MHP3RD_CAMERA_HELPER_UNIT(Runtime &, AllegrexContext &);
}
#endif

#include <atomic>
#include <chrono>
#include <csignal>
#include <cstdint>
#include <filesystem>
#include <iostream>
#include <limits>
#include <memory>
#include <string>
#include <thread>

namespace {

std::atomic<bool> stop_server{false};

extern "C" void on_stop_signal(int) {
    stop_server = true;
}

// The built-in ad hoc server without the game, for leaving it running.
extern "C" int adhoc_server(std::uint16_t port) {
    using namespace mhp3rd::adhoc;
    ServerConfig config;
    config.print_events = true;
    if (port != 0u) config.adhocctl_port = port;
    Server server;
    if (!server.start(config)) {
        std::cerr << "ERROR: adhoc: cannot start the server: " << server.status().error << "\n";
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

struct Game {
    psprecomp::Runtime runtime{mhp3rd::kGuestRamBytes};
    std::uint32_t entry{};
};

struct Nid {
    const char *library;
    std::uint32_t nid;
    const char *name;
};

extern "C" Game *load_game(const char *game_dir_utf8, const char *executable_utf8, const char *disc_image_utf8,
    bool supported, const Nid *nids, std::size_t nid_count, const std::uint32_t *entries, std::size_t entry_count,
    [[maybe_unused]] const std::uint8_t *font, [[maybe_unused]] std::size_t font_size) {
    mhp3rd::seam::set_entries(entries, entry_count);
#if defined(MHP3RD_HAS_RENDERER)
    mhp3rd::ui::set_font(font, font_size);
#endif
    try {
        const std::filesystem::path game_dir = mhp3rd::path_from_utf8(game_dir_utf8);
        mhp3rd::install::set_game_directory(game_dir);
        const std::filesystem::path executable = mhp3rd::path_from_utf8(executable_utf8);
        mhp3rd::ProfilePaths paths;
        paths.disc_image = mhp3rd::path_from_utf8(disc_image_utf8);
        paths.memory_stick = mhp3rd::memory_stick_directory(game_dir);

        const psprecomp::Elf32Image elf = psprecomp::Elf32Image::from_file(executable);
        if (elf.required_ram_size(mhp3rd::kLoadBase) != mhp3rd::kGuestRamBytes)
            throw psprecomp::Error("Executable does not match the 64 MiB MHP3rd HD layout");

        auto game = std::make_unique<Game>();
        psprecomp::Runtime &runtime = game->runtime;
        game->entry = elf.runtime_entry(mhp3rd::kLoadBase);
        for (std::size_t i = 0; i < nid_count; ++i) runtime.nids().add(nids[i].library, nids[i].nid, nids[i].name);
        (void)elf.load_and_relocate(runtime.memory(), mhp3rd::kLoadBase);
        {
            psprecomp::FunctionRegistrationScope scope(runtime, &mhp3rd::seam::observe_registration);
            psprecomp::register_generated_functions(runtime);
        }
        mhp3rd::install_profile(runtime, elf, paths);
        runtime.cpu().pc = game->entry;
        if (supported) (void)mhp3rd::camera::prepare_game_aspect(runtime);
#if defined(MHP3RD_CAMERA_HELPER_UNIT)
        // CMake names the generated unit that holds the camera's rotation
        // helper, so a new partition of the code cannot hand the camera the
        // wrong one.
        if (supported)
            (void)mhp3rd::camera::prepare_game_camera(runtime, &psprecomp::MHP3RD_CAMERA_HELPER_UNIT);
#endif

        std::cout << "Entry:      " << psprecomp::hex32(game->entry) << "\n"
                  << "Functions:  " << runtime.function_count() << "\n";
        if (runtime.function_count() == 0u)
            throw psprecomp::Error("no generated functions are linked: run scripts/generate.sh and rebuild");
        return game.release();
    } catch (const std::exception &e) {
        mhp3rd::adhoc_shutdown();
        std::cerr << "ERROR: yokuma: " << e.what() << "\n";
        return nullptr;
    }
}

// Runs until a native entry, a return into native code, or the end of the game.
extern "C" mhp3rd::seam::Halt run_game(Game *game) {
    psprecomp::Runtime &runtime = game->runtime;
    try {
        runtime.run(runtime.cpu().pc, std::numeric_limits<std::uint64_t>::max());
        if (runtime.paused()) return mhp3rd::seam::halted();
        mhp3rd::record::finish_cut_recorder();
    } catch (const std::exception &e) {
        std::cerr << "ERROR: yokuma: " << e.what() << "\n";
        return {mhp3rd::seam::kHaltExit, 1};
    }
    // Says which guest addresses ran without a recompiled function, so a profile can see what is worth adding to its
    // corpus.
    psprecomp::report_interpreter_stats();
    const std::string &reason = runtime.stop_reason();
    if (reason == mhp3rd::kStopQuitFromMenu || reason == mhp3rd::kStopWindowClosed ||
        reason == mhp3rd::kStopGameExited || reason == mhp3rd::kStopPadReplayComplete) {
        std::cout << "Stopped: " << reason << "\n";
        return {mhp3rd::seam::kHaltExit, 0};
    }
    std::cerr << "ERROR: runtime: " << reason << "\n" << mhp3rd::kernel().describe_threads() << "\n";
    runtime.report_hle_histogram();
    return {mhp3rd::seam::kHaltExit, 4};
}

extern "C" void call_game(Game *, std::uint32_t address, const std::uint32_t *args, std::uint32_t count) {
    mhp3rd::seam::call(address, args, count);
}

extern "C" void call_original_game(Game *, std::uint32_t entry) {
    mhp3rd::seam::call_original(entry);
}

extern "C" void finish_game(Game *game, std::uint32_t caller) {
    game->runtime.cpu().pc = caller;
}

extern "C" std::int32_t game_thread(Game *) {
    return psprecomp::runtime_thread_uid();
}

extern "C" std::uint64_t game_result(Game *game) {
    const psprecomp::AllegrexContext &ctx = game->runtime.cpu();
    return static_cast<std::uint64_t>(ctx.gpr[3]) << 32u | ctx.gpr[2];
}

extern "C" std::uint32_t game_caller(Game *) {
    return mhp3rd::seam::caller();
}

// The network threads stop first, while everything they use still exists.
extern "C" void close_game(Game *game) {
    mhp3rd::adhoc_shutdown();
    delete game;
}

struct Host {
    int (*adhoc_server)(std::uint16_t);
    Game *(*load)(const char *, const char *, const char *, bool, const Nid *, std::size_t, const std::uint32_t *, std::size_t,
        const std::uint8_t *, std::size_t);
    mhp3rd::seam::Halt (*run)(Game *);
    void (*call)(Game *, std::uint32_t, const std::uint32_t *, std::uint32_t);
    void (*call_original)(Game *, std::uint32_t);
    void (*finish)(Game *, std::uint32_t);
    std::int32_t (*thread)(Game *);
    std::uint64_t (*result)(Game *);
    std::uint32_t (*caller)(Game *);
    void (*close)(Game *);
};

} // namespace

// Rust owns the process and drives the start (src/start.rs) through these steps.
extern "C" const Host *yokuma_host() {
    static constexpr Host host{adhoc_server, load_game, run_game, call_game, call_original_game, finish_game, game_thread,
        game_result, game_caller, close_game};
    return &host;
}
