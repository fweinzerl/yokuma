# Building

Linux only. `make help` lists the commands; the [Makefile](../Makefile) shows what each one runs.

## Prerequisites

- CMake, Ninja, a C++20 compiler, Python 3, `make`
- SDL3, Vulkan headers and loader, `glslangValidator`; pass their location in `CMAKE_ARGS="-DCMAKE_PREFIX_PATH=..."` if they are not installed system-wide
- Your own disc image of NPJB-40001 and its decrypted `EBOOT.ELF`

The first configure downloads and builds FFmpeg 7.1.5 (`profiles/mhp3rd/cmake/FFmpeg.cmake`). Offline, put `ffmpeg-7.1.5.tar.xz` into `<build dir>/_deps/downloads/` first.

## Steps

```sh
make configure
make game ISO=/path/to/image.iso ELF=/path/to/EBOOT.ELF
make generate
make yokuma
make overlays
make run
```

Check the configure output for `mhp3rd: Vulkan renderer enabled`; without SDL3, Vulkan or `glslangValidator` it builds a program without a window.

## Costs

- The generated units need gigabytes of memory each; keep `JOBS` low. `-DPSPRECOMP_GENERATED_JOBS=N` limits them separately.
- `make overlays` takes the longest and is resumable. Overlays without a library run in the interpreter, slowly.
- Host code rebuilds in seconds. Changes under `include/psprecomp/` rebuild every generated unit and every overlay.
- Another checkout can reuse the generated code (copy `profiles/mhp3rd/generated/` with plain `cp -R`) and the overlays (`MHP3RD_OVERLAY_DIR=/path/to/bin/overlays`, as long as `include/psprecomp/` is the same).
- Build only through `cmake --build` (or `make`): it locks the build directory and repairs a damaged `.ninja_deps`. Never delete `.ninja_deps` or `.ninja_log`.
