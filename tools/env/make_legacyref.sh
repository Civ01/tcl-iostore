#!/bin/bash
# Builds the engine legacy-reference set for the N2 test (IOSTORE_LEGACY_REF):
#   <out>/moadra58/{game,legacy}  - 5.8 IoStore zlib cook of the SML + DebugInfo mods / their .pak cook
#   <out>/shader58/{game,legacy}  - SHADERBYTECODE sample: IoStore pakchunk0 / its .pak cook (M_dummy, T_dummy)
# The .pak entries are labelled Zlib but hold gzip streams; repak leaves them compressed, so they
# are decompressed here (gzip members, zlib wbits=31).
# Usage: make_legacyref.sh <testdata dir> <repak binary> <out dir>
set -euo pipefail
T=$1; REPAK=$2; OUT=$3
C58=$T/c58/vanilla_ue_compressed/unencrypted/packed_as_versioned/5.8/zlib
SH=$T/shaders/shader
rm -rf "$OUT"; mkdir -p "$OUT"/{moadra58,shader58}/{game,legacy}
work=$(mktemp -d); trap 'rm -rf "$work"' EXIT
for p in 0 2 11; do "$REPAK" unpack -q -o "$work/p$p" "$SH/pak/pakchunk$p-Windows.pak"; done
python3 - "$work" <<'PY'
import os, sys, zlib
n = 0
for root, _, files in os.walk(sys.argv[1]):
    for f in files:
        p = os.path.join(root, f); b = open(p, 'rb').read()
        if b[:2] != b'\x1f\x8b':
            continue
        out = b''; d = b
        while d[:2] == b'\x1f\x8b':
            o = zlib.decompressobj(31); out += o.decompress(d); d = o.unused_data
        open(p, 'wb').write(out); n += 1
print(f"gzip entries decompressed: {n}")
PY
cp "$C58"/global.u* "$C58"/pakchunk2-Windows.* "$C58"/pakchunk11-Windows.* "$OUT/moadra58/game/"
cp "$SH"/iostore/global.u* "$SH"/iostore/pakchunk0-Windows.* "$OUT/shader58/game/"
copy_pkgs() { (cd "$1" && find . \( -name '*.uasset' -o -name '*.uexp' -o -name '*.umap' \) -exec cp --parents {} "$2/" \;); }
copy_pkgs "$work/p2" "$OUT/moadra58/legacy"; copy_pkgs "$work/p11" "$OUT/moadra58/legacy"; copy_pkgs "$work/p0" "$OUT/shader58/legacy"
echo "packages: $(find "$OUT" -name '*.uasset' -o -name '*.umap' | wc -l)"
