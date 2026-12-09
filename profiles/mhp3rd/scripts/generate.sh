#!/usr/bin/env bash
# Analyze the decrypted executable and regenerate the AOT corpus.
#
#   generate.sh [--no-native-replacements] [build_dir]
#
# Requires a framework build (psp_analyze/psp_recomp) in build_dir, default
# out/mhp3rd. Output: profiles/mhp3rd/analysis and profiles/mhp3rd/generated.
# The code native/replaced.json lists is left out, as the native code replaces
# it; --no-native-replacements keeps it. Every call from outside a cut
# described in cuts/ into one of its entries goes through the dispatcher.
set -euo pipefail

profile_dir="$(cd "$(dirname "$0")/.." && pwd)"
repo_dir="$(cd "$profile_dir/../.." && pwd)"
replaced=()
if [[ "${1:-}" == --no-native-replacements ]]; then
    shift
else
    mapfile -t replaced < <(python3 -c 'import json, sys
for ranges in json.load(open(sys.argv[1])).values():
    for start, end in ranges: print(f"--replaced\n{start}-{end}")' "$profile_dir/native/replaced.json")
fi
# Calls from outside a described cut into its entries go through the dispatcher, where the cut recorder sees them.
mapfile -t dispatched < <(python3 -c 'import json, sys
for path in sys.argv[1:]:
    cut = json.load(open(path))
    code = ",".join(f"{start}-{end}" for start, end in cut["code"])
    for entry in cut["entries"]: print(f"--dispatched-call\n{entry}:{code}")' "$profile_dir"/cuts/*.json)
build_dir="${1:-$repo_dir/out/mhp3rd}"
elf="$profile_dir/game/EBOOT.ELF"

if [[ ! -f "$elf" ]]; then
    echo "missing $elf; run scripts/prepare_game.sh first" >&2
    exit 1
fi

cmake --build "$build_dir" --target psp_analyze psp_recomp
mkdir -p "$profile_dir/analysis"
"$build_dir/psp_analyze" "$elf" "$profile_dir/analysis/report.json"
# Regenerate in place: psp_recomp rewrites only units whose text changed and
# removes units that no longer exist, so unchanged units keep their timestamps
# and are not recompiled.
"$build_dir/psp_recomp" "$elf" --auto "$profile_dir/generated" "${replaced[@]}" \
    "${dispatched[@]}"
