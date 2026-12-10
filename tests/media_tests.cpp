#include "audio/atrac_decoder.hpp"
#include "movie/avc_decoder.hpp"
#include "movie/psmf_demuxer.hpp"

#include <algorithm>
#include <array>
#include <iostream>
#include <stdexcept>
#include <vector>

namespace {
void check(bool value, const char *message) {
    if (!value) throw std::runtime_error(message);
}
std::vector<std::uint8_t> pack(
    std::uint8_t stream, const std::vector<std::uint8_t> &payload, std::int64_t pts = -1, std::int64_t dts = -1) {
    std::vector<std::uint8_t> result(14u, 0u);
    result[2] = 1u;
    result[3] = 0xBAu;
    std::vector<std::uint8_t> body{0x80u, static_cast<std::uint8_t>(pts < 0 ? 0 : (dts < 0 ? 0x80u : 0xC0u)),
        static_cast<std::uint8_t>(pts < 0 ? 0 : (dts < 0 ? 5 : 10))};
    auto stamp = [&](std::int64_t value) {
        body.push_back(static_cast<std::uint8_t>(((value >> 30) & 7) << 1 | 1));
        body.push_back(static_cast<std::uint8_t>(value >> 22));
        body.push_back(static_cast<std::uint8_t>(((value >> 15) & 0x7F) << 1 | 1));
        body.push_back(static_cast<std::uint8_t>(value >> 7));
        body.push_back(static_cast<std::uint8_t>((value & 0x7F) << 1 | 1));
    };
    if (pts >= 0) stamp(pts);
    if (dts >= 0) stamp(dts);
    body.insert(body.end(), payload.begin(), payload.end());
    result.insert(result.end(),
        {0u, 0u, 1u, stream, static_cast<std::uint8_t>(body.size() >> 8), static_cast<std::uint8_t>(body.size())});
    result.insert(result.end(), body.begin(), body.end());
    return result;
}
void demux_contracts() {
    mhp3rd::movie::PsmfDemuxer demux;
    check(!demux.push_pack({}), "Empty packs must be rejected");
    std::vector<std::uint8_t> invalid(32u, 0xFFu);
    check(!demux.push_pack(invalid), "Invalid pack signature accepted");
    check(!demux.pop_video() && !demux.pop_audio(), "Empty queues must return no unit");
    const std::vector<std::uint8_t> first{0u, 0u, 0u, 1u, 9u, 0xF0u, 0x65u, 0xAAu};
    const std::vector<std::uint8_t> second{0u, 0u, 1u, 9u, 0xF0u, 0x41u, 0xBBu};
    check(demux.push_pack(pack(0xE0u, first, 90000, 87000)), "Video pack rejected");
    check(!demux.video_ready(), "Incomplete final picture must wait for delimiter");
    check(demux.push_pack(pack(0xE0u, {0u, 0u})), "Split delimiter prefix rejected");
    check(demux.push_pack(pack(0xE0u, {1u, 9u, 0xF0u, 0x41u, 0xBBu})), "Split delimiter tail rejected");
    auto video = demux.pop_video();
    check(video && video->data == first && video->pts == 90000 && video->dts == 87000,
        "Picture ownership or PES timestamps changed");
    demux.end_of_stream();
    video = demux.pop_video();
    check(video && video->data == second && video->pts == 93003 && video->dts == 90003,
        "Final picture or extrapolated timestamps changed");
    check(!demux.video_ready(), "Video queue did not drain");
    demux.reset();
    const std::vector<std::uint8_t> frame{0x0Fu, 0xD0u, 8u, 0u, 0u, 0u, 0u, 0u, 1u, 2u, 3u, 4u, 5u, 6u, 7u, 8u};
    std::vector<std::uint8_t> audio{0u, 0u, 0u, 0u, 0xFFu};
    audio.insert(audio.end(), frame.begin(), frame.begin() + 10);
    demux.push_pack(pack(0xBDu, audio, 45000));
    check(!demux.audio_ready(), "Partial ATRAC frame must remain buffered");
    audio = {0u, 0u, 0u, 0u};
    audio.insert(audio.end(), frame.begin() + 10, frame.end());
    audio.insert(audio.end(), frame.begin(), frame.end());
    demux.push_pack(pack(0xBDu, audio));
    auto unit = demux.pop_audio();
    check(unit && unit->data == std::vector<std::uint8_t>(frame.begin() + 8, frame.end()) && unit->pts == 45000,
        "ATRAC resynchronization or payload ownership failed");
    check(demux.audio_frame_size() == 16u && demux.audio_channels() == 2u, "ATRAC header parameters changed");
    unit = demux.pop_audio();
    check(unit && unit->pts == 45000 + 2048 * 90000 / 44100 && unit->dts == unit->pts,
        "Audio timestamps must follow sample duration");
    check(!demux.pop_audio(), "Audio queue did not drain");
    demux.reset();
    check(demux.audio_frame_size() == 0u && demux.audio_channels() == 0u, "Reset leaked prior stream metadata");
    demux.push_pack(pack(0xBEu, {1u, 2u}));
    demux.push_pack(pack(0xBDu, {1u, 0u, 0u, 0u, 0u}));
    auto malformed = pack(0xE0u, {1u});
    malformed[22] = 255u;
    demux.push_pack(malformed);
    check(!demux.video_ready() && !demux.audio_ready(), "Unsupported/truncated PES created output");
    demux.push_pack(pack(0xE0u, second));
    demux.end_of_stream();
    video = demux.pop_video();
    check(video && video->pts == -1 && video->dts == -1, "Unknown timestamps must stay unknown");
}
void decoder_contracts() {
    mhp3rd::movie::AvcDecoder video;
    mhp3rd::movie::Picture picture;
    check(
        !video.is_open() && !video.decode({}, picture) && !video.drain(picture), "Closed video decoder accepted input");
    video.reset();
    video.close();
    if (video.available()) {
        check(video.open() && video.is_open(), "Available video decoder did not open");
        const std::array<std::uint8_t, 46> black{0x00, 0x00, 0x00, 0x01, 0x67, 0x42, 0xc0, 0x0a, 0xda, 0x7b, 0x01, 0x10,
            0x00, 0x00, 0x03, 0x00, 0x10, 0x00, 0x00, 0x03, 0x00, 0x28, 0xf1, 0x22, 0x6a, 0x00, 0x00, 0x00, 0x01, 0x68,
            0xce, 0x0f, 0xc8, 0x00, 0x00, 0x01, 0x65, 0x88, 0x84, 0x3a, 0x26, 0x28, 0x00, 0x09, 0x02, 0xe0};
        // Public synthetic black 16x16 picture, generated with FFmpeg's libx264
        // encoder from the color filter. Encoder metadata SEI is omitted.
        check(video.decode(black, picture), "Synthetic H.264 picture did not decode");
        check(picture.width == 16u && picture.height == 16u && picture.y.size() == 256u && picture.cb.size() == 64u &&
                picture.cr.size() == 64u,
            "Decoded planes must be tightly packed");
        check(std::all_of(picture.y.begin(), picture.y.end(), [](auto pixel) { return pixel == 16u; }) &&
                std::all_of(picture.cb.begin(), picture.cb.end(), [](auto pixel) { return pixel == 128u; }) &&
                std::all_of(picture.cr.begin(), picture.cr.end(), [](auto pixel) { return pixel == 128u; }),
            "Synthetic black picture pixels changed");
        auto owned = picture.y;
        check(!video.drain(picture) && !video.drain(picture) && !video.decode(black, picture),
            "Draining decoder must reject new input until reset");
        video.reset();
        check(video.decode(black, picture) && picture.y == owned, "Reset must allow identical picture decode");
        const std::array<std::uint8_t, 4> malformed{1u, 2u, 3u, 4u};
        check(
            !video.decode(malformed, picture) && !video.decode({}, picture), "Malformed video input created a picture");
        video.close();
        check(!video.is_open() && picture.y == owned, "Closing decoder invalidated owned output");
        check(video.open(), "Video decoder could not reopen");
    } else {
        check(!video.open(), "Disabled decoder reported successful open");
    }
    mhp3rd::audio::AtracDecoder audio;
    std::array<std::int16_t, 4096> pcm{};
    check(!audio.is_open() && audio.decode({}, pcm.data()) == 0u, "Closed audio decoder produced samples");
    audio.reset();
    check(mhp3rd::audio::atrac_frame_samples(mhp3rd::audio::AtracCodec::Atrac3) == 1024u &&
            mhp3rd::audio::atrac_frame_samples(mhp3rd::audio::AtracCodec::Atrac3Plus) == 2048u,
        "ATRAC frame sizes changed");
    check(!audio.open(mhp3rd::audio::AtracCodec::Atrac3, 0u, 192u, {}) &&
            !audio.open(mhp3rd::audio::AtracCodec::Atrac3, 3u, 192u, {}) &&
            !audio.open(mhp3rd::audio::AtracCodec::Atrac3, 2u, 0u, {}),
        "Invalid ATRAC parameters accepted");
    if (audio.available()) {
        check(audio.open(mhp3rd::audio::AtracCodec::Atrac3Plus, 2u, 16u, {}) && audio.is_open() &&
                audio.codec() == mhp3rd::audio::AtracCodec::Atrac3Plus,
            "ATRAC3plus open contract failed");
        const std::array<std::uint8_t, 16> malformed{};
        check(audio.decode(malformed, pcm.data()) == 0u && audio.decode({}, pcm.data()) == 0u,
            "Malformed ATRAC packet must not produce samples");
        audio.reset();
        // Format reference: FFmpeg n7.1.5 libavcodec/atrac3.c (WAVE fields and sound-unit format only).
        // ATRAC3 format facts: a 14-byte WAVE extension with frame factor one,
        // independent channels, and 192 bytes per sound unit. A unit begins
        // with six-bit id 0x28; all remaining zero fields encode no gains,
        // tonal components or quantized spectrum. No external stream is used.
        std::array<std::uint8_t, 14> extra{};
        extra[0] = 1u;
        extra[3] = 4u;
        extra[10] = 1u;
        for (unsigned channels : {1u, 2u}) {
            check(audio.open(mhp3rd::audio::AtracCodec::Atrac3, channels, 192u * channels, extra),
                "Synthetic ATRAC3 format did not open");
            std::vector<std::uint8_t> silent(192u * channels, 0u);
            for (unsigned channel = 0u; channel < channels; ++channel) silent[channel * 192u] = 0xA0u;
            pcm.fill(1234);
            check(audio.decode(silent, pcm.data()) == 1024u, "Zero-spectrum ATRAC3 frame must decode 1024 samples");
            check(std::all_of(pcm.begin(), pcm.begin() + 2048, [](auto sample) { return sample == 0; }),
                "Zero-spectrum ATRAC3 must produce stereo silence, including mono duplication");
            audio.reset();
            check(audio.decode(silent, pcm.data()) == 1024u, "ATRAC reset discarded valid codec state");
        }
        const std::array<std::uint8_t, 1> invalid_extra{};
        check(!audio.open(mhp3rd::audio::AtracCodec::Atrac3, 2u, 192u, invalid_extra) && !audio.is_open(),
            "Invalid codec extradata must close the old stream");
    } else {
        check(!audio.open(mhp3rd::audio::AtracCodec::Atrac3Plus, 2u, 16u, {}), "Disabled ATRAC decoder opened");
    }
}
}
int main() {
    try {
        demux_contracts();
        decoder_contracts();
        std::cout << "Media contracts passed\n";
        return 0;
    } catch (const std::exception &error) {
        std::cerr << error.what() << '\n';
        return 1;
    }
}
