# Third-party notices

yokuma is a fork of [Yakumo](https://github.com/TeamGDB/Yakumo), Copyright (c) 2026 Yakumo contributors, distributed under the MIT License, except for its ad hoc networking in `profiles/mhp3rd/host/adhoc`, which is under the GNU General Public License, version 3 or later, with the Classpath exception 2.0.

yokuma does not include any game assets or original game files: no disc image, no copy of the game's executable or data, and no textures, models, audio or video from the game. You must provide the files from your own legally obtained copy of the game.

yokuma publishes no builds. The components below are compiled into or linked by a build you make yourself.

## Compiled into the program

### Dear ImGui 1.92.9b

The in-game menu. Yakumo adds local 64-bit debug texture-ID formatting, checked texture allocation with explicit fatal failure handling, glyph rectangle validation, and font bitmap validation patches. Copyright (c) 2014-2026 Omar Cornut. MIT License: `third_party/imgui/LICENSE.txt`. <https://github.com/ocornut/imgui>

### tiny-AES-c

AES for save data. Commit `23856752fbd139da0b8ca6e471a13d5bcc99a08d`, released into the public domain under the Unlicense: `third_party/tiny_aes/UNLICENSE`. <https://github.com/kokke/tiny-AES-c>

### stb_truetype 1.26

Dear ImGui rasterizes its own text with it. Yakumo adds independently written bitmap dimension, stride and coordinate checks, SDF padding and SDF/rasterizer allocation-failure handling, and baked-glyph bounds checks to Dear ImGui's `imstb_truetype.h` copy. The original licenses and the distinct upstream ImGui changes are preserved. Copyright (c) 2017 Sean Barrett. Used under the public-domain dedication it offers as an alternative to the MIT License:

> This is free and unencumbered software released into the public domain. Anyone is free to copy, modify, publish, use, compile, sell, or distribute this software, either in source code form or as a compiled binary, for any purpose, commercial or non-commercial, and by any means.

<https://github.com/nothings/stb>

### stb_image 2.30 and stb_image_write 1.16

Read and write the PNG images of HD texture packs. Yakumo adds a checked-allocation guard to stb_image's 16-bit channel conversion. Copyright (c) 2017 Sean Barrett. Used under the same public-domain dedication as stb_truetype above. <https://github.com/nothings/stb>

### xxHash 0.8.3

Hashes textures for HD texture packs. Copyright (c) 2012-2021 Yann Collet. BSD 2-Clause License: `third_party/xxhash/LICENSE`. <https://github.com/Cyan4973/xxHash>

## Linked as shared libraries

### SDL3

Window, input and audio output. Copyright (C) 1997-2026 Sam Lantinga. zlib License. <https://www.libsdl.org/>

### FFmpeg 7.1.5

Decodes the game's ATRAC3 and ATRAC3plus audio and its H.264 movies. GNU Lesser General Public License, version 2.1 or later; the build contains no GPL or non-free parts. <https://ffmpeg.org/>

`profiles/mhp3rd/cmake/FFmpeg.cmake` downloads the unmodified release <https://ffmpeg.org/releases/ffmpeg-7.1.5.tar.xz> (SHA-256 `de668509caf9e35e3cd162473441fdb29538c6d96ed080292b3cf9e6fc5d558f`) and configures it with:

```text
./configure --prefix=<prefix> --enable-shared --disable-static --disable-programs --disable-doc --disable-avdevice --disable-avformat --disable-avfilter --disable-swscale --disable-swresample --disable-network --disable-autodetect --disable-everything --enable-decoder=atrac3,atrac3p,h264 --disable-x86asm --disable-debug
```
