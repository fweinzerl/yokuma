#pragma once

#include "ge_state.hpp"

#include "texture_decode.hpp"

#include <condition_variable>
#include <cstdint>
#include <deque>
#include <memory>
#include <mutex>
#include <thread>
#include <unordered_map>
#include <vector>

// Sharper game UI at a high internal resolution (issue #164): the CPU side of
// what the renderer draws instead of the game's own 2D textures. Nothing here
// changes what the game reads; only the pictures the renderer samples.
namespace mhp3rd::gpu::ui {

// MMPX copies are made on a thread of their own, so a texture seen for the
// first time (a menu opening) never holds up a frame: the original is drawn
// until its copy is ready. submit() takes a copy of what decoding reads;
// take() hands over a finished image once.
class Upscaler {
public:
    Upscaler() = default;
    Upscaler(const Upscaler &) = delete;
    Upscaler &operator=(const Upscaler &) = delete;
    ~Upscaler();
    // False when the texture cannot be copied for another thread.
    bool submit(std::uint64_t key, const GuestMemory &memory, const TextureState &texture, std::uint32_t doublings);
    [[nodiscard]] bool pending(std::uint64_t key) const;
    // True once, with the image, when the copy for `key` is done; an empty
    // image when it could not be made.
    bool take(std::uint64_t key, std::vector<std::uint32_t> &pixels, std::uint32_t &width, std::uint32_t &height,
        double &milliseconds);
    [[nodiscard]] std::size_t queued() const;

private:
    struct Job {
        std::uint64_t key{};
        TextureSnapshot snapshot;
        std::uint32_t doublings{};
        std::vector<std::uint32_t> pixels;
        std::uint32_t width{};
        std::uint32_t height{};
        double milliseconds{};
        bool done{};
    };
    void run();
    mutable std::mutex mutex_;
    std::condition_variable wake_;
    std::deque<std::shared_ptr<Job>> queue_;
    std::unordered_map<std::uint64_t, std::shared_ptr<Job>> jobs_;
    std::thread thread_;
    bool stop_{};
};

} // namespace mhp3rd::gpu::ui
