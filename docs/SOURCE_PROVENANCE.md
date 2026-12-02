# Source provenance and license boundaries

PSPRecomp separates independently written framework/profile code from third-party components with their own licenses.

## Framework

The reusable PSPRecomp runtime, decoder, analyzer and code generator in the repository root are distributed under the MIT License. Game-specific addresses and implementations are not accepted in the reusable core.

The project may use public hardware documentation, observable program behavior and other implementations as technical references. Reference material is used to understand behavior and architecture; source code from incompatible copyleft projects is not imported into the MIT framework.

## Decryption

The framework contains no EBOOT/PRX decryption. The mhp3rd profile's installer (`profiles/mhp3rd/host/install`) prepares the game's executable from the player's own disc image: it accepts exactly one encrypted file, identified by its SHA-256, and checks its output against the SHA-256 of the executable the profile was generated from. It was written for this project from public descriptions of the file format and the crypto primitives; no code from other implementations was copied or adapted. Its AES implementation is tiny-AES-c (public domain), kept with its notice in `profiles/mhp3rd/third_party/tiny_aes`. Developers can still prepare the executable outside the project and supply it through `profiles/mhp3rd/game`.

## Save data

`profiles/mhp3rd/host/save_data` implements the PSP save-data format — the `PARAM.SFO` layout, the encryption of the data file and the hashes that protect a save — so that saves can be exchanged with a PSP. It was written for this project from public descriptions of the PSP save data format, with no code copied or adapted from other implementations, and checked against saves made by a PSP. Its AES-128 cipher is the same tiny-AES-c the installer uses; the self-tests check it against FIPS-197 and the CMAC built on it against RFC 4493. The fixed key values it uses are published technical constants. None of it decrypts executables.

## Ad hoc networking

`profiles/mhp3rd/host/adhoc` and `profiles/mhp3rd/host/hle/hle_adhoc.cpp` let the game's ad hoc play reach other players through the PSP ad hoc servers players already run, or through a server Yakumo hosts itself. These servers speak two protocols that others designed, and Yakumo works with their servers and clients thanks to that work: the adhocctl matchmaking protocol (TCP 27312) of [aemu](https://github.com/MrColdbird/aemu) by MrColdbird and the relay protocol (TCP 27313) of [aemu_postoffice](https://github.com/Kethen/aemu_postoffice) by Kethen, both of which PPSSPP also speaks. Interoperating relies on these facts: the ports, opcodes and packet layouts, the relay's init record types and its block limits (10 KiB for a datagram, 50 KiB for a stream block).

The client was written for this project from those facts and the observed traffic between the game and a server, and tested against running servers. It is an independent implementation of these protocols. The PSP library calls it serves follow their public API descriptions and the game's own calls, traced while it runs.

The built-in server (`server.cpp`, used by *Host a Session* and `--adhoc-server`) was also written for this project from the same protocols' facts and observed behaviour: the packet layouts, opcodes, ports and the order of the messages a server sends, checked against the project's own client. The local network discovery protocol (`discovery.cpp`) is the project's own design.

The files in `profiles/mhp3rd/host/adhoc` are licensed under the GNU General Public License, version 3 or later, with the Classpath exception 2.0; `hle_adhoc.cpp` and the rest of the repository stay under the MIT License. The GPL keeps this code, and changes to it, open to the projects that share these protocols, such as aemu, aemu_postoffice, adhoc-ng and PPSSPP, which may remove the exception when they use it. Without the exception, the GPL would extend to every Yakumo build as a whole and to the mods players load; with it, the rest of Yakumo keeps its MIT terms and mods may use any license. New ad hoc networking code goes in that directory; its [README](../profiles/mhp3rd/host/adhoc/README.md) describes the boundary.

## Texture packs

`profiles/mhp3rd/host/gpu/texture_pack.cpp` and `replacement_textures.cpp` load HD texture packs made for PPSSPP, in its `textures.ini` format. They were written for this project. The format was learnt from PPSSPP's public documentation and pull requests about texture replacement, from reading PPSSPP's GPL-licensed source to find the format's facts (the layout of a key, the hash seeds, how the palette and the texture's dimensions enter the key, the order in which wildcard keys are tried, the ini sections and options), and from the keys a real community pack for this game uses, which the implementation reproduces. Only those facts and constants were taken; no code was copied, adapted or translated line by line. The legacy `quick` key arithmetic was independently implemented from the format facts in PPSSPP's [`GPU/Common/TextureDecoder.cpp`](https://github.com/hrydgard/ppsspp/blob/master/GPU/Common/TextureDecoder.cpp) (`StableQuickTexHash`) and [texture replacement documentation](https://www.ppsspp.org/docs/reference/texture-replacement/): little-endian words, four 32-bit lanes with 16-bit products, lane seeds, modular arithmetic and the short-input rule. No implementation was copied or translated. Fixed synthetic byte-vector tests cover short inputs, complete blocks and strided rows; `ignoreAddress` and `reduceHash` follow the legacy format's restrictions. The `xxh32` and `xxh64` modes use xxHash, and PNG files are read and written with stb_image and stb_image_write; their local allocation and size guards are recorded in the table below.

## Sharper game UI

`profiles/mhp3rd/host/gpu/mmpx.cpp` implements MMPX, the pixel-art magnification filter of Morgan McGuire and Mara Gagiu, "MMPX Style-Preserving Pixel Art Magnification", *Journal of Computer Graphics Techniques* 10(2), 2021 ([paper](https://jcgt.org/published/0010/02/04/)). It was written for this project from the rules the paper describes and lists (its luminance tie-break, and the 1:1 edge, intersection, triangle tip and 2:1 edge rules over a pixel's 5x5 neighbourhood). The authors' own reference implementation in the paper's supplement is under the MIT license (Copyright 2020 Morgan McGuire & Mara Gagiu); it was not copied, and the paper's rules are what the file follows. No GPL-licensed upscaler (xBRZ and the like) was used or read. The sharp bilinear sampling in `ge.frag` and the glyph atlas drawn again at a higher resolution (`ui_textures.cpp`, from the game's glyphs through stb_truetype) are this project's own.

## Profile code

A profile owns its generated AOT corpus, address-specific lowering, HLE behavior and native fast paths. Those files remain isolated under `profiles/<id>` so they do not become hidden dependencies of the generic framework.

## Analog camera

`profiles/mhp3rd/host/camera/` was written from this project's own NPJB-40001 executable analysis and run-time traces. The camera caller, structure offsets, 16-bit yaw format and height-filter coefficient are observed facts. Continuous pitch uses an independently written spherical-orbit calculation. No third-party camera-mod code is included or adapted.

## Developer encounters

`host/debug/encounter.*` was independently written from this project's private
NPJB-40001 executable analysis, actor-table write traces and bounded copied-save
quest runs. Initial-area choice, the twenty-slot actor manager, spawn-record
offsets, Barioth's model accessor/PMO header and hunter transform fields are
observed format/address facts. Bounded normal quest abandonment also traced
the game's Barioth/base actor destructors and verified village cleanup without
save writes. The preset retains original quest/resource/AI
lifecycle; no third-party spawn/cheat implementation or game-derived corpus is
included. Public tests construct independent synthetic RAM and model headers.

## Adaptive touch controls

Original attack-stick prototype by [@xiubanxian](https://github.com/xiubanxian)
in [PR #342](https://github.com/TeamGDB/Yakumo/pull/342). The Adaptive gesture
state machine, ownership, timing, renderer integration and regression tests are
independently implemented. No source from the prototype is copied into this
implementation. The public behavior of MHFU's touch UI informs the interaction
concept (weapon-specific flick actions and direct item tap/swipe interaction), as
described in the [developer article](https://hexadrive.jp/hexablog/game/1487/) and
[firsthand playtest](https://www.4gamer.net/games/255/G025550/20140430106/).
No Capcom implementation or game artwork is included.

The SVG studies in `docs/images/adaptive-controls/` and
`docs/images/adaptive-weapons/` are independently drawn from
basic vector geometry. Public MHFU screenshots inform silhouette readability
and control grouping; no icon paths or textures are traced or extracted.
See [ADAPTIVE_CONTROLS.md](ADAPTIVE_CONTROLS.md) for the proposal and references.

## Third-party components

Third-party source, binary dependencies, shader code and notices stay beside the profile that needs them. Their original copyright and license notices must be preserved.

| Component | Used by | License | How it is included |
| --- | --- | --- | --- |
| [Dear ImGui](https://github.com/ocornut/imgui) 1.92.9b | mhp3rd profile: in-game menu and setup screens | MIT | Copy in `profiles/mhp3rd/third_party/imgui` with its `LICENSE.txt`; local debug texture-ID formatting, checked texture allocation glyph rectangle validation and font bitmap validation patches are recorded in its README |
| [tiny-AES-c](https://github.com/kokke/tiny-AES-c) | mhp3rd profile: installer and save data | Unlicense (public domain) | Unmodified copy in `profiles/mhp3rd/third_party/tiny_aes` with its `UNLICENSE` |
| [stb_truetype](https://github.com/nothings/stb) 1.26 | mhp3rd profile: game text | MIT or public domain | Single header, `profiles/mhp3rd/third_party/stb_truetype.h`, notice at its end; independently written local checks for bitmap dimensions, strides, coordinate conversion, SDF/rasterizer allocation failure and baked-glyph bounds |
| [stb_image](https://github.com/nothings/stb) 2.30 and stb_image_write 1.16 | mhp3rd profile: texture pack images (PNG only) | MIT or public domain | Single headers from commit `2c980bb`, `profiles/mhp3rd/third_party/stb_image.h` and `stb_image_write.h`, notices at their ends; local patches check 16-bit channel conversion and PNG row-copy sizes, and validate PNG writer dimensions, strides and buffer growth with allocation-failure cleanup |
| [xxHash](https://github.com/Cyan4973/xxHash) 0.8.3 | mhp3rd profile: texture pack keys | BSD-2-Clause | Unmodified `xxhash.h` of release v0.8.3 in `profiles/mhp3rd/third_party/xxhash` with its `LICENSE` |
| [SDL3](https://www.libsdl.org/) | mhp3rd profile: window, input, audio output | zlib | External dependency, linked dynamically; Linux releases ship an unmodified build in `lib/` |
| [FFmpeg](https://ffmpeg.org/) (`libavcodec`, `libavutil`) | mhp3rd profile: ATRAC3 music and H.264/ATRAC3plus movie decoding (`profiles/mhp3rd/host/audio/atrac_decoder.cpp`, `profiles/mhp3rd/host/movie/avc_decoder.cpp`) | LGPL-2.1-or-later (the Windows build: LGPL-3.0-or-later) | Linked dynamically; no FFmpeg source is in the repository. By default the build downloads the unmodified [FFmpeg 7.1.5 release](https://ffmpeg.org/releases/ffmpeg-7.1.5.tar.xz) (SHA-256 `de668509caf9e35e3cd162473441fdb29538c6d96ed080292b3cf9e6fc5d558f`) and builds it with `--enable-shared --disable-static --disable-programs --disable-doc --disable-avdevice --disable-avformat --disable-avfilter --disable-swscale --disable-swresample --disable-network --disable-autodetect --disable-everything --enable-decoder=atrac3,atrac3p,h264 --disable-x86asm --disable-debug` (`profiles/mhp3rd/cmake/FFmpeg.cmake`). On Windows it uses the unmodified prebuilt [LGPL shared build](https://github.com/BtbN/FFmpeg-Builds/releases/download/autobuild-2026-06-30-13-34/ffmpeg-n7.1.5-1-g7d0e842004-win64-lgpl-shared-7.1.zip) of FFmpeg 7.1.5 (commit `7d0e842004`) from [BtbN/FFmpeg-Builds](https://github.com/BtbN/FFmpeg-Builds). The licence text and a note with the source location and configuration are copied next to the libraries. `-DMHP3RD_FFMPEG=system` uses an FFmpeg found through `pkg-config` instead |
| [Simple Icons](https://github.com/simple-icons/simple-icons) | Website: GitHub and Discord navigation icons | CC0-1.0 | Unmodified SVGs from commit `98820a4dc8c363ca72fa2c0d294ea4a0a9bba75d` in `site/assets/` |
| [Noto Sans CJK JP](https://github.com/notofonts/noto-cjk) | mhp3rd releases: fallback font for Japanese text | SIL Open Font License 1.1 | Downloaded by the release build, shipped in `fonts/`; not in the repository |

Released builds carry these notices in `profiles/mhp3rd/packaging/THIRD_PARTY_NOTICES.md`, together with the license texts; `RELEASING.md` describes how they are built.

## Contribution rule

Do not paste or adapt source from a project whose license is incompatible with the destination file. Reimplement required behavior from specifications, observations or independently documented semantics, and record the source of third-party material when it is intentionally included under a compatible license.

Code in `profiles/mhp3rd/host/adhoc` is under the GPL with the Classpath exception. New ad hoc networking code goes there, and code from there stays there rather than moving into MIT-licensed files.

## Plain fragment alpha variants

The compatibility alpha-free shader independently modifies this repository's
`ge.frag`; no external implementation was copied. Khronos SPIR-V instruction
facts (`OpKill` and specialization constants) are used by the binary regression
check. Arm's [Bifrost performance-counter documentation](https://developer.arm.com/community/arm-community-blogs/b/mobile-graphics-and-gaming-blog/posts/mali-bifrost-family-performance-counters)
explains why shader-dependent coverage can prevent an early depth/stencil
update. This motivates testing a no-discard variant; actual device measurements
and their limits belong in COMPATIBILITY.md. Hardware counter
behavior is not inferred solely from a shader's source.
