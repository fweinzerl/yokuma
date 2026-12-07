# AGENTS.md

yokuma replaces the recompiled code of MHP3rd step by step with its own native
implementation; see README.md. `make help` lists the build, run and test commands.

- New native code is Rust (`profiles/mhp3rd/native`). Rust owns the start and
  calls the C++ host through narrow steps, which go as Rust replaces them.
- English in everything committed: code, comments, docs, commit messages.
- No game data, original code or code generated from it in Git: disc image,
  EBOOT.ELF, DATA.BIN contents, `profiles/mhp3rd/generated/`, overlays.
- Write it yourself; never copy code from projects with an incompatible license.
- Generated code and overlays come from outside the checkout: copy `generated/`
  with plain `cp -R`, point `MHP3RD_OVERLAY_DIR` at built overlays and
  `GAME_DIR`/`MHP3RD_GAME_DIR` at a game directory.
- Keep build parallelism low (`make … JOBS=N`, default 2): each generated unit
  needs gigabytes of memory.
- Bound every run with `timeout`; never leave the game running.
- `make test-quick` while working, `make test` before the last commit of a block.
- Trace, don't recall: PSP layouts and HLE semantics from memory have been wrong.
  Use or add a `MHP3RD_TRACE_*` switch (docs/DIAGNOSTICS.md).
