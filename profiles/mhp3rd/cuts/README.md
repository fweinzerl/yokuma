# Cuts

A cut is a part of the original code (`A`) that is replaced together with the parts of yokuma it talks to (`B`). Its description names only addresses and sizes; it drives the recorder and the test bench. A cut's description goes once its native code replaces it.

| Field | Meaning |
| --- | --- |
| `name` | Name of the cut; recordings and the replacement carry it |
| `code` | Address ranges `[start, end)` of `A`'s code in EBOOT. Every call into them from outside must be an entry |
| `data` | Address ranges `[start, end)` of data only `A` uses; any other access is recorded |
| `entries` | Entry addresses of `A`. Per entry, the argument registers that point at memory, with the bytes to record at entry and at return |
| `returns` | Entries that return a value in `v0` (`v0` in `funcs.json` of the analysis); the native code must set it for these and only these |
| `calls` | Per call target outside the cut, the argument registers that point at memory, with the bytes to record at the call |
| `helpers` | Call targets outside the cut without state of their own (copying, arithmetic): the native code may leave them out and must not call them, since the test bench cannot run them |
| `imports` | Firmware functions the cut calls that belong to its interface; the native code calls them through their stub address. Every other firmware call of the cut is between `A` and `B` |
| `ignored_writes` | Address ranges `[start, end)` outside the cut's data whose value the original writes but nobody reads afterwards, such as the handle of a lock it holds only inside the cut; the test bench does not ask the native code for these writes |
| `reads` | Per firmware function of `B`, the argument register of a pointer and the one of its size: guest memory `B` reads for `A`, such as samples. The recorder writes it whenever its content changes |
| `outputs` | yokuma's measuring points where `A`+`B` hand results on to the rest of yokuma |
| `constants` | Address ranges `[start, end)` of read-only game data the native code reads; the recorder writes them into the recording once |
| `similar` | Per call target, pointer registers whose memory is 256 frames of 16-bit stereo audio: the test bench compares it by loudness per channel and octave band in dB, with the greatest difference in whole dB it accepts for each (`loudness_db`; `band_db` below 2.7 kHz, `treble_db` above) and the blocks of offset it allows (`lag`) |

Addresses are hexadecimal strings without `0x`.

`make trace CUT=name` recompiles the cut's code on its own into `bin/cuts/name.so`, with every memory access reported; the recorder needs it and refuses one built from other code ranges.

The native code of a cut lives in `profiles/mhp3rd/native/src/NAME.rs` and lists the cut's entries; the game runs it at every entry `entries` (`native/src/lib.rs`) lists: dispatch pauses there and the loop in `native/src/start.rs` runs the native code on a fiber of its own (`native/src/seam.rs`). It reaches the game only through the seam (`native/src/seam.rs`). `profiles/mhp3rd/native/replaced.json` lists the code ranges of the cuts the native code replaces; `scripts/generate.sh` leaves them out of the generated code unless given `--no-native-replacements`.

`make bench CUT=name RECORDING=dir` runs the native code without the game against a recording (`native/src/bin/bench`) and stops at the first difference on the cut's interface: calls into the original code with their arguments and the memory recorded for them, firmware calls of `imports`, `v0` of the entries in `returns` and the pointer arguments of entries, writes outside the cut's data, and the values code outside the cut reads from its data. It answers calls with the recorded results and memory reads outside the cut's data with the values the original read. The cut's data starts at zero, as it lies in `.bss`.

Native code that only keeps the test bench bit for bit, where the cut's own model would compute otherwise, carries a comment `// compat: <why>. Drop when <condition>: <how>.` Once the bench is no longer needed, `grep -rn 'compat:' native/src` lists everything to undo.
