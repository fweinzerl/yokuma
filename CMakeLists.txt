cmake_minimum_required(VERSION 3.20)
project(PSPRecomp VERSION 0.1.0 LANGUAGES CXX)

set(CMAKE_CXX_STANDARD 20)
set(CMAKE_CXX_STANDARD_REQUIRED ON)
set(CMAKE_CXX_EXTENSIONS OFF)
set(CMAKE_EXPORT_COMPILE_COMMANDS ON)

include(cmake/BuildLock.cmake)

# A compiler cache turns a lost .ninja_deps, a clean or a regenerated corpus
# into seconds of cache hits instead of a full rebuild of the generated units.
option(PSPRECOMP_CCACHE "Compile through ccache when it is installed" ON)
if(PSPRECOMP_CCACHE AND NOT CMAKE_CXX_COMPILER_LAUNCHER)
    find_program(PSPRECOMP_CCACHE_PROGRAM ccache)
    if(PSPRECOMP_CCACHE_PROGRAM)
        set(CMAKE_CXX_COMPILER_LAUNCHER "${PSPRECOMP_CCACHE_PROGRAM}")
        # Hash paths inside the checkout relative to it, so checkouts at other
        # paths share cache entries (ccache 4.8+ reads settings given this way).
        execute_process(COMMAND "${PSPRECOMP_CCACHE_PROGRAM}" --version
            OUTPUT_VARIABLE _psprecomp_ccache_version ERROR_QUIET)
        if(_psprecomp_ccache_version MATCHES "version ([0-9]+\\.[0-9]+)"
           AND CMAKE_MATCH_1 VERSION_GREATER_EQUAL "4.8")
            list(APPEND CMAKE_CXX_COMPILER_LAUNCHER "base_dir=${PROJECT_SOURCE_DIR}")
        endif()
        message(STATUS "Compiling through ${PSPRECOMP_CCACHE_PROGRAM}")
    endif()
endif()

# Each generated AOT unit takes well over a gigabyte to compile. Ninja runs the
# compiles of targets in this pool at most this many at a time, whatever -j
# the build was started with. The default allows one per 4 GiB of memory.
cmake_host_system_information(RESULT _psprecomp_memory_mib QUERY TOTAL_PHYSICAL_MEMORY)
math(EXPR _psprecomp_default_jobs "${_psprecomp_memory_mib} / 4096")
if(_psprecomp_default_jobs LESS 1)
    set(_psprecomp_default_jobs 1)
endif()
set(PSPRECOMP_GENERATED_JOBS "${_psprecomp_default_jobs}" CACHE STRING
    "Maximum concurrent compiles of generated AOT code (Ninja generators only)")
if(NOT PSPRECOMP_GENERATED_JOBS MATCHES "^[1-9][0-9]*$")
    message(FATAL_ERROR "PSPRECOMP_GENERATED_JOBS must be a positive integer")
endif()
set_property(GLOBAL APPEND PROPERTY JOB_POOLS psprecomp_generated=${PSPRECOMP_GENERATED_JOBS})

option(PSPRECOMP_BUILD_TESTS "Build reusable PSPRecomp tests" ON)

set(PSPRECOMP_GENERATED_OPT_LEVEL "2" CACHE STRING
    "Optimization level for generated AOT units (0, 1, 2 or 3)")
set_property(CACHE PSPRECOMP_GENERATED_OPT_LEVEL PROPERTY STRINGS 0 1 2 3)
if(NOT PSPRECOMP_GENERATED_OPT_LEVEL MATCHES "^[0-3]$")
    message(FATAL_ERROR "PSPRECOMP_GENERATED_OPT_LEVEL must be 0, 1, 2 or 3")
endif()

option(PSPRECOMP_LTO "Enable link-time/whole-program optimization" OFF)
option(PSPRECOMP_NATIVE_AVX2 "Use AVX2 code generation for optimized MSVC builds" OFF)
option(PSPRECOMP_HOST_AVX "Use AVX for host-side scalar floor/ceil hot paths on MSVC" ON)
option(PSPRECOMP_AOT_ASSUME_NO_WRITE_WATCH
    "Remove per-store write-watch branch from production AOT fast memory" OFF)
option(PSPRECOMP_AOT_PRODUCTION_FASTPATHS
    "Compile out AOT chain diagnostic/counter branches for production builds" OFF)
set(PSPRECOMP_MSVC_CGTHREADS "0" CACHE STRING
    "MSVC LTCG code-generation threads (0 = compiler default)")
if(NOT PSPRECOMP_MSVC_CGTHREADS MATCHES "^[0-9]+$")
    message(FATAL_ERROR "PSPRECOMP_MSVC_CGTHREADS must be a non-negative integer")
endif()

# Bare /MP lets cl.exe spawn one front-end per logical core, and MSBuild /m
# multiplies that by the number of projects it builds in parallel.  On the VCS
# profile each generated AOT unit costs well over a gigabyte at /Ox /Ob3, so the
# unbounded product exhausts physical memory.  Cap the per-cl.exe degree here and
# let the build scripts pick a memory-aware value.
set(PSPRECOMP_MSVC_MP_JOBS "0" CACHE STRING
    "Max cl.exe front-ends (0 = logical-core default, 1 = disable /MP)")
if(NOT PSPRECOMP_MSVC_MP_JOBS MATCHES "^[0-9]+$")
    message(FATAL_ERROR "PSPRECOMP_MSVC_MP_JOBS must be a non-negative integer")
endif()
if(PSPRECOMP_MSVC_MP_JOBS STREQUAL "0")
    set(PSPRECOMP_MSVC_MP_FLAG "/MP")
elseif(PSPRECOMP_MSVC_MP_JOBS STREQUAL "1")
    # Omitting /MP is materially different from /MP1: the latter still creates
    # and communicates with a child compiler process and can fail with D8040.
    set(PSPRECOMP_MSVC_MP_FLAG "")
else()
    set(PSPRECOMP_MSVC_MP_FLAG "/MP${PSPRECOMP_MSVC_MP_JOBS}")
endif()

if(PSPRECOMP_AOT_ASSUME_NO_WRITE_WATCH)
    add_compile_definitions(PSPRECOMP_AOT_ASSUME_NO_WRITE_WATCH=1)
endif()
if(PSPRECOMP_AOT_PRODUCTION_FASTPATHS)
    add_compile_definitions(PSPRECOMP_AOT_PRODUCTION_FASTPATHS=1)
endif()
if(MSVC AND PSPRECOMP_NATIVE_AVX2)
    add_compile_options($<$<CONFIG:Release>:/arch:AVX2>
                        $<$<CONFIG:RelWithDebInfo>:/arch:AVX2>)
endif()

if(PSPRECOMP_LTO)
    include(CheckIPOSupported)
    check_ipo_supported(RESULT PSPRECOMP_LTO_SUPPORTED OUTPUT PSPRECOMP_LTO_REASON)
    if(PSPRECOMP_LTO_SUPPORTED)
        set(CMAKE_INTERPROCEDURAL_OPTIMIZATION_RELEASE ON)
        set(CMAKE_INTERPROCEDURAL_OPTIMIZATION_RELWITHDEBINFO ON)
        set(CMAKE_INTERPROCEDURAL_OPTIMIZATION_MINSIZEREL ON)
    else()
        message(WARNING "Whole-program optimization unavailable: ${PSPRECOMP_LTO_REASON}")
    endif()
endif()

# Keep the runtime as an object library so profile executables own its objects.
# On Windows this also lets WINDOWS_EXPORT_ALL_SYMBOLS include runtime symbols
# in the executable's import library for separately linked overlay modules.
add_library(psprecomp_core OBJECT
    codegen/psprecomp/decoder.cpp
    codegen/psprecomp/elf32.cpp
    codegen/psprecomp/program_analysis.cpp
    legacy/psprecomp/deflate.cpp
    legacy/psprecomp/guest_memory.cpp
    legacy/psprecomp/interpreter.cpp
    legacy/psprecomp/nid_registry.cpp
    legacy/psprecomp/runtime.cpp
    legacy/psprecomp/sha256.cpp
)
target_include_directories(psprecomp_core PUBLIC
    ${CMAKE_CURRENT_SOURCE_DIR}/legacy ${CMAKE_CURRENT_SOURCE_DIR}/codegen)
target_compile_definitions(psprecomp_core PRIVATE
    $<$<CXX_COMPILER_ID:MSVC>:_CRT_SECURE_NO_WARNINGS>)
if(MSVC)
    target_compile_options(psprecomp_core PRIVATE /W4 /permissive- /EHsc ${PSPRECOMP_MSVC_MP_FLAG}
        $<$<CONFIG:Release>:/Ob3> $<$<CONFIG:RelWithDebInfo>:/Ob3>)
else()
    target_compile_options(psprecomp_core PRIVATE -Wall -Wextra -Wpedantic -Wconversion -Wshadow)
endif()

add_executable(psp_analyze codegen/analyzer_main.cpp)
target_link_libraries(psp_analyze PRIVATE psprecomp_core)
target_compile_definitions(psp_analyze PRIVATE
    PSPRECOMP_DEFAULT_NIDS_CSV="${CMAKE_CURRENT_SOURCE_DIR}/config/nids.csv")

add_executable(psp_recomp codegen/codegen_main.cpp)
target_link_libraries(psp_recomp PRIVATE psprecomp_core)

function(psprecomp_enable_host_avx target)
    # /arch:AVX appears after the directory-wide /arch:AVX2 option in MSVC's
    # command line and therefore silently downgrades the whole target. AVX2
    # already includes the AVX scalar instructions this compatibility switch
    # was introduced for, so do not emit the weaker override in an AVX2 build.
    if(PSPRECOMP_HOST_AVX AND MSVC AND NOT PSPRECOMP_NATIVE_AVX2)
        target_compile_options(${target} PRIVATE /arch:AVX)
    endif()
endfunction()

if(PSPRECOMP_BUILD_TESTS)
    enable_testing()
endif()

# The AOT corpus is derived from the user's executable and is not committed.
# Until scripts/generate.sh has produced it, link an empty registry instead.
file(GLOB MHP3RD_GENERATED CONFIGURE_DEPENDS "${PROJECT_SOURCE_DIR}/generated/*.cpp")
if(MHP3RD_GENERATED)
    list(LENGTH MHP3RD_GENERATED MHP3RD_GENERATED_COUNT)
    message(STATUS "mhp3rd: ${MHP3RD_GENERATED_COUNT} generated AOT units")
    if(MSVC)
        if(PSPRECOMP_GENERATED_OPT_LEVEL STREQUAL "0")
            set(MHP3RD_GENERATED_OPTIONS "/Od;/bigobj")
        else()
            set(MHP3RD_GENERATED_OPTIONS "/O${PSPRECOMP_GENERATED_OPT_LEVEL};/Ob0;/bigobj")
        endif()
    else()
        set(MHP3RD_GENERATED_OPTIONS "-O${PSPRECOMP_GENERATED_OPT_LEVEL};-g0")
    endif()
    set_source_files_properties(${MHP3RD_GENERATED} PROPERTIES COMPILE_OPTIONS "${MHP3RD_GENERATED_OPTIONS}")

    # The analog camera wraps the game's camera rotation helper, and main.cpp
    # has to hand it the generated unit that helper was compiled into. Which
    # unit that is depends on how the generator partitions the code, so read it
    # from the corpus instead of naming it: a new partition then finds its own
    # unit, and a corpus without the helper stops the build here rather than
    # letting the camera call the wrong code in game.
    set(MHP3RD_CAMERA_HELPER_UNIT "")
    foreach(unit IN LISTS MHP3RD_GENERATED)
        file(STRINGS "${unit}" hit REGEX "register_function\\(0x08878B70u, &recomp_unit_[0-9]+," LIMIT_COUNT 1)
        if(hit)
            string(REGEX MATCH "recomp_unit_[0-9]+" MHP3RD_CAMERA_HELPER_UNIT "${hit}")
            break()
        endif()
    endforeach()
    if(NOT MHP3RD_CAMERA_HELPER_UNIT)
        message(FATAL_ERROR "mhp3rd: no generated unit registers the camera rotation helper 0x08878B70; "
                            "regenerate the corpus from the supported executable, or update "
                            "legacy/camera/game_camera.cpp if the helper has moved")
    endif()
    message(STATUS "mhp3rd: camera rotation helper in ${MHP3RD_CAMERA_HELPER_UNIT}")

    # Developer encounter setup wraps the game's initial-area choice. Locate
    # its unit without coupling the host to one generated partition.
    foreach(unit IN LISTS MHP3RD_GENERATED)
        file(STRINGS "${unit}" encounter_hit REGEX "register_function\\(0x088BDEECu, &recomp_unit_[0-9]+," LIMIT_COUNT 1)
        if(encounter_hit)
            string(REGEX MATCH "recomp_unit_[0-9]+" MHP3RD_ENCOUNTER_HELPER_UNIT "${encounter_hit}")
            break()
        endif()
    endforeach()

    # A regenerated corpus with the same file names must be read again.
    set_property(DIRECTORY APPEND PROPERTY CMAKE_CONFIGURE_DEPENDS ${MHP3RD_GENERATED})
else()
    message(STATUS "mhp3rd: no generated AOT units; run scripts/generate.sh")
    set(MHP3RD_GENERATED legacy/generated_stub.cpp)
endif()

# Renderer: SDL3 for the window and Vulkan for drawing. Both are optional so the
# profile still builds headless on a machine without them.
option(MHP3RD_RENDERER "Build the Vulkan renderer" ON)
set(MHP3RD_RENDERER_SOURCES)
if(MHP3RD_RENDERER)
    find_package(SDL3 QUIET)
    find_package(Vulkan QUIET)
    find_program(MHP3RD_GLSLANG NAMES glslangValidator glslang)
    if(SDL3_FOUND AND Vulkan_FOUND AND MHP3RD_GLSLANG)
        set(MHP3RD_SHADER_INC "${CMAKE_CURRENT_BINARY_DIR}/generated_shaders/ge_shaders.inc")
        set(MHP3RD_SHADERS
            "kGeVertexShader=${PROJECT_SOURCE_DIR}/legacy/gpu/shaders/ge.vert"
            "kGeRawVertexShader=GE_RAW_VERTICES@${PROJECT_SOURCE_DIR}/legacy/gpu/shaders/ge.vert"
            "kGeCheckVertexShader=GE_RAW_VERTICES,GE_CHECK_DECODE@${PROJECT_SOURCE_DIR}/legacy/gpu/shaders/ge.vert"
            "kGeFragmentShader=${PROJECT_SOURCE_DIR}/legacy/gpu/shaders/ge.frag"
            "kGeFragmentShaderPlain=GE_NO_SPECIALIZATION@${PROJECT_SOURCE_DIR}/legacy/gpu/shaders/ge.frag"
            "kGeFragmentShaderPlainAlphaFree=GE_NO_SPECIALIZATION,GE_NO_ALPHA_TEST@${PROJECT_SOURCE_DIR}/legacy/gpu/shaders/ge.frag")
        set(MHP3RD_SHADER_SOURCES ${MHP3RD_SHADERS})
        list(TRANSFORM MHP3RD_SHADER_SOURCES REPLACE "^[A-Za-z]+=([A-Z_,]+@)?" "")
        list(REMOVE_DUPLICATES MHP3RD_SHADER_SOURCES)
        add_custom_command(
            OUTPUT "${MHP3RD_SHADER_INC}"
            COMMAND ${CMAKE_COMMAND} -E make_directory "${CMAKE_CURRENT_BINARY_DIR}/generated_shaders"
            COMMAND python3 "${PROJECT_SOURCE_DIR}/scripts/embed_shaders.py" "${MHP3RD_GLSLANG}" "${MHP3RD_SHADER_INC}"
                    ${MHP3RD_SHADERS}
            DEPENDS ${MHP3RD_SHADER_SOURCES}
                    "${PROJECT_SOURCE_DIR}/scripts/embed_shaders.py"
            COMMENT "Compiling GE shaders to SPIR-V")
        add_custom_target(mhp3rd_shaders DEPENDS "${MHP3RD_SHADER_INC}")
        # Dear ImGui (third_party/imgui, unmodified) draws the port's own
        # interface over the game.
        set(MHP3RD_RENDERER_SOURCES
            legacy/gpu/descriptor_pools.cpp
            legacy/gpu/device_report.cpp
            legacy/gpu/frame_interpolation.cpp
            legacy/gpu/frame_pacing.cpp
            legacy/gpu/replacement_textures.cpp
            legacy/gpu/mmpx.cpp
            legacy/gpu/ui_textures.cpp
            legacy/gpu/vulkan_renderer.cpp
            legacy/input/gamepad_devices.cpp
            legacy/ui/bindings_editor.cpp
            legacy/ui/controllers_screen.cpp
            legacy/ui/file_browser.cpp
            legacy/ui/input_script.cpp
            legacy/ui/layer.cpp
            legacy/ui/menu.cpp
            legacy/ui/combat_overlay.cpp
            legacy/ui/save_screen.cpp
            legacy/ui/text_input.cpp
            legacy/ui/hud_editor.cpp
            legacy/ui/widgets.cpp
            third_party/imgui/imgui.cpp
            third_party/imgui/imgui_draw.cpp
            third_party/imgui/imgui_tables.cpp
            third_party/imgui/imgui_widgets.cpp
            third_party/imgui/backends/imgui_impl_sdl3.cpp
            third_party/imgui/backends/imgui_impl_vulkan.cpp)
        message(STATUS "mhp3rd: Vulkan renderer enabled")
    else()
        message(STATUS "mhp3rd: renderer disabled (SDL3, Vulkan or glslang not found)")
        set(MHP3RD_RENDERER OFF)
    endif()
endif()

# The build the in-game menu shows: `git describe` of the checkout, refreshed
# on every build but rewritten only when it changes, so only the menu
# recompiles after a commit.
set(MHP3RD_VERSION_HEADER "${CMAKE_CURRENT_BINARY_DIR}/generated_version/yokuma_version.hpp")
add_custom_target(mhp3rd_version
    COMMAND ${CMAKE_COMMAND} -DSOURCE_DIR=${PROJECT_SOURCE_DIR} -DOUTPUT=${MHP3RD_VERSION_HEADER}
            -P "${PROJECT_SOURCE_DIR}/scripts/write_version.cmake"
    BYPRODUCTS "${MHP3RD_VERSION_HEADER}"
    COMMENT "Checking the build version")

# FFmpeg decodes the game's music and its movies; by default it is built with
# the project (see cmake/FFmpeg.cmake).
include("${PROJECT_SOURCE_DIR}/cmake/FFmpeg.cmake")

# GE parsing, texture decoding and the audio mixer are backend independent and
# always built; only the device the sink opens depends on SDL.
set(MHP3RD_HOST_SOURCES
    legacy/app_paths.cpp
    legacy/audio/atrac_decoder.cpp
    legacy/movie/avc_decoder.cpp
    legacy/movie/psmf_demuxer.cpp
    legacy/audio/audio_sink.cpp
    legacy/camera_probe.cpp
    legacy/camera/camera_input.cpp
    legacy/camera/game_aspect.cpp
    legacy/camera/game_camera.cpp
    legacy/camera/lock_on.cpp
    legacy/camera/free_camera.cpp
    legacy/gpu/game_hud.cpp
    legacy/gpu/hud_layout.cpp
    legacy/gpu/hud_packets.cpp
    legacy/gpu/ge_state.cpp
    legacy/gpu/texture_decode.cpp
    legacy/input/bindings.cpp
    legacy/input/chords.cpp
    legacy/input/presets.cpp
    legacy/input/gamepad_mapping.cpp
    legacy/gpu/texture_pack.cpp
    legacy/gpu/screenshot.cpp
    legacy/perf/frame_stats.cpp
    legacy/perf/perf_overlay.cpp
    legacy/platform/utf8_path.cpp
    legacy/overlays.cpp
    legacy/mhp3rd_profile.cpp
    legacy/kernel/kernel.cpp
    legacy/kernel/load_trace.cpp
    legacy/kernel/fast_loading.cpp
    legacy/kernel/fast_forward.cpp
    legacy/kernel/fast_forward_switch.cpp
    legacy/kernel/load_detector.cpp
    legacy/kernel/iso_image.cpp
    legacy/hle/hle_common.cpp
    legacy/hle/hle_threadman.cpp
    legacy/hle/hle_sysmem.cpp
    legacy/hle/hle_io.cpp
    legacy/hle/hle_system.cpp
    legacy/hle/hle_media.cpp
    legacy/audio/guest_pcm.cpp
    legacy/hle/hle_atrac.cpp
    legacy/hle/hle_mpeg.cpp
    legacy/hle/hle_utility.cpp
    legacy/hle/hle_savedata.cpp
    legacy/hle/hle_adhoc.cpp
    legacy/adhoc/client.cpp
    legacy/adhoc/discovery.cpp
    legacy/adhoc/host.cpp
    legacy/adhoc/server.cpp
    legacy/save_data/aes128.cpp
    legacy/save_data/param_sfo.cpp
    legacy/save_data/savedata_crypto.cpp
    legacy/save_data/savedata_store.cpp
    legacy/save_data/save_transfer.cpp
    legacy/install/user_data.cpp
    legacy/settings/settings.cpp
    legacy/game/data_bin.cpp
    legacy/game/monster_state.cpp
    legacy/game/damage_numbers.cpp
    legacy/game/damage_hook.cpp
    legacy/record/cut_recorder.cpp
    legacy/record/func_trace.cpp
    legacy/record/cut.cpp
    legacy/seam/seam.cpp
    legacy/game/audio_settings.cpp
    legacy/game/guest_ram.cpp
    legacy/game/game_data.cpp
    legacy/game/equipment_models.cpp
    legacy/game/weapon_state.cpp
    legacy/game/control_context.cpp
    third_party/tiny_aes/aes.c
)
# tiny-AES-c is C; the project only enables C++, which compiles it unchanged.
set_source_files_properties(third_party/tiny_aes/aes.c PROPERTIES LANGUAGE CXX)

# The recompiled game code gets a target of its own. It needs only the
# psprecomp headers, so definitions and include paths the host adds to
# yokuma (a renderer switch, a new library's headers) do not change its
# compile commands and rebuild all of it. Its objects still link straight into
# the executable, which exports their symbols to the overlay libraries.
# The native code, a Rust static library built by cargo.
set(MHP3RD_NATIVE_LIB "${CMAKE_BINARY_DIR}/native/release/libyokuma_native.a")
set(MHP3RD_LINK_ARGS "${CMAKE_BINARY_DIR}/link_args.txt")
file(GLOB_RECURSE MHP3RD_NATIVE_SOURCES CONFIGURE_DEPENDS "${PROJECT_SOURCE_DIR}/src/*.rs")
add_custom_command(OUTPUT "${MHP3RD_NATIVE_LIB}"
    COMMAND ${CMAKE_COMMAND} -E env MHP3RD_LINK_ARGS=${MHP3RD_LINK_ARGS}
        cargo build --release --lib --manifest-path "${PROJECT_SOURCE_DIR}/Cargo.toml"
        --target-dir "${CMAKE_BINARY_DIR}/native"
    DEPENDS "${PROJECT_SOURCE_DIR}/Cargo.toml" ${MHP3RD_NATIVE_SOURCES}
    COMMENT "Building the native code"
    VERBATIM)
add_custom_target(mhp3rd_native_build DEPENDS "${MHP3RD_NATIVE_LIB}")
add_library(mhp3rd_native INTERFACE)
target_link_libraries(mhp3rd_native INTERFACE "${MHP3RD_NATIVE_LIB}")
add_dependencies(mhp3rd_native mhp3rd_native_build)

add_library(mhp3rd_generated OBJECT ${MHP3RD_GENERATED})
target_include_directories(mhp3rd_generated PRIVATE
    "${PROJECT_SOURCE_DIR}/legacy"
    "${PROJECT_SOURCE_DIR}/generated")
set_target_properties(mhp3rd_generated PROPERTIES JOB_POOL_COMPILE psprecomp_generated)

set(MHP3RD_PROGRAM_SOURCES
    legacy/main.cpp
    ${MHP3RD_HOST_SOURCES}
    ${MHP3RD_RENDERER_SOURCES}
    $<TARGET_OBJECTS:mhp3rd_generated>)
add_library(yokuma_host STATIC ${MHP3RD_PROGRAM_SOURCES})
if(MHP3RD_RENDERER)
    add_dependencies(yokuma_host mhp3rd_shaders mhp3rd_version)
    # The sink opens its own SDL audio subsystem, so it only needs SDL to exist.
    target_compile_definitions(yokuma_host PRIVATE MHP3RD_HAS_RENDERER=1 MHP3RD_HAS_SDL_AUDIO=1 MHP3RD_HAS_SDL=1)
    target_include_directories(yokuma_host PRIVATE
        "${CMAKE_CURRENT_BINARY_DIR}/generated_shaders"
        "${CMAKE_CURRENT_BINARY_DIR}/generated_version"
        "${PROJECT_SOURCE_DIR}/third_party/imgui")
    target_link_libraries(yokuma_host PRIVATE SDL3::SDL3 Vulkan::Vulkan)
endif()
# The host only: the generated code never sees FFmpeg.
mhp3rd_use_ffmpeg(yokuma_host)
target_include_directories(yokuma_host PRIVATE
    "${PROJECT_SOURCE_DIR}/legacy"
    "${PROJECT_SOURCE_DIR}/third_party"
    "${PROJECT_SOURCE_DIR}/generated")
target_link_libraries(yokuma_host PRIVATE psprecomp_core ${CMAKE_DL_LIBS})
if(WIN32)
    # The ad hoc client's and server's sockets, and the list of interfaces;
    # ShellExecuteW, which imgui opens links with.
    target_link_libraries(yokuma_host PRIVATE ws2_32 iphlpapi shell32)
endif()
find_package(Threads REQUIRED)
target_link_libraries(yokuma_host PRIVATE Threads::Threads)
# Only main.cpp needs the camera helper's unit; keeping it off the target keeps
# it off every other unit's command line.
if(MHP3RD_CAMERA_HELPER_UNIT)
    set_property(SOURCE legacy/main.cpp APPEND PROPERTY COMPILE_DEFINITIONS
        MHP3RD_CAMERA_HELPER_UNIT=${MHP3RD_CAMERA_HELPER_UNIT})
endif()
set_target_properties(yokuma_host PROPERTIES JOB_POOL_COMPILE psprecomp_generated)

# Cargo links the program: the host library whole (the generated units register themselves with static initializers),
# what the host needs, and the platform's stack and export options, one argument per line for build.rs.
# Resolves a target's libraries to files or flags.
function(mhp3rd_link_inputs out)
    set(result)
    foreach(item IN LISTS ARGN)
        if(TARGET ${item})
            get_target_property(type ${item} TYPE)
            get_target_property(deps ${item} INTERFACE_LINK_LIBRARIES)
            if(NOT type STREQUAL "INTERFACE_LIBRARY" AND NOT type STREQUAL "OBJECT_LIBRARY")
                get_target_property(file ${item} IMPORTED_IMPLIB)
                if(NOT file)
                    get_target_property(file ${item} LOCATION)
                endif()
                list(APPEND deps "${file}")
                if(file AND NOT WIN32)
                    get_filename_component(dir "${file}" DIRECTORY)
                    list(APPEND result "-Wl,-rpath,${dir}")
                endif()
            endif()
            list(FILTER deps EXCLUDE REGEX "-NOTFOUND$")
            if(deps)
                mhp3rd_link_inputs(nested ${deps})
                list(APPEND result ${nested})
            endif()
        elseif(item MATCHES "^[A-Za-z0-9_]+$" AND MSVC)
            list(APPEND result "${item}.lib")
        elseif(item MATCHES "^[A-Za-z0-9_]+$")
            list(APPEND result "-l${item}")
        else()
            list(APPEND result "${item}")
        endif()
    endforeach()
    set(${out} "${result}" PARENT_SCOPE)
endfunction()
get_target_property(MHP3RD_HOST_LIBS yokuma_host LINK_LIBRARIES)
mhp3rd_link_inputs(MHP3RD_HOST_LIBS ${MHP3RD_HOST_LIBS})
if(MSVC)
    set(MHP3RD_LINK_PLATFORM "/WHOLEARCHIVE:$<TARGET_FILE:yokuma_host>" /STACK:67108864)
elseif(APPLE)
    set(MHP3RD_LINK_PLATFORM "-Wl,-force_load,$<TARGET_FILE:yokuma_host>" -Wl,-export_dynamic -Wl,-stack_size,0x4000000)
else()
    set(MHP3RD_LINK_PLATFORM -Wl,--whole-archive "$<TARGET_FILE:yokuma_host>" -Wl,--no-whole-archive -Wl,--export-dynamic)
endif()
if(NOT MSVC)
    list(TRANSFORM CMAKE_CXX_IMPLICIT_LINK_LIBRARIES PREPEND "-l" OUTPUT_VARIABLE MHP3RD_CXX_RUNTIME)
    list(APPEND MHP3RD_LINK_PLATFORM ${MHP3RD_CXX_RUNTIME})
endif()
if(MHP3RD_FFMPEG_RPATH)
    list(APPEND MHP3RD_LINK_PLATFORM "-Wl,-rpath,${MHP3RD_FFMPEG_RPATH}")
endif()
string(REPLACE "," "$<COMMA>" MHP3RD_HOST_LIBS "${MHP3RD_HOST_LIBS}")
list(JOIN MHP3RD_LINK_PLATFORM "\n" MHP3RD_LINK_CONTENT)
file(GENERATE OUTPUT "${MHP3RD_LINK_ARGS}" CONTENT "${MHP3RD_LINK_CONTENT}\n$<JOIN:${MHP3RD_HOST_LIBS},\n>\n")

add_custom_command(OUTPUT "${CMAKE_BINARY_DIR}/bin/yokuma"
    COMMAND ${CMAKE_COMMAND} -E env MHP3RD_LINK_ARGS=${MHP3RD_LINK_ARGS}
            cargo build --release --bin yokuma --manifest-path "${PROJECT_SOURCE_DIR}/Cargo.toml"
            --target-dir "${CMAKE_BINARY_DIR}/native"
    COMMAND ${CMAKE_COMMAND} -E copy "${CMAKE_BINARY_DIR}/native/release/yokuma" "${CMAKE_BINARY_DIR}/bin/yokuma"
    DEPENDS yokuma_host "${MHP3RD_LINK_ARGS}" "${PROJECT_SOURCE_DIR}/Cargo.toml" "${PROJECT_SOURCE_DIR}/build.rs" ${MHP3RD_NATIVE_SOURCES}
    COMMENT "Linking the program"
    VERBATIM)
add_custom_target(yokuma ALL DEPENDS "${CMAKE_BINARY_DIR}/bin/yokuma")

# Developer tools (legacy/debug): the menu's Debug page, with cheats for testing,
# and the command file that drives it from a script, shown only when
# MHP3RD_DEBUG_MENU=1 is set at run time.
option(MHP3RD_DEBUG_MENU "Compile the developer tools (Debug page)" ON)
if(MHP3RD_DEBUG_MENU)
    target_sources(yokuma_host PRIVATE
        legacy/debug/debug_console.cpp
        legacy/debug/debug_tools.cpp
        legacy/debug/encounter.cpp
        legacy/debug/game_state.cpp
        legacy/debug/quest_start.cpp)
    if(MHP3RD_RENDERER)
        target_sources(yokuma_host PRIVATE legacy/ui/debug_screen.cpp)
    endif()
    target_compile_definitions(yokuma_host PRIVATE MHP3RD_DEBUG_MENU=1)
    if(MHP3RD_ENCOUNTER_HELPER_UNIT)
        target_compile_definitions(yokuma_host PRIVATE MHP3RD_ENCOUNTER_HELPER_UNIT=${MHP3RD_ENCOUNTER_HELPER_UNIT})
    endif()
    message(STATUS "mhp3rd: developer tools compiled in (shown with MHP3RD_DEBUG_MENU=1)")

    # The game's structures as the tools read and write them, on a buffer.
    add_executable(mhp3rd_debug_tools_tests
        tests/debug_tools_tests.cpp
        tests/encounter_tests.cpp
        legacy/debug/encounter.cpp
        legacy/debug/game_state.cpp
        legacy/debug/quest_start.cpp
        legacy/game/game_data.cpp)
    target_include_directories(mhp3rd_debug_tools_tests PRIVATE "${PROJECT_SOURCE_DIR}/legacy")
    set_target_properties(mhp3rd_debug_tools_tests PROPERTIES RUNTIME_OUTPUT_DIRECTORY "${CMAKE_BINARY_DIR}/bin")
    if(PSPRECOMP_BUILD_TESTS)
        add_test(NAME mhp3rd_debug_tools_tests COMMAND mhp3rd_debug_tools_tests)
    endif()
else()
    message(STATUS "mhp3rd: developer tools not compiled in")
endif()

# Save-data checks that need no game data: crypto test vectors and round trips.
add_executable(mhp3rd_savedata_tests
    tests/savedata_tests.cpp
    legacy/save_data/aes128.cpp
    legacy/save_data/param_sfo.cpp
    legacy/save_data/savedata_crypto.cpp
    legacy/save_data/savedata_store.cpp
    legacy/save_data/save_transfer.cpp
    legacy/platform/utf8_path.cpp
    third_party/tiny_aes/aes.c)
target_include_directories(mhp3rd_savedata_tests PRIVATE
    "${PROJECT_SOURCE_DIR}/legacy"
    "${PROJECT_SOURCE_DIR}/third_party")
set_target_properties(mhp3rd_savedata_tests PROPERTIES RUNTIME_OUTPUT_DIRECTORY "${CMAKE_BINARY_DIR}/bin")
if(PSPRECOMP_BUILD_TESTS)
    add_test(NAME mhp3rd_savedata_tests COMMAND mhp3rd_savedata_tests)
endif()

# Camera dispatch, ownership and integration checks without game data.
add_executable(mhp3rd_camera_tests
    tests/analog_camera_tests.cpp
    legacy/camera/camera_input.cpp
    legacy/camera/game_camera.cpp
    legacy/camera/lock_on.cpp
    legacy/input/bindings.cpp
    legacy/input/chords.cpp
    legacy/input/presets.cpp
    legacy/platform/utf8_path.cpp)
target_include_directories(mhp3rd_camera_tests PRIVATE "${PROJECT_SOURCE_DIR}/legacy")
target_link_libraries(mhp3rd_camera_tests PRIVATE psprecomp_core)
set_target_properties(mhp3rd_camera_tests PROPERTIES RUNTIME_OUTPUT_DIRECTORY "${CMAKE_BINARY_DIR}/bin")
if(PSPRECOMP_BUILD_TESTS)
    add_test(NAME mhp3rd_camera_tests COMMAND mhp3rd_camera_tests)
endif()

# Lock-on: which monster a tap picks, and how it turns the game's camera.
add_executable(mhp3rd_lock_on_tests
    tests/lock_on_tests.cpp
    legacy/camera/camera_input.cpp
    legacy/camera/game_camera.cpp
    legacy/camera/lock_on.cpp
    legacy/input/bindings.cpp
    legacy/input/chords.cpp
    legacy/input/presets.cpp
    legacy/platform/utf8_path.cpp)
target_include_directories(mhp3rd_lock_on_tests PRIVATE "${PROJECT_SOURCE_DIR}/legacy")
target_link_libraries(mhp3rd_lock_on_tests PRIVATE psprecomp_core)
set_target_properties(mhp3rd_lock_on_tests PROPERTIES RUNTIME_OUTPUT_DIRECTORY "${CMAKE_BINARY_DIR}/bin")
if(PSPRECOMP_BUILD_TESTS)
    add_test(NAME mhp3rd_lock_on_tests COMMAND mhp3rd_lock_on_tests)
endif()

# The free camera's geometry, and that it hooks nothing while off.
add_executable(mhp3rd_free_camera_tests
    tests/free_camera_tests.cpp
    legacy/camera/free_camera.cpp
    legacy/settings/settings.cpp
    legacy/install/user_data.cpp
    legacy/input/bindings.cpp
    legacy/input/chords.cpp
    legacy/input/presets.cpp
    legacy/app_paths.cpp
    legacy/platform/utf8_path.cpp)
target_include_directories(mhp3rd_free_camera_tests PRIVATE "${PROJECT_SOURCE_DIR}/legacy")
target_link_libraries(mhp3rd_free_camera_tests PRIVATE psprecomp_core)
set_target_properties(mhp3rd_free_camera_tests PROPERTIES RUNTIME_OUTPUT_DIRECTORY "${CMAKE_BINARY_DIR}/bin")
if(PSPRECOMP_BUILD_TESTS)
    add_test(NAME mhp3rd_free_camera_tests COMMAND mhp3rd_free_camera_tests)
endif()

# The game's view shape: what is written to guest memory, and what is left.
add_executable(mhp3rd_aspect_tests
    tests/game_aspect_tests.cpp
    legacy/camera/game_aspect.cpp)
target_include_directories(mhp3rd_aspect_tests PRIVATE "${PROJECT_SOURCE_DIR}/legacy")
target_link_libraries(mhp3rd_aspect_tests PRIVATE psprecomp_core)
set_target_properties(mhp3rd_aspect_tests PROPERTIES RUNTIME_OUTPUT_DIRECTORY "${CMAKE_BINARY_DIR}/bin")
if(PSPRECOMP_BUILD_TESTS)
    add_test(NAME mhp3rd_aspect_tests COMMAND mhp3rd_aspect_tests)
endif()

# Quest HUD geometry and semantic ownership, using public synthetic inputs.
add_executable(mhp3rd_hud_layout_tests tests/hud_layout_tests.cpp
    legacy/gpu/hud_layout.cpp legacy/gpu/hud_packets.cpp)
target_include_directories(mhp3rd_hud_layout_tests PRIVATE "${PROJECT_SOURCE_DIR}/legacy")
set_target_properties(mhp3rd_hud_layout_tests PROPERTIES RUNTIME_OUTPUT_DIRECTORY "${CMAKE_BINARY_DIR}/bin")
if(PSPRECOMP_BUILD_TESTS)
    add_test(NAME mhp3rd_hud_layout_tests COMMAND mhp3rd_hud_layout_tests)
endif()

# Each platform's settings defaults.
add_executable(mhp3rd_settings_tests
    tests/settings_defaults_tests.cpp
    legacy/settings/settings.cpp
    legacy/install/user_data.cpp
    legacy/app_paths.cpp
    legacy/input/bindings.cpp
    legacy/input/chords.cpp
    legacy/input/presets.cpp
    legacy/platform/utf8_path.cpp)
target_include_directories(mhp3rd_settings_tests PRIVATE "${PROJECT_SOURCE_DIR}/legacy")
target_link_libraries(mhp3rd_settings_tests PRIVATE psprecomp_core)
set_target_properties(mhp3rd_settings_tests PROPERTIES RUNTIME_OUTPUT_DIRECTORY "${CMAKE_BINARY_DIR}/bin")
if(PSPRECOMP_BUILD_TESTS)
    add_test(NAME mhp3rd_settings_tests COMMAND mhp3rd_settings_tests)
endif()

# Screenshots: their names, and the PNG files written. Works in a temporary
# directory; no game data.
add_executable(mhp3rd_screenshot_tests
    tests/screenshot_tests.cpp
    legacy/gpu/screenshot.cpp
    legacy/install/user_data.cpp
    legacy/app_paths.cpp
    legacy/platform/utf8_path.cpp)
target_include_directories(mhp3rd_screenshot_tests PRIVATE
    "${PROJECT_SOURCE_DIR}/legacy"
    "${PROJECT_SOURCE_DIR}/third_party")
target_link_libraries(mhp3rd_screenshot_tests PRIVATE psprecomp_core Threads::Threads)
set_target_properties(mhp3rd_screenshot_tests PROPERTIES RUNTIME_OUTPUT_DIRECTORY "${CMAKE_BINARY_DIR}/bin")
if(PSPRECOMP_BUILD_TESTS)
    add_test(NAME mhp3rd_screenshot_tests COMMAND mhp3rd_screenshot_tests)
endif()

# Fast loading's decision: when a load runs ahead of real time.
add_executable(mhp3rd_fast_loading_tests
    tests/fast_loading_tests.cpp
    legacy/kernel/load_detector.cpp)
target_include_directories(mhp3rd_fast_loading_tests PRIVATE "${PROJECT_SOURCE_DIR}/legacy")
set_target_properties(mhp3rd_fast_loading_tests PROPERTIES RUNTIME_OUTPUT_DIRECTORY "${CMAKE_BINARY_DIR}/bin")
if(PSPRECOMP_BUILD_TESTS)
    add_test(NAME mhp3rd_fast_loading_tests COMMAND mhp3rd_fast_loading_tests)
endif()

# Fast-forward's switch: hold, toggle, and what keeps real time.
add_executable(mhp3rd_fast_forward_tests
    tests/fast_forward_tests.cpp
    legacy/kernel/fast_forward_switch.cpp)
target_include_directories(mhp3rd_fast_forward_tests PRIVATE "${PROJECT_SOURCE_DIR}/legacy")
set_target_properties(mhp3rd_fast_forward_tests PROPERTIES RUNTIME_OUTPUT_DIRECTORY "${CMAKE_BINARY_DIR}/bin")
if(PSPRECOMP_BUILD_TESTS)
    add_test(NAME mhp3rd_fast_forward_tests COMMAND mhp3rd_fast_forward_tests)
endif()

# Texture pack import: finding a pack in the layouts packs come in, the
# checks made before copying, and the copy, swap and backup; and the PSP's DXT
# block layout. No game data.
add_executable(mhp3rd_texture_pack_tests
    tests/texture_pack_tests.cpp
    legacy/gpu/texture_decode.cpp
    legacy/gpu/texture_pack.cpp
    legacy/platform/utf8_path.cpp)
target_include_directories(mhp3rd_texture_pack_tests PRIVATE
    "${PROJECT_SOURCE_DIR}/legacy"
    "${PROJECT_SOURCE_DIR}/legacy/gpu"
    "${PROJECT_SOURCE_DIR}/third_party")
target_link_libraries(mhp3rd_texture_pack_tests PRIVATE psprecomp_core Threads::Threads)
set_target_properties(mhp3rd_texture_pack_tests PROPERTIES RUNTIME_OUTPUT_DIRECTORY "${CMAKE_BINARY_DIR}/bin")
if(PSPRECOMP_BUILD_TESTS)
    add_test(NAME mhp3rd_texture_pack_tests COMMAND mhp3rd_texture_pack_tests)
endif()

# Keyboard and mouse bindings: names, settings.ini spelling, the menu's
# assignment rules and what held keys press. No SDL or game data.
add_executable(mhp3rd_input_tests
    tests/input_tests.cpp
    legacy/input/bindings.cpp
    legacy/input/chords.cpp
    legacy/input/presets.cpp)
target_include_directories(mhp3rd_input_tests PRIVATE "${PROJECT_SOURCE_DIR}/legacy")
set_target_properties(mhp3rd_input_tests PROPERTIES RUNTIME_OUTPUT_DIRECTORY "${CMAKE_BINARY_DIR}/bin")
if(PSPRECOMP_BUILD_TESTS)
    add_test(NAME mhp3rd_input_tests COMMAND mhp3rd_input_tests)
endif()

# Mappings for gamepads SDL does not know (#147): the setup's detection and
# the mapping lines and file it writes. No SDL.
add_executable(mhp3rd_gamepad_mapping_tests
    tests/gamepad_mapping_tests.cpp
    legacy/input/gamepad_mapping.cpp)
target_include_directories(mhp3rd_gamepad_mapping_tests PRIVATE "${PROJECT_SOURCE_DIR}/legacy")
set_target_properties(mhp3rd_gamepad_mapping_tests PROPERTIES RUNTIME_OUTPUT_DIRECTORY "${CMAKE_BINARY_DIR}/bin")
if(PSPRECOMP_BUILD_TESTS)
    add_test(NAME mhp3rd_gamepad_mapping_tests COMMAND mhp3rd_gamepad_mapping_tests)
endif()

# DATA.BIN's obfuscation and directory on synthetic bytes. No game data.
add_executable(mhp3rd_data_bin_tests tests/data_bin_tests.cpp legacy/game/data_bin.cpp)
target_include_directories(mhp3rd_data_bin_tests PRIVATE "${PROJECT_SOURCE_DIR}/legacy")
set_target_properties(mhp3rd_data_bin_tests PROPERTIES RUNTIME_OUTPUT_DIRECTORY "${CMAKE_BINARY_DIR}/bin")
if(PSPRECOMP_BUILD_TESTS)
    add_test(NAME mhp3rd_data_bin_tests COMMAND mhp3rd_data_bin_tests)
endif()

# Which file holds a piece of equipment's model, read from the game's tables
# as equipment mods need it, on a buffer standing for guest memory. No game data.
add_executable(mhp3rd_equipment_models_tests
    tests/equipment_models_tests.cpp
    legacy/game/game_data.cpp
    legacy/game/equipment_models.cpp)
target_include_directories(mhp3rd_equipment_models_tests PRIVATE "${PROJECT_SOURCE_DIR}/legacy")
set_target_properties(mhp3rd_equipment_models_tests PROPERTIES RUNTIME_OUTPUT_DIRECTORY "${CMAKE_BINARY_DIR}/bin")
if(PSPRECOMP_BUILD_TESTS)
    add_test(NAME mhp3rd_equipment_models_tests COMMAND mhp3rd_equipment_models_tests)
endif()

# Shared equipped weapon identity and frame snapshot, with public synthetic records.
add_executable(mhp3rd_weapon_state_tests
    tests/weapon_state_tests.cpp
    legacy/game/game_data.cpp
    legacy/game/equipment_models.cpp
    legacy/game/weapon_state.cpp
    legacy/game/control_context.cpp)
target_include_directories(mhp3rd_weapon_state_tests PRIVATE "${PROJECT_SOURCE_DIR}/legacy")
set_target_properties(mhp3rd_weapon_state_tests PROPERTIES RUNTIME_OUTPUT_DIRECTORY "${CMAKE_BINARY_DIR}/bin")
if(PSPRECOMP_BUILD_TESTS)
    add_test(NAME mhp3rd_weapon_state_tests COMMAND mhp3rd_weapon_state_tests)
endif()

add_executable(mhp3rd_control_context_tests tests/control_context_tests.cpp legacy/game/control_context.cpp)
target_include_directories(mhp3rd_control_context_tests PRIVATE "${PROJECT_SOURCE_DIR}/legacy")
set_target_properties(mhp3rd_control_context_tests PROPERTIES RUNTIME_OUTPUT_DIRECTORY "${CMAKE_BINARY_DIR}/bin")
if(PSPRECOMP_BUILD_TESTS)
    add_test(NAME mhp3rd_control_context_tests COMMAND mhp3rd_control_context_tests)
endif()

# Read-only monster snapshots on bounded synthetic memory.
add_executable(mhp3rd_monster_state_tests tests/monster_state_tests.cpp legacy/game/monster_state.cpp)
target_include_directories(mhp3rd_monster_state_tests PRIVATE "${PROJECT_SOURCE_DIR}/legacy")
set_target_properties(mhp3rd_monster_state_tests PROPERTIES RUNTIME_OUTPUT_DIRECTORY "${CMAKE_BINARY_DIR}/bin")
if(PSPRECOMP_BUILD_TESTS)
    add_test(NAME mhp3rd_monster_state_tests COMMAND mhp3rd_monster_state_tests)
endif()

# Original game sound options and live music gain on synthetic guest memory.
add_executable(mhp3rd_audio_settings_tests tests/audio_settings_tests.cpp legacy/game/audio_settings.cpp)
target_include_directories(mhp3rd_audio_settings_tests PRIVATE "${PROJECT_SOURCE_DIR}/legacy")
set_target_properties(mhp3rd_audio_settings_tests PROPERTIES RUNTIME_OUTPUT_DIRECTORY "${CMAKE_BINARY_DIR}/bin")
if(PSPRECOMP_BUILD_TESTS)
    add_test(NAME mhp3rd_audio_settings_tests COMMAND mhp3rd_audio_settings_tests)
endif()

# Renderer helpers that need no GPU.
# MMPX, the 2D interface's pixel-art upscaler (legacy/gpu/mmpx.hpp).
add_executable(mhp3rd_mmpx_tests tests/mmpx_tests.cpp legacy/gpu/mmpx.cpp)
target_include_directories(mhp3rd_mmpx_tests PRIVATE "${PROJECT_SOURCE_DIR}/legacy")
set_target_properties(mhp3rd_mmpx_tests PROPERTIES RUNTIME_OUTPUT_DIRECTORY "${CMAKE_BINARY_DIR}/bin")
if(PSPRECOMP_BUILD_TESTS)
    add_test(NAME mhp3rd_mmpx_tests COMMAND mhp3rd_mmpx_tests)
endif()

# Descriptor pools counted the way a phone's driver counts them: growth,
# freeing, a driver that refuses early, the pool limit. No GPU is used.
if(Vulkan_FOUND)
    add_executable(mhp3rd_descriptor_pool_tests tests/descriptor_pool_tests.cpp legacy/gpu/descriptor_pools.cpp)
    target_include_directories(mhp3rd_descriptor_pool_tests PRIVATE "${PROJECT_SOURCE_DIR}/legacy"
                                                                     ${Vulkan_INCLUDE_DIRS})
    target_link_libraries(mhp3rd_descriptor_pool_tests PRIVATE Vulkan::Vulkan)
    set_target_properties(mhp3rd_descriptor_pool_tests PROPERTIES
                          RUNTIME_OUTPUT_DIRECTORY "${CMAKE_BINARY_DIR}/bin")
    if(PSPRECOMP_BUILD_TESTS)
        add_test(NAME mhp3rd_descriptor_pool_tests COMMAND mhp3rd_descriptor_pool_tests)
    endif()
endif()

add_executable(mhp3rd_ge_state_tests tests/ge_state_tests.cpp legacy/gpu/ge_state.cpp)
target_include_directories(mhp3rd_ge_state_tests PRIVATE "${PROJECT_SOURCE_DIR}/legacy")
target_link_libraries(mhp3rd_ge_state_tests PRIVATE psprecomp_core)
set_target_properties(mhp3rd_ge_state_tests PROPERTIES RUNTIME_OUTPUT_DIRECTORY "${CMAKE_BINARY_DIR}/bin")
if(PSPRECOMP_BUILD_TESTS)
    add_test(NAME mhp3rd_ge_state_tests COMMAND mhp3rd_ge_state_tests)
    add_custom_target(mhp3rd_ge_state_slow_tests DEPENDS mhp3rd_ge_state_tests)
    add_test(NAME mhp3rd_ge_state_slow_tests COMMAND mhp3rd_ge_state_tests)
    set_tests_properties(mhp3rd_ge_state_slow_tests PROPERTIES ENVIRONMENT "MHP3RD_NO_FAST_DECODE=1")
    add_custom_target(mhp3rd_ge_state_sparse_legacy_tests DEPENDS mhp3rd_ge_state_tests)
    add_test(NAME mhp3rd_ge_state_sparse_legacy_tests COMMAND mhp3rd_ge_state_tests)
    set_tests_properties(mhp3rd_ge_state_sparse_legacy_tests PROPERTIES ENVIRONMENT "MHP3RD_NO_SPARSE_VERTEX_DECODE=1")
    add_custom_target(mhp3rd_ge_state_checked_tests DEPENDS mhp3rd_ge_state_tests)
    add_test(NAME mhp3rd_ge_state_checked_tests COMMAND mhp3rd_ge_state_tests)
    set_tests_properties(mhp3rd_ge_state_checked_tests PROPERTIES
        ENVIRONMENT "MHP3RD_CHECK_DECODE=1;MHP3RD_TRACE_MATERIAL=1;MHP3RD_TRACE_LIGHTING=1;MHP3RD_TRACE_FB_TEXTURES=1"
        TIMEOUT 30 FAIL_REGULAR_EXPRESSION "FAIL:;\\[decode-check\\].*differs over;\\[sparse-decode-check\\].*differs")
endif()

add_executable(mhp3rd_texture_decode_tests
    tests/texture_decode_tests.cpp
    legacy/gpu/texture_decode.cpp)
target_include_directories(mhp3rd_texture_decode_tests PRIVATE "${PROJECT_SOURCE_DIR}/legacy")
target_link_libraries(mhp3rd_texture_decode_tests PRIVATE psprecomp_core)
set_target_properties(mhp3rd_texture_decode_tests PROPERTIES RUNTIME_OUTPUT_DIRECTORY "${CMAKE_BINARY_DIR}/bin")
if(PSPRECOMP_BUILD_TESTS)
    add_test(NAME mhp3rd_texture_decode_tests COMMAND mhp3rd_texture_decode_tests)
    add_custom_target(mhp3rd_texture_decode_slow_tests DEPENDS mhp3rd_texture_decode_tests)
    add_test(NAME mhp3rd_texture_decode_slow_tests COMMAND mhp3rd_texture_decode_tests)
    set_tests_properties(mhp3rd_texture_decode_slow_tests PROPERTIES ENVIRONMENT "MHP3RD_NO_FAST_TEXTURE_DECODE=1;MHP3RD_NO_BUFFER_REUSE=1")
    add_custom_target(mhp3rd_texture_decode_checked_tests DEPENDS mhp3rd_texture_decode_tests)
    add_test(NAME mhp3rd_texture_decode_checked_tests COMMAND mhp3rd_texture_decode_tests)
    set_tests_properties(mhp3rd_texture_decode_checked_tests PROPERTIES
        ENVIRONMENT "MHP3RD_CHECK_TEXTURE_DECODE=1" TIMEOUT 30
        FAIL_REGULAR_EXPRESSION "FAIL:;[1-9][0-9]* differed")
endif()

add_executable(mhp3rd_render_tests tests/render_tests.cpp)
target_include_directories(mhp3rd_render_tests PRIVATE "${PROJECT_SOURCE_DIR}/legacy")
target_link_libraries(mhp3rd_render_tests PRIVATE psprecomp_core)
set_target_properties(mhp3rd_render_tests PROPERTIES RUNTIME_OUTPUT_DIRECTORY "${CMAKE_BINARY_DIR}/bin")
if(PSPRECOMP_BUILD_TESTS)
    add_test(NAME mhp3rd_render_tests COMMAND mhp3rd_render_tests)
endif()

add_executable(mhp3rd_opaque_alpha_tests tests/opaque_alpha_tests.cpp)
target_include_directories(mhp3rd_opaque_alpha_tests PRIVATE "${PROJECT_SOURCE_DIR}/legacy")
set_target_properties(mhp3rd_opaque_alpha_tests PROPERTIES RUNTIME_OUTPUT_DIRECTORY "${CMAKE_BINARY_DIR}/bin")
if(PSPRECOMP_BUILD_TESTS)
    add_test(NAME mhp3rd_opaque_alpha_tests COMMAND mhp3rd_opaque_alpha_tests)
    set_tests_properties(mhp3rd_opaque_alpha_tests PROPERTIES TIMEOUT 30)
endif()

add_executable(mhp3rd_coarse_shading_tests tests/coarse_shading_tests.cpp)
target_include_directories(mhp3rd_coarse_shading_tests PRIVATE "${PROJECT_SOURCE_DIR}/legacy")
set_target_properties(mhp3rd_coarse_shading_tests PROPERTIES RUNTIME_OUTPUT_DIRECTORY "${CMAKE_BINARY_DIR}/bin")
if(PSPRECOMP_BUILD_TESTS)
    add_test(NAME mhp3rd_coarse_shading_tests COMMAND mhp3rd_coarse_shading_tests)
    set_tests_properties(mhp3rd_coarse_shading_tests PROPERTIES TIMEOUT 30)
endif()

# Frame interpolation checks: matching draws, cuts, blending, the present
# clock and the frame rate governor.
add_executable(mhp3rd_interpolation_tests
    tests/interpolation_tests.cpp
    legacy/gpu/frame_interpolation.cpp
    legacy/gpu/frame_pacing.cpp)
target_include_directories(mhp3rd_interpolation_tests PRIVATE
    "${PROJECT_SOURCE_DIR}/legacy"
    "${PROJECT_SOURCE_DIR}/legacy")
set_target_properties(mhp3rd_interpolation_tests PROPERTIES RUNTIME_OUTPUT_DIRECTORY "${CMAKE_BINARY_DIR}/bin")
if(PSPRECOMP_BUILD_TESTS)
    add_test(NAME mhp3rd_interpolation_tests COMMAND mhp3rd_interpolation_tests)
endif()

# The built-in ad hoc server against the client and a raw protocol peer, and
# local network discovery, all over the loopback address.
add_executable(mhp3rd_adhoc_tests
    tests/adhoc_tests.cpp
    legacy/adhoc/client.cpp
    legacy/adhoc/discovery.cpp
    legacy/adhoc/server.cpp)
target_include_directories(mhp3rd_adhoc_tests PRIVATE "${PROJECT_SOURCE_DIR}/legacy")
target_link_libraries(mhp3rd_adhoc_tests PRIVATE Threads::Threads)
if(WIN32)
    target_link_libraries(mhp3rd_adhoc_tests PRIVATE ws2_32 iphlpapi)
endif()
set_target_properties(mhp3rd_adhoc_tests PROPERTIES RUNTIME_OUTPUT_DIRECTORY "${CMAKE_BINARY_DIR}/bin")
if(PSPRECOMP_BUILD_TESTS)
    add_test(NAME mhp3rd_adhoc_tests COMMAND mhp3rd_adhoc_tests)
endif()

# Files under folder names outside ASCII: a Cyrillic user folder, a Japanese
# folder for the disc image. Settings, saves, texture packs, the disc
# image and the executable, in a temporary folder. No game data.
add_executable(mhp3rd_path_tests
    tests/path_tests.cpp
    legacy/app_paths.cpp
    legacy/gpu/screenshot.cpp
    legacy/gpu/texture_pack.cpp
    legacy/input/bindings.cpp
    legacy/input/chords.cpp
    legacy/input/presets.cpp
    legacy/install/user_data.cpp
    legacy/kernel/iso_image.cpp
    legacy/platform/utf8_path.cpp
    legacy/save_data/aes128.cpp
    legacy/save_data/param_sfo.cpp
    legacy/save_data/savedata_crypto.cpp
    legacy/save_data/savedata_store.cpp
    legacy/save_data/save_transfer.cpp
    legacy/settings/settings.cpp
    third_party/tiny_aes/aes.c)
target_include_directories(mhp3rd_path_tests PRIVATE
    "${PROJECT_SOURCE_DIR}/legacy"
    "${PROJECT_SOURCE_DIR}/legacy/gpu"
    "${PROJECT_SOURCE_DIR}/third_party")
target_link_libraries(mhp3rd_path_tests PRIVATE psprecomp_core Threads::Threads)
set_target_properties(mhp3rd_path_tests PROPERTIES RUNTIME_OUTPUT_DIRECTORY "${CMAKE_BINARY_DIR}/bin")
if(PSPRECOMP_BUILD_TESTS)
    add_test(NAME mhp3rd_path_tests COMMAND mhp3rd_path_tests)
endif()

# The host's sources are UTF-8: its text literals (menu text, the Japanese
# sample the font picker checks fonts with) must stay UTF-8 under MSVC, which
# otherwise reads sources in the system's ANSI code page. The recompiled code
# is ASCII and keeps its own flags.
if(MSVC)
    get_property(mhp3rd_targets DIRECTORY PROPERTY BUILDSYSTEM_TARGETS)
    foreach(target IN LISTS mhp3rd_targets)
        get_target_property(target_type ${target} TYPE)
        if((target STREQUAL "yokuma_host" OR target MATCHES "^mhp3rd_.*_tests$")
                AND NOT target_type STREQUAL "UTILITY")
            target_compile_options(${target} PRIVATE /utf-8)
        endif()
    endforeach()
endif()


# Recompiled overlay corpora, produced by scripts/add_overlay.py. Each directory
# under overlays/ holds one corpus and becomes one shared module that the host
# loads at run time, so a new overlay never relinks the executable.
set(MHP3RD_OVERLAY_DIR "${CMAKE_BINARY_DIR}/bin/overlays")

function(mhp3rd_add_overlay meta_path)
    get_filename_component(source_dir "${meta_path}" DIRECTORY)
    get_filename_component(MHP3RD_OVERLAY_PREFIX "${source_dir}" NAME)
    file(STRINGS "${meta_path}" meta_lines REGEX "^(base|size|code_size|hash|name)=")
    foreach(line IN LISTS meta_lines)
        string(REGEX MATCH "^([a-z_]+)=(.+)$" matched "${line}")
        if(NOT matched)
            continue()
        endif()
        string(TOUPPER "${CMAKE_MATCH_1}" key)
        set(MHP3RD_OVERLAY_${key} "${CMAKE_MATCH_2}")
    endforeach()
    if(NOT MHP3RD_OVERLAY_BASE OR NOT MHP3RD_OVERLAY_SIZE OR NOT MHP3RD_OVERLAY_CODE_SIZE
       OR NOT MHP3RD_OVERLAY_HASH OR NOT MHP3RD_OVERLAY_NAME)
        message(WARNING "mhp3rd: incomplete overlay metadata in ${meta_path}")
        return()
    endif()

    file(GLOB sources CONFIGURE_DEPENDS "${source_dir}/*.cpp")
    if(NOT sources)
        message(WARNING "mhp3rd: no sources for overlay ${MHP3RD_OVERLAY_PREFIX}")
        return()
    endif()
    set(entry_point "${CMAKE_CURRENT_BINARY_DIR}/overlays/${MHP3RD_OVERLAY_PREFIX}_module.cpp")
    configure_file("${PROJECT_SOURCE_DIR}/legacy/overlay_module.cpp.in" "${entry_point}" @ONLY)

    set(target "overlay_${MHP3RD_OVERLAY_PREFIX}")
    add_library(${target} MODULE ${sources} "${entry_point}")
    # Headers only: linking psprecomp_core would give the module its own copy of
    # the runtime state the host already owns.
    target_include_directories(${target} PRIVATE
        "${source_dir}" "${PROJECT_SOURCE_DIR}/legacy")
    if(WIN32 OR APPLE)
        # Both linkers want the host binary while linking the module: MSVC for
        # its import library, ld64 as the bundle loader. ELF leaves the host
        # symbols undefined and resolves them when the module is loaded.
        target_link_libraries(${target} PRIVATE yokuma)
    else()
        add_dependencies(${target} yokuma)
    endif()
    if(MSVC)
        target_compile_definitions(${target} PRIVATE PSPRECOMP_IMPORT_HOST_SYMBOLS=1)
        if(PSPRECOMP_GENERATED_OPT_LEVEL STREQUAL "0")
            target_compile_options(${target} PRIVATE /Od /bigobj)
        else()
            target_compile_options(${target} PRIVATE /O${PSPRECOMP_GENERATED_OPT_LEVEL} /Ob0 /bigobj)
        endif()
    else()
        target_compile_options(${target} PRIVATE -O${PSPRECOMP_GENERATED_OPT_LEVEL} -g0)
    endif()
    set_target_properties(${target} PROPERTIES
        JOB_POOL_COMPILE psprecomp_generated
        CXX_VISIBILITY_PRESET hidden
        VISIBILITY_INLINES_HIDDEN ON
        PREFIX ""
        SUFFIX "${CMAKE_SHARED_LIBRARY_SUFFIX}"
        OUTPUT_NAME "${MHP3RD_OVERLAY_PREFIX}"
        LIBRARY_OUTPUT_DIRECTORY "${MHP3RD_OVERLAY_DIR}")
endfunction()

file(GLOB MHP3RD_OVERLAY_METADATA CONFIGURE_DEPENDS "${PROJECT_SOURCE_DIR}/overlays/*/meta.txt")
foreach(meta IN LISTS MHP3RD_OVERLAY_METADATA)
    mhp3rd_add_overlay("${meta}")
endforeach()
list(LENGTH MHP3RD_OVERLAY_METADATA MHP3RD_OVERLAY_COUNT)
message(STATUS "mhp3rd: ${MHP3RD_OVERLAY_COUNT} overlay librar(ies) in ${MHP3RD_OVERLAY_DIR}")

# A cut's code recompiled for recording by scripts/trace_cut.py; the cut recorder loads it from bin/cuts.
file(GLOB MHP3RD_TRACED_CUTS CONFIGURE_DEPENDS "${PROJECT_SOURCE_DIR}/generated/cuts/*/module.cpp")
foreach(module IN LISTS MHP3RD_TRACED_CUTS)
    get_filename_component(source_dir "${module}" DIRECTORY)
    get_filename_component(name "${source_dir}" NAME)
    file(GLOB sources CONFIGURE_DEPENDS "${source_dir}/*.cpp")
    add_library(cut_${name} MODULE ${sources})
    target_include_directories(cut_${name} PRIVATE
        "${source_dir}" "${PROJECT_SOURCE_DIR}/legacy")
    add_dependencies(cut_${name} yokuma)
    target_compile_options(cut_${name} PRIVATE -O${PSPRECOMP_GENERATED_OPT_LEVEL} -g0)
    set_target_properties(cut_${name} PROPERTIES
        JOB_POOL_COMPILE psprecomp_generated
        CXX_VISIBILITY_PRESET hidden
        VISIBILITY_INLINES_HIDDEN ON
        PREFIX ""
        OUTPUT_NAME "${name}"
        LIBRARY_OUTPUT_DIRECTORY "${CMAKE_BINARY_DIR}/bin/cuts")
endforeach()

# Guest PCM staging validates the full mapped range before allocating.
add_executable(mhp3rd_guest_pcm_tests
    tests/guest_pcm_tests.cpp
    legacy/audio/guest_pcm.cpp)
target_include_directories(mhp3rd_guest_pcm_tests PRIVATE "${PROJECT_SOURCE_DIR}/legacy")
target_link_libraries(mhp3rd_guest_pcm_tests PRIVATE psprecomp_core)
set_target_properties(mhp3rd_guest_pcm_tests PROPERTIES RUNTIME_OUTPUT_DIRECTORY "${CMAKE_BINARY_DIR}/bin")
if(PSPRECOMP_BUILD_TESTS)
    add_test(NAME mhp3rd_guest_pcm_tests COMMAND mhp3rd_guest_pcm_tests)
endif()

# PNG size bounds, stride handling and allocation failure recovery.
add_executable(mhp3rd_png_size_tests tests/png_size_tests.cpp)
target_include_directories(mhp3rd_png_size_tests PRIVATE "${PROJECT_SOURCE_DIR}/third_party")
set_target_properties(mhp3rd_png_size_tests PROPERTIES RUNTIME_OUTPUT_DIRECTORY "${CMAKE_BINARY_DIR}/bin")
if(PSPRECOMP_BUILD_TESTS)
    add_test(NAME mhp3rd_png_size_tests COMMAND mhp3rd_png_size_tests)
endif()

# Synthetic 16-bit PNG conversion and checked allocation bounds.
add_executable(mhp3rd_image_conversion_tests tests/image_conversion_tests.cpp)
target_include_directories(mhp3rd_image_conversion_tests PRIVATE "${PROJECT_SOURCE_DIR}/third_party")
set_target_properties(mhp3rd_image_conversion_tests PROPERTIES RUNTIME_OUTPUT_DIRECTORY "${CMAKE_BINARY_DIR}/bin")
if(PSPRECOMP_BUILD_TESTS)
    add_test(NAME mhp3rd_image_conversion_tests COMMAND mhp3rd_image_conversion_tests)
endif()

# Exercise the actual vendor debug formatter, including 64-bit texture IDs.
add_executable(mhp3rd_imgui_security_tests
    tests/imgui_security_tests.cpp
    third_party/imgui/imgui_draw.cpp
    third_party/imgui/imgui_widgets.cpp
    third_party/imgui/imgui_tables.cpp)
target_include_directories(mhp3rd_imgui_security_tests PRIVATE "${PROJECT_SOURCE_DIR}/third_party/imgui")
set_target_properties(mhp3rd_imgui_security_tests PROPERTIES RUNTIME_OUTPUT_DIRECTORY "${CMAKE_BINARY_DIR}/bin")
if(PSPRECOMP_BUILD_TESTS)
    add_test(NAME mhp3rd_imgui_security_tests COMMAND mhp3rd_imgui_security_tests)
endif()

# Dear ImGui's stb_truetype copy against synthetic font cases.
add_executable(mhp3rd_imgui_font_bitmap_tests tests/font_bitmap_security_tests.cpp)
target_include_directories(mhp3rd_imgui_font_bitmap_tests PRIVATE "${PROJECT_SOURCE_DIR}/third_party/imgui")
set_target_properties(mhp3rd_imgui_font_bitmap_tests PROPERTIES RUNTIME_OUTPUT_DIRECTORY "${CMAKE_BINARY_DIR}/bin")
if(PSPRECOMP_BUILD_TESTS)
    add_test(NAME mhp3rd_imgui_font_bitmap_tests COMMAND mhp3rd_imgui_font_bitmap_tests)
endif()

# Synthetic HLE suites link the real headless host with a public empty registry.
add_library(mhp3rd_test_host STATIC ${MHP3RD_HOST_SOURCES} legacy/generated_stub.cpp)
target_link_libraries(mhp3rd_test_host PUBLIC mhp3rd_native)
add_executable(mhp3rd_damage_numbers_tests tests/damage_numbers_tests.cpp)
target_link_libraries(mhp3rd_damage_numbers_tests PRIVATE mhp3rd_test_host)
target_include_directories(mhp3rd_damage_numbers_tests PRIVATE "${PROJECT_SOURCE_DIR}/legacy")
set_target_properties(mhp3rd_damage_numbers_tests PROPERTIES RUNTIME_OUTPUT_DIRECTORY "${CMAKE_BINARY_DIR}/bin")
if(PSPRECOMP_BUILD_TESTS)
    add_test(NAME mhp3rd_damage_numbers_tests COMMAND mhp3rd_damage_numbers_tests)
endif()
target_include_directories(mhp3rd_test_host PUBLIC
    "${PROJECT_SOURCE_DIR}/legacy" "${PROJECT_SOURCE_DIR}/third_party")
target_link_libraries(mhp3rd_test_host PUBLIC psprecomp_core Threads::Threads ${CMAKE_DL_LIBS})
mhp3rd_use_ffmpeg(mhp3rd_test_host)
if(WIN32)
    target_link_libraries(mhp3rd_test_host PUBLIC ws2_32 iphlpapi shell32)
endif()

# Both performance overlays and their mode/log contracts, without a GPU or game data.
add_executable(mhp3rd_perf_overlay_tests tests/perf_overlay_tests.cpp)
target_link_libraries(mhp3rd_perf_overlay_tests PRIVATE mhp3rd_test_host)
set_target_properties(mhp3rd_perf_overlay_tests PROPERTIES RUNTIME_OUTPUT_DIRECTORY "${CMAKE_BINARY_DIR}/bin")
if(PSPRECOMP_BUILD_TESTS)
    add_test(NAME mhp3rd_perf_overlay_tests COMMAND mhp3rd_perf_overlay_tests)
    add_custom_target(mhp3rd_perf_compact_env_tests DEPENDS mhp3rd_perf_overlay_tests)
    add_custom_target(mhp3rd_perf_compact_log_env_tests DEPENDS mhp3rd_perf_overlay_tests)
    add_test(NAME mhp3rd_perf_compact_env_tests COMMAND mhp3rd_perf_overlay_tests compact)
    add_test(NAME mhp3rd_perf_compact_log_env_tests COMMAND mhp3rd_perf_overlay_tests compact+log)
    set_tests_properties(mhp3rd_perf_overlay_tests mhp3rd_perf_compact_env_tests mhp3rd_perf_compact_log_env_tests
        PROPERTIES TIMEOUT 15)
    set_tests_properties(mhp3rd_perf_compact_env_tests PROPERTIES ENVIRONMENT "MHP3RD_PERF=compact")
    set_tests_properties(mhp3rd_perf_compact_log_env_tests PROPERTIES ENVIRONMENT "MHP3RD_PERF=compact+log")
endif()

add_executable(mhp3rd_kernel_hle_tests tests/kernel_hle_tests.cpp)
target_compile_definitions(mhp3rd_kernel_hle_tests PRIVATE PSPRECOMP_TEST_NIDS_CSV="${PROJECT_SOURCE_DIR}/config/nids.csv")
target_link_libraries(mhp3rd_kernel_hle_tests PRIVATE mhp3rd_test_host)
set_target_properties(mhp3rd_kernel_hle_tests PROPERTIES RUNTIME_OUTPUT_DIRECTORY "${CMAKE_BINARY_DIR}/bin")
if(PSPRECOMP_BUILD_TESTS)
    add_test(NAME mhp3rd_kernel_hle_tests COMMAND mhp3rd_kernel_hle_tests)
    set_tests_properties(mhp3rd_kernel_hle_tests PROPERTIES TIMEOUT 60 ENVIRONMENT "MHP3RD_NO_RENDER=1;MHP3RD_TRACE_OSK=1")
endif()

add_executable(mhp3rd_media_tests
    tests/media_tests.cpp
    legacy/audio/atrac_decoder.cpp
    legacy/movie/avc_decoder.cpp
    legacy/movie/psmf_demuxer.cpp)
target_include_directories(mhp3rd_media_tests PRIVATE "${PROJECT_SOURCE_DIR}/legacy")
target_link_libraries(mhp3rd_media_tests PRIVATE psprecomp_core)
mhp3rd_use_ffmpeg(mhp3rd_media_tests)
set_target_properties(mhp3rd_media_tests PROPERTIES RUNTIME_OUTPUT_DIRECTORY "${CMAKE_BINARY_DIR}/bin")
if(PSPRECOMP_BUILD_TESTS)
    add_test(NAME mhp3rd_media_tests COMMAND mhp3rd_media_tests)
endif()

add_executable(mhp3rd_media_hle_tests tests/media_hle_tests.cpp)
target_compile_definitions(mhp3rd_media_hle_tests PRIVATE PSPRECOMP_TEST_NIDS_CSV="${PROJECT_SOURCE_DIR}/config/nids.csv")
target_link_libraries(mhp3rd_media_hle_tests PRIVATE mhp3rd_test_host)
set_target_properties(mhp3rd_media_hle_tests PROPERTIES RUNTIME_OUTPUT_DIRECTORY "${CMAKE_BINARY_DIR}/bin")
if(PSPRECOMP_BUILD_TESTS)
    add_test(NAME mhp3rd_media_hle_tests COMMAND mhp3rd_media_hle_tests)
    set_tests_properties(mhp3rd_media_hle_tests PROPERTIES TIMEOUT 60 ENVIRONMENT "MHP3RD_NO_RENDER=1;MHP3RD_NO_AUDIO=1")
endif()

# Real public-buffer renderer/UI contracts are opt-in: use software Vulkan and
# a bounded Xvfb display in CI, or an explicitly selected local GPU.
option(MHP3RD_RENDERER_TESTS "Run real SDL/Vulkan public-buffer renderer tests" OFF)
if(MHP3RD_RENDERER_TESTS)
    if(NOT MHP3RD_RENDERER)
        message(FATAL_ERROR "Renderer tests require MHP3RD_RENDERER=ON")
    endif()
    add_executable(mhp3rd_renderer_ui_tests tests/renderer_ui_tests.cpp
        ${MHP3RD_HOST_SOURCES} ${MHP3RD_RENDERER_SOURCES}
        $<TARGET_OBJECTS:mhp3rd_generated>)
    if(MHP3RD_DEBUG_MENU)
        target_sources(mhp3rd_renderer_ui_tests PRIVATE
            legacy/debug/debug_console.cpp legacy/debug/debug_tools.cpp
            legacy/debug/encounter.cpp legacy/debug/game_state.cpp legacy/debug/quest_start.cpp legacy/ui/debug_screen.cpp)
        target_compile_definitions(mhp3rd_renderer_ui_tests PRIVATE MHP3RD_DEBUG_MENU=1)
    endif()
    add_dependencies(mhp3rd_renderer_ui_tests mhp3rd_shaders mhp3rd_version)
    target_compile_definitions(mhp3rd_renderer_ui_tests PRIVATE MHP3RD_HAS_RENDERER=1 MHP3RD_HAS_SDL_AUDIO=1 MHP3RD_HAS_SDL=1
        PSPRECOMP_TEST_NIDS_CSV="${PROJECT_SOURCE_DIR}/config/nids.csv"
        MHP3RD_TEST_FONT="${PROJECT_SOURCE_DIR}/third_party/noto_sans_cjk_jp/NotoSansCJKjp-Regular.otf")
    target_include_directories(mhp3rd_renderer_ui_tests PRIVATE
        "${PROJECT_SOURCE_DIR}/legacy" "${PROJECT_SOURCE_DIR}/third_party"
        "${PROJECT_SOURCE_DIR}/third_party/imgui"
        "${CMAKE_CURRENT_BINARY_DIR}/generated_shaders"
        "${CMAKE_CURRENT_BINARY_DIR}/generated_version")
    target_link_libraries(mhp3rd_renderer_ui_tests PRIVATE psprecomp_core mhp3rd_native SDL3::SDL3 Vulkan::Vulkan Threads::Threads ${CMAKE_DL_LIBS})
    mhp3rd_use_ffmpeg(mhp3rd_renderer_ui_tests)
    if(WIN32)
        target_link_libraries(mhp3rd_renderer_ui_tests PRIVATE ws2_32 iphlpapi shell32)
    endif()
    set_target_properties(mhp3rd_renderer_ui_tests PROPERTIES RUNTIME_OUTPUT_DIRECTORY "${CMAKE_BINARY_DIR}/bin")
    if(PSPRECOMP_BUILD_TESTS)
        add_test(NAME mhp3rd_renderer_ui_tests COMMAND mhp3rd_renderer_ui_tests)
        set_tests_properties(mhp3rd_renderer_ui_tests PROPERTIES TIMEOUT 90)
        add_custom_target(mhp3rd_perf_renderer_tests DEPENDS mhp3rd_renderer_ui_tests)
        add_test(NAME mhp3rd_perf_renderer_tests COMMAND mhp3rd_renderer_ui_tests --perf-overlay)
        set_tests_properties(mhp3rd_perf_renderer_tests PROPERTIES TIMEOUT 45)
        add_custom_target(mhp3rd_qol_reset_override_tests DEPENDS mhp3rd_renderer_ui_tests)
        add_test(NAME mhp3rd_qol_reset_override_tests COMMAND mhp3rd_renderer_ui_tests --qol-overrides)
        set_tests_properties(mhp3rd_qol_reset_override_tests PROPERTIES TIMEOUT 45)
        add_custom_target(mhp3rd_input_script_tests DEPENDS mhp3rd_renderer_ui_tests)
        add_test(NAME mhp3rd_input_script_tests COMMAND mhp3rd_renderer_ui_tests --input-script)
        set_tests_properties(mhp3rd_input_script_tests PROPERTIES TIMEOUT 45)
        add_custom_target(mhp3rd_input_script_static_tests DEPENDS mhp3rd_renderer_ui_tests)
        add_test(NAME mhp3rd_input_script_static_tests COMMAND mhp3rd_renderer_ui_tests --input-script-static)
        set_tests_properties(mhp3rd_input_script_static_tests PROPERTIES TIMEOUT 45)
        add_custom_target(mhp3rd_ui_backend_lifecycle_tests DEPENDS mhp3rd_renderer_ui_tests)
        add_test(NAME mhp3rd_ui_backend_lifecycle_tests COMMAND mhp3rd_renderer_ui_tests --ui-lifecycle)
        set_tests_properties(mhp3rd_ui_backend_lifecycle_tests PROPERTIES TIMEOUT 45)
        add_custom_target(mhp3rd_renderer_texture_cache_tests DEPENDS mhp3rd_renderer_ui_tests)
        add_test(NAME mhp3rd_renderer_texture_cache_tests COMMAND mhp3rd_renderer_ui_tests --texture-cache)
        set_tests_properties(mhp3rd_renderer_texture_cache_tests PROPERTIES TIMEOUT 45
            ENVIRONMENT "MHP3RD_TEXTURE_CACHE_LIMIT=2")
        # Exercise the documented conservative path even when Auto keeps it off.
        add_custom_target(mhp3rd_renderer_ui_compat_tests DEPENDS mhp3rd_renderer_ui_tests)
        add_test(NAME mhp3rd_renderer_ui_compat_tests COMMAND mhp3rd_renderer_ui_tests)
        set_tests_properties(mhp3rd_renderer_ui_compat_tests PROPERTIES
            TIMEOUT 90
            ENVIRONMENT "MHP3RD_GPU_COMPAT=on")
        foreach(notice_case IN ITEMS on auto off auto_selftest auto_pipeline auto_play off_plain silent)
            set(notice_test "mhp3rd_gpu_compat_notice_${notice_case}")
            add_custom_target(${notice_test} DEPENDS mhp3rd_renderer_ui_tests)
            add_test(NAME ${notice_test} COMMAND mhp3rd_renderer_ui_tests --gpu-compat-notice)
            set_tests_properties(${notice_test} PROPERTIES TIMEOUT 45)
        endforeach()
        set_tests_properties(mhp3rd_gpu_compat_notice_on PROPERTIES ENVIRONMENT "MHP3RD_GPU_COMPAT=on")
        set_tests_properties(mhp3rd_gpu_compat_notice_auto PROPERTIES ENVIRONMENT "MHP3RD_GPU_COMPAT=auto")
        set_tests_properties(mhp3rd_gpu_compat_notice_off PROPERTIES ENVIRONMENT "MHP3RD_GPU_COMPAT=off")
        set_tests_properties(mhp3rd_gpu_compat_notice_auto_selftest PROPERTIES
            ENVIRONMENT "MHP3RD_GPU_COMPAT=auto;MHP3RD_GPU_SELFTEST=fail")
        set_tests_properties(mhp3rd_gpu_compat_notice_auto_pipeline PROPERTIES
            ENVIRONMENT "MHP3RD_GPU_COMPAT=auto;MHP3RD_GPU_FAIL_PIPELINES=1")
        set_tests_properties(mhp3rd_gpu_compat_notice_auto_play PROPERTIES
            ENVIRONMENT "MHP3RD_GPU_COMPAT=auto;MHP3RD_GPU_FAIL_PIPELINES=play")
        set_tests_properties(mhp3rd_gpu_compat_notice_off_plain PROPERTIES
            ENVIRONMENT "MHP3RD_GPU_COMPAT=off;MHP3RD_GPU_SELFTEST=fail")
        set_tests_properties(mhp3rd_gpu_compat_notice_silent PROPERTIES
            ENVIRONMENT "MHP3RD_GPU_COMPAT=on;MHP3RD_NO_GPU_COMPAT_NOTICE=1")
        # Keep the narrow alpha rollback equivalent on public primitive buffers.
        add_custom_target(mhp3rd_renderer_trivial_alpha_legacy_tests DEPENDS mhp3rd_renderer_ui_tests)
        add_test(NAME mhp3rd_renderer_trivial_alpha_legacy_tests
            COMMAND mhp3rd_renderer_ui_tests --primitives)
        set_tests_properties(mhp3rd_renderer_trivial_alpha_legacy_tests PROPERTIES
            TIMEOUT 90 ENVIRONMENT "MHP3RD_NO_TRIVIAL_ALPHA_VARIANTS=1")
        # Compatibility keeps specialization constants disabled. Exercise its
        # alpha-free shader, exact rollback and rejected-pipeline fallback on
        # the same independent alpha/depth/texture pixel contracts.
        foreach(plain_case IN ITEMS normal legacy refused miscompiled)
            set(plain_test "mhp3rd_renderer_plain_alpha_${plain_case}_tests")
            add_custom_target(${plain_test} DEPENDS mhp3rd_renderer_ui_tests)
            add_test(NAME ${plain_test} COMMAND mhp3rd_renderer_ui_tests --primitives)
            set_tests_properties(${plain_test} PROPERTIES TIMEOUT 45 ENVIRONMENT "MHP3RD_GPU_COMPAT=on")
        endforeach()
        set_tests_properties(mhp3rd_renderer_plain_alpha_legacy_tests PROPERTIES
            ENVIRONMENT "MHP3RD_GPU_COMPAT=on;MHP3RD_NO_PLAIN_ALPHA_VARIANTS=1")
        set_tests_properties(mhp3rd_renderer_plain_alpha_refused_tests PROPERTIES
            ENVIRONMENT "MHP3RD_GPU_COMPAT=on;MHP3RD_GPU_FAIL_PIPELINES=plain-alpha-free"
            PASS_REGULAR_EXPRESSION "alpha-free plain pipeline refused.*using the original plain shader"
            FAIL_REGULAR_EXPRESSION "FAIL:")
        # A wrong self-test picture from the optional shader keeps the original
        # plain shader for every pipeline instead of reporting a GPU problem.
        set_tests_properties(mhp3rd_renderer_plain_alpha_miscompiled_tests PROPERTIES
            ENVIRONMENT "MHP3RD_GPU_COMPAT=on;MHP3RD_GPU_SELFTEST=fail-alpha-free"
            PASS_REGULAR_EXPRESSION "alpha-free plain shader drew the test wrong.*retrying with the original plain shader"
            FAIL_REGULAR_EXPRESSION "FAIL:;\\[gpu-selftest\\] FAILED;alpha-free plain pipeline refused")
        # Documented rollback paths must preserve the same independent pixel contracts.
        add_custom_target(mhp3rd_renderer_ui_legacy_tests DEPENDS mhp3rd_renderer_ui_tests)
        add_test(NAME mhp3rd_renderer_ui_legacy_tests COMMAND mhp3rd_renderer_ui_tests)
        set_tests_properties(mhp3rd_renderer_ui_legacy_tests PROPERTIES
            TIMEOUT 90
            ENVIRONMENT "MHP3RD_PAD_FOLLOW=0;MHP3RD_NO_DIRECT_VERTICES=1;MHP3RD_NO_LOOKUP_CACHE=1;MHP3RD_NO_BUFFER_REUSE=1;MHP3RD_NO_DRAW_MERGE=1;MHP3RD_NO_FAST_STORE=1;MHP3RD_NO_ALPHA_VARIANTS=1;MHP3RD_NO_OPAQUE_DRAWS=1;MHP3RD_NO_CLEAR_LOAD=1;MHP3RD_SYNC_UPLOADS=1;MHP3RD_SYNC_TEXTURE_DECODE=1")
        add_custom_target(mhp3rd_renderer_ui_opaque_legacy_tests DEPENDS mhp3rd_renderer_ui_tests)
        add_test(NAME mhp3rd_renderer_ui_opaque_legacy_tests COMMAND mhp3rd_renderer_ui_tests)
        set_tests_properties(mhp3rd_renderer_ui_opaque_legacy_tests PROPERTIES
            TIMEOUT 90
            ENVIRONMENT "MHP3RD_NO_OPAQUE_DRAWS=1")
        # The same public buffers also check shader decode and direct index expansion
        # against independently specified host vertices in the diagnostic paths.
        add_custom_target(mhp3rd_renderer_ui_checked_tests DEPENDS mhp3rd_renderer_ui_tests)
        add_test(NAME mhp3rd_renderer_ui_checked_tests COMMAND mhp3rd_renderer_ui_tests)
        set_tests_properties(mhp3rd_renderer_ui_checked_tests PROPERTIES
            TIMEOUT 90
            ENVIRONMENT "MHP3RD_CHECK_DIRECT_VERTICES=1;MHP3RD_CHECK_GPU_DECODE=1;MHP3RD_CHECK_REPLAY=1;MHP3RD_TRACE_FB_TEXTURES=1;MHP3RD_TRACE_3D=1"
            PASS_REGULAR_EXPRESSION "replay check at frame.*: 0 of"
            FAIL_REGULAR_EXPRESSION "FAIL:;\\[gpu-decode-check\\].*differs;\\[direct-check\\] draw.*differ;replay check at frame.*: [1-9][0-9]* of")
    endif()
endif()

# Build the executables registered with CTest without building the game or
# overlays.
if(PSPRECOMP_BUILD_TESTS)
    get_property(_psprecomp_test_targets DIRECTORY PROPERTY TESTS)
    add_custom_target(psprecomp_test_binaries DEPENDS ${_psprecomp_test_targets})
endif()
