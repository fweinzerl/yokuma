# yokuma's build, run and test commands; CMake and Ninja do the building.
.DEFAULT_GOAL := help

BUILD_DIR ?= out/mhp3rd
JOBS ?= 2
GAME_DIR ?= profiles/mhp3rd/game
CMAKE_ARGS ?=
BIN := $(BUILD_DIR)/bin/yokuma
# The four renderer UI variants repeat the default one and take most of the test time.
UI_VARIANTS := renderer_ui_(compat|legacy|opaque_legacy|checked)

.PHONY: help configure game generate yokuma overlays run smoke record replay trace bench test-quick test

help:
	@printf '%s\n' \
	  'make configure CMAKE_ARGS="..."  Configure BUILD_DIR (out/mhp3rd)' \
	  'make game ISO=x.iso ELF=x.elf    Prepare profiles/mhp3rd/game from your copy' \
	  'make generate                    Recompile EBOOT.ELF to C++ and reconfigure' \
	  'make yokuma                      Build the program' \
	  'make overlays                    Recompile the 355 code overlays (resumable)' \
	  'make run                         Play, with GAME_DIR as the game directory' \
	  'make smoke                       40 s headless boot check' \
	  'make record SCENARIO=dir         Play and record a scenario until the window closes' \
	  'make replay SCENARIO=dir         Replay a scenario headless and check it' \
	  'make trace CUT=name              Build a cut recompiled for recording (bin/cuts)' \
  'make bench CUT=name RECORDING=dir Run the native code of a cut against a recording' \
	  'make test-quick                  Tests without the renderer UI variants' \
	  'make test                        All tests and the smoke check' \
	  'Overrides: BUILD_DIR JOBS GAME_DIR CMAKE_ARGS SCENARIO CUT RECORDING'

configure:
	cmake -S . -B $(BUILD_DIR) -G Ninja -DCMAKE_BUILD_TYPE=Release -DPSPRECOMP_PROFILE=mhp3rd -DMHP3RD_RENDERER_TESTS=ON $(CMAKE_ARGS)

game:
	profiles/mhp3rd/scripts/prepare_game.sh "$(ISO)" "$(ELF)"

generate:
	profiles/mhp3rd/scripts/generate.sh $(BUILD_DIR)
	cmake $(BUILD_DIR)

yokuma:
	cmake --build $(BUILD_DIR) --target yokuma -j $(JOBS)

overlays:
	profiles/mhp3rd/scripts/build_overlays.sh $(BUILD_DIR) $(JOBS)

run:
	$(BIN) $(GAME_DIR)

smoke:
	-MHP3RD_NO_RENDER=1 MHP3RD_NO_AUDIO=1 timeout 40 $(BIN) $(GAME_DIR) > $(BUILD_DIR)/smoke.log 2>&1
	@grep -q 'installed demo_task' $(BUILD_DIR)/smoke.log || { tail -20 $(BUILD_DIR)/smoke.log; echo 'ERROR: smoke: demo_task overlay not installed, see $(BUILD_DIR)/smoke.log' >&2; exit 1; }
	@echo 'smoke: booted to demo_task'

record replay:
	BIN=$(BIN) GAME_DIR=$(GAME_DIR) python3 profiles/mhp3rd/scripts/scenario.py $@ "$(SCENARIO)"

trace:
	python3 profiles/mhp3rd/scripts/trace_cut.py profiles/mhp3rd/cuts/$(CUT).json $(BUILD_DIR)
	cmake $(BUILD_DIR)
	cmake --build $(BUILD_DIR) --target cut_$(CUT) -j $(JOBS)

bench:
	cargo build --release --manifest-path profiles/mhp3rd/native/Cargo.toml --target-dir $(BUILD_DIR)/native
	$(BUILD_DIR)/native/release/bench profiles/mhp3rd/cuts/$(CUT).json "$(RECORDING)"

test test-quick: export MHP3RD_NO_FOCUS=1

test-quick:
	cmake --build $(BUILD_DIR) --target psprecomp_test_binaries -j $(JOBS)
	timeout 900 ctest --test-dir $(BUILD_DIR) -j $(JOBS) --timeout 300 --output-on-failure -E "$(UI_VARIANTS)"
	python3 profiles/mhp3rd/tests/tool_security_tests.py

test: smoke
	cmake --build $(BUILD_DIR) --target psprecomp_test_binaries -j $(JOBS)
	timeout 1800 ctest --test-dir $(BUILD_DIR) -j $(JOBS) --timeout 300 --output-on-failure
	python3 profiles/mhp3rd/tests/tool_security_tests.py
