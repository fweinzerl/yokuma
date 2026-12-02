# Cuts

A cut is a part of the original code (`A`) that is replaced together with the parts of yokuma it talks to (`B`). Its description names only addresses and sizes; it drives the recorder, the native replacement's bindings and, once replaced, which functions are no longer recompiled.

| Field | Meaning |
| --- | --- |
| `name` | Name of the cut; recordings and the replacement carry it |
| `code` | Address ranges `[start, end)` of `A`'s code in EBOOT. Every call into them from outside must be an entry |
| `data` | Address ranges `[start, end)` of data only `A` uses; any other access is recorded |
| `entries` | Entry addresses of `A`. Per entry, the argument registers that point at memory, with the bytes to record at entry and at return |
| `outputs` | yokuma's measuring points where `A`+`B` hand results on to the rest of yokuma |

Addresses are hexadecimal strings without `0x`.

`make trace CUT=name` recompiles the cut's code on its own into `bin/cuts/name.so`, with every memory access reported; the recorder needs it and refuses one built from other code ranges.

The native code of a cut lives in `profiles/mhp3rd/native/src/NAME.rs` and lists the cut's entries; `MHP3RD_NATIVE_CUT=FILE` runs it, and refuses it when the entries differ from the description. It reaches the game only through the seam (`native/src/seam.rs`).
