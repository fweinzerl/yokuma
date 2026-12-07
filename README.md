# yokuma

A personal reinterpretation of **Monster Hunter Portable 3rd HD Ver.** (`NPJB-40001`), running natively on a PC.

yokuma is a fork of [Yakumo](https://github.com/TeamGDB/Yakumo) by TeamGDB, which ports the game by statically recompiling its PSP code to C++ and supplying the PSP system around it. All credit for that work belongs to the Yakumo and [PSPRecomp](https://github.com/jessicanataliagta/PSPRecomp) contributors. yokuma is not affiliated with or endorsed by them; for a faithful way to play the original game, use Yakumo.

## Goal

yokuma does not aim to reproduce the original game faithfully. It replaces the recompiled original code step by step with its own native implementation: typed data instead of the PSP memory image, no code overlays, no address arithmetic. Yakumo already replaced everything below the game (system software, graphics, audio); yokuma grows that native layer upwards into the game itself. The native layer is to become Rust: Rust already drives the start, and the C++ host is a set of libraries it calls until they are replaced.

Compatibility with mods, other platforms or PSP hardware is not a goal. Features of Yakumo that do not serve this goal have been removed: the installer, Android and touch controls, mods, text translations (I hope to bring this back at some point) and release packaging. Sorry Android people, but this will allow me to work much faster.

## Status

Early. The game runs as it does in Yakumo, from recompiled original code; the native replacement has started with a first test. Only Linux is used and tested.

## Requirements

- Your own copy of the game: the disc image and its decrypted executable. Nothing from the game is included here.
- The English fan translation is what yokuma is developed against.
- Optional: an HD texture pack in PPSSPP's format.
- CMake, Ninja, a C++20 compiler, Rust with Cargo, Python 3, SDL3, Vulkan and `glslangValidator`.

## Getting started

`make help` lists every command; [`docs/BUILDING.md`](docs/BUILDING.md) has the prerequisites.

1. `make configure`
2. `make game ISO=image.iso ELF=EBOOT.ELF` prepares the game directory `profiles/mhp3rd/game` (`EBOOT.ELF`, `disc.iso`, `ms0/`; settings, caches and logs are kept there too).
3. `make generate`, then `make yokuma`
4. `make overlays` (the longest step, resumable)
5. `make run`, or `out/mhp3rd/bin/yokuma <game_dir>`

Settings: [`docs/SETTINGS.md`](docs/SETTINGS.md).

An HD texture pack goes into `<game_dir>/textures/NPJB40001/`.

## Legal

yokuma is not affiliated with, authorized or endorsed by CAPCOM, Sony or any of their affiliates. Monster Hunter, CAPCOM, PlayStation, PSP and all related trademarks and game content belong to their respective owners and are named only for identification. This repository contains no game assets, no game code and no code generated from it; you provide your own legally obtained copy and are responsible for using it lawfully.

## License

MIT (see [`LICENSE`](LICENSE)), except for the ad hoc networking in [`profiles/mhp3rd/host/adhoc`](profiles/mhp3rd/host/adhoc), which is under the GNU GPL, version 3 or later, with the Classpath exception. Third-party components and their licenses are listed in [`profiles/mhp3rd/THIRD_PARTY_NOTICES.md`](profiles/mhp3rd/THIRD_PARTY_NOTICES.md) and [`docs/SOURCE_PROVENANCE.md`](docs/SOURCE_PROVENANCE.md).
