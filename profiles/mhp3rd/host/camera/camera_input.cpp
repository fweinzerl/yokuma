#include "camera/camera_input.hpp"

#include <algorithm>
#include <array>
#include <cmath>
#include <cstddef>
#include <cstdlib>
#include <fstream>
#include <iostream>
#include <iomanip>
#include <sstream>
#include <stdexcept>
#include <string>
#include <utility>
#include <vector>

namespace mhp3rd::camera {
namespace {

constexpr std::size_t kSources = static_cast<std::size_t>(Source::Count);
// A frame longer than this is a pause (the menu, a load), not motion to catch
// up on: one step at most, whatever the stick held meanwhile.
constexpr float kLongestStep = 0.1f;

std::array<Rate, kSources> rates{};
// Degrees from the held rates, and from each motion source on its own.
Turn pending{};
std::array<Turn, kSources> motion{};

void add(Turn &to, const Turn &from) {
    to.yaw_degrees += from.yaw_degrees;
    to.pitch_degrees += from.pitch_degrees;
    to.yaw_held |= from.yaw_held;
    to.pitch_held |= from.pitch_held;
}

// MHP3RD_CAMERA_RECORD=FILE / MHP3RD_CAMERA_REPLAY=FILE: per game flip (one advance), the real seconds, the summed
// held rates and the pointer motion added since the previous flip, as JSON [[seconds, yaw, pitch, motion_yaw,
// motion_pitch], ...]. yokuma turns rates into degrees over real time, so a replay of the pad reads alone turns the
// camera differently; replayed per flip the camera depends on emulated time only. Live input is ignored while replaying.
struct Flip {
    float seconds, yaw, pitch, motion_yaw, motion_pitch;
};

struct Tape {
    std::vector<Flip> flips;
    std::size_t next = 0;
    std::string record;
    bool replay = false;
    Turn motion{};
};

// Never destroyed: the exit handler that writes the recording runs after static destructors.
Tape &tape() {
    static Tape &t = *[] {
        auto *p = new Tape;
        if (const char *path = std::getenv("MHP3RD_CAMERA_REPLAY")) {
            std::ifstream in(path);
            if (!in) throw std::runtime_error(std::string("camera replay: cannot read ") + path);
            std::stringstream text;
            text << in.rdbuf();
            std::string body = text.str();
            for (char &c : body)
                if (c == '[' || c == ']' || c == ',') c = ' ';
            std::istringstream numbers(body);
            std::vector<float> v;
            for (float x; numbers >> x;) v.push_back(x);
            if (!numbers.eof() || v.size() % 5u) throw std::runtime_error(std::string("camera replay: malformed ") + path);
            for (std::size_t i = 0; i < v.size(); i += 5) p->flips.push_back({v[i], v[i + 1], v[i + 2], v[i + 3], v[i + 4]});
            p->replay = true;
        }
        if (const char *path = std::getenv("MHP3RD_CAMERA_RECORD")) {
            p->record = path;
            std::atexit([] {
                const Tape &t = tape();
                std::ofstream out(t.record);
                out << "[" << std::setprecision(9);
                for (std::size_t i = 0; i < t.flips.size(); ++i) {
                    const Flip &f = t.flips[i];
                    out << (i ? ",\n " : "\n ") << "[" << f.seconds << ", " << f.yaw << ", " << f.pitch << ", "
                        << f.motion_yaw << ", " << f.motion_pitch << "]";
                }
                out << "]\n";
                std::cout << "[camera] recorded " << t.flips.size() << " flips to " << t.record << "\n";
            });
        }
        return p;
    }();
    return t;
}


// Pointer motion of a recorded flip, added the way feed_mouse added it: right after the flip before.
void replay_motion(Tape &t) {
    if (t.next >= t.flips.size()) return;
    const Flip &f = t.flips[t.next];
    add(motion[static_cast<std::size_t>(Source::Mouse)],
        Turn{f.motion_yaw, f.motion_pitch, f.motion_yaw != 0.0f, f.motion_pitch != 0.0f});
}

} // namespace

void set_rate(Source source, float yaw, float pitch) {
    if (tape().replay) return;
    const auto index = static_cast<std::size_t>(source);
    if (index >= kSources) return;
    rates[index] = Rate{std::clamp(yaw, -1.0f, 1.0f), std::clamp(pitch, -1.0f, 1.0f)};
}

void add_motion(Source source, float yaw_degrees, float pitch_degrees) {
    const auto index = static_cast<std::size_t>(source);
    if (index >= kSources || !std::isfinite(yaw_degrees) || !std::isfinite(pitch_degrees) || tape().replay) return;
    if (!tape().record.empty()) add(tape().motion, Turn{yaw_degrees, pitch_degrees, false, false});
    add(motion[index], Turn{yaw_degrees, pitch_degrees, yaw_degrees != 0.0f, pitch_degrees != 0.0f});
}

void advance(float seconds, float degrees_per_second) {
    Tape &t = tape();
    if (t.replay) {
        // The pad replay stops the run at its last read, which can leave a flip or two still to come.
        if (t.next == t.flips.size()) {
            if (t.next++ == t.flips.size()) std::cout << "[camera] replay complete, camera held still\n";
            rates.fill(Rate{});
            return;
        }
        if (t.next > t.flips.size()) {
            rates.fill(Rate{});
            return;
        }
        const Flip &f = t.flips[t.next++];
        seconds = f.seconds;
        rates.fill(Rate{});
        rates[static_cast<std::size_t>(Source::Stick)] = Rate{f.yaw, f.pitch};
        replay_motion(t);
    } else if (!t.record.empty()) {
        Rate sum{};
        for (const Rate &r : rates) sum = Rate{sum.yaw + r.yaw, sum.pitch + r.pitch};
        t.flips.push_back({seconds, sum.yaw, sum.pitch, t.motion.yaw_degrees, t.motion.pitch_degrees});
        t.motion = Turn{};
    }
    if (!std::isfinite(seconds) || seconds <= 0.0f) return;
    const float step = std::min(seconds, kLongestStep) * degrees_per_second;
    for (const Rate &rate : rates) {
        pending.yaw_degrees += rate.yaw * step;
        pending.pitch_degrees += rate.pitch * step;
        pending.yaw_held |= rate.yaw != 0.0f;
        pending.pitch_held |= rate.pitch != 0.0f;
    }
}

Turn take() {
    Turn turn = pending;
    for (const Turn &source : motion) add(turn, source);
    pending = Turn{};
    motion.fill(Turn{});
    return turn;
}

Turn peek(Source source) {
    const auto index = static_cast<std::size_t>(source);
    return index < kSources ? motion[index] : Turn{};
}

Turn take(Source source) {
    const auto index = static_cast<std::size_t>(source);
    if (index >= kSources) return Turn{};
    return std::exchange(motion[index], Turn{});
}

void discard() {
    pending = Turn{};
    motion.fill(Turn{});
}

Rate rate(Source source) {
    const auto index = static_cast<std::size_t>(source);
    return index < kSources ? rates[index] : Rate{};
}

void reset() {
    rates.fill(Rate{});
    discard();
}

} // namespace mhp3rd::camera
