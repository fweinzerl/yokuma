#!/usr/bin/env python3
"""Recompile a cut's code for recording: every memory access also reports to the recorder.

trace_cut.py CUT BUILD_DIR   writes profiles/mhp3rd/generated/cuts/NAME/, which CMake builds into bin/cuts/NAME.so

Each code range goes through psp_recomp on its own, so the result holds only the cut's code. The recorder loads the
library and registers it over the cut's addresses; calls between ranges and out of the cut then pass dispatch.
"""
import json
import os
import re
import shutil
import struct
import subprocess
import sys
import tempfile

PROFILE = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))
ACCESS = re.compile(r"(?:aot_mem|rt\.memory\(\))\.(aot_(?:load|store)(?:8|16|32|_word_left|_word_right))\(")


def die(message):
    print(f"ERROR: trace_cut: {message}", file=sys.stderr)
    sys.exit(1)


def code_bytes(elf, start, end):
    phoff, phentsize, phnum = struct.unpack_from("<I", elf, 28)[0], *struct.unpack_from("<HH", elf, 42)
    for i in range(phnum):
        kind, offset, vaddr, _, filesz = struct.unpack_from("<5I", elf, phoff + i * phentsize)
        if kind == 1 and vaddr <= start and end <= vaddr + filesz:
            return elf[offset + start - vaddr:offset + end - vaddr]
    die(f"{start:08x}-{end:08x} lies in no loaded segment")


# Hands every access the address of its instruction and the context, and the units the recording view.
def rewrite(text):
    out, pc = [], None
    for line in text.splitlines(keepends=True):
        label = re.match(r"L_([0-9A-F]{8}):", line)
        if label:
            pc = label.group(1)
        if re.search(r"rt\.memory\(\)\.(?!aot_fast_view\(\)|memory_barrier|aot_(?:load|store)_word_)", line):
            die(f"unknown memory access: {line.strip()}")
        if ACCESS.search(line):
            if pc is None:
                die(f"memory access before the first instruction label: {line.strip()}")
            line = ACCESS.sub(lambda m: f"aot_mem.{m.group(1)}(0x{pc}u, ctx, ", line)
        line = line.replace("auto aot_mem = rt.memory().aot_fast_view();",
                            "mhp3rd::record::TracedMemory aot_mem(rt.memory());")
        line = line.replace("GuestMemory::AotFastView &", "mhp3rd::record::TracedMemory &")
        line = line.replace("invoke_chained_call(ctx, &aot_mem)", "invoke_chained_call(ctx, nullptr)")
        # names outside "recomp_unit_" keep the dispatcher off the original units holding these addresses
        line = line.replace('"recomp_unit_', '"traced_')
        out.append(line)
    return '#include "record/traced_memory.hpp"\n' + "".join(out)


def main():
    if len(sys.argv) != 3:
        die("usage: trace_cut.py CUT BUILD_DIR")
    cut = json.load(open(sys.argv[1]))
    recomp = os.path.join(sys.argv[2], "psp_recomp")
    elf = open(f"{PROFILE}/game/EBOOT.ELF", "rb").read()
    target = f"{PROFILE}/generated/cuts/{cut['name']}"
    if os.path.exists(target):
        shutil.rmtree(target)
    os.makedirs(target)
    prefixes = []
    with tempfile.TemporaryDirectory(prefix="trace_cut-") as tmp:
        for i, (start, end) in enumerate(cut["code"]):
            start, end, prefix = int(start, 16), int(end, 16), f"{cut['name']}_{i}"
            open(f"{tmp}/{i}.bin", "wb").write(code_bytes(elf, start, end))
            subprocess.run([sys.executable, f"{PROFILE}/tools/wrap_overlay.py", f"{tmp}/{i}.bin", hex(start),
                            f"{tmp}/{i}.elf"], check=True, stdout=subprocess.DEVNULL)
            subprocess.run([recomp, f"{tmp}/{i}.elf", "--auto", f"{tmp}/{i}", hex(start), "--prefix", prefix],
                           check=True, stdout=subprocess.DEVNULL)
            for name in os.listdir(f"{tmp}/{i}"):
                text = open(f"{tmp}/{i}/{name}").read()
                if name.startswith("generated_unit_"):
                    open(f"{target}/{prefix}_{name}", "w").write(rewrite(text))
                elif name.endswith((".cpp", ".hpp")):
                    open(f"{target}/{name}", "w").write(text.replace("GuestMemory::AotFastView &",
                                                                     "mhp3rd::record::TracedMemory &"))
            prefixes.append(prefix)
    ranges = ",".join(f"{s}-{e}" for s, e in cut["code"])
    with open(f"{target}/module.cpp", "w") as module:
        module.write('#include "record/traced_memory.hpp"\n\nnamespace psprecomp {\n')
        module.writelines(f"void register_{p}_functions(Runtime &runtime);\n" for p in prefixes)
        module.write("}\n\n")
        module.write(f'MHP3RD_TRACED_EXPORT const char *mhp3rd_traced_code() {{ return "{ranges}"; }}\n\n')
        module.write("MHP3RD_TRACED_EXPORT void mhp3rd_register_traced(psprecomp::Runtime &runtime) {\n")
        module.writelines(f"    psprecomp::register_{p}_functions(runtime);\n" for p in prefixes)
        module.write("}\n")
    print(f"trace_cut: {cut['name']}: {len(prefixes)} ranges into {target}")


main()
