#!/bin/bash
# Rebuilds the tcl-iostore development and test environment from scratch (ENVIRONMENT.md).
# Run as root on Ubuntu 24.04. Idempotent: steps that are already done are skipped.
#
# Before running: put the project files into $ARCHIVES (default /home/claude/archives):
#   IOStore_UEVanilla_test_containers_v3.7z, IOStore_UEVanilla58_test_containers_COMPRESSED.7z,
#   IOStore_GameSpecific_test_containers_v1.7z, IOStore_GameSpecific_test_containers_UE50_v2.7z,
#   IOStore_UEVanilla58_test_containers_SHADERBYTECODE_v2.7z, 5.8_samples_full_same_asset.7z,
#   oo2core_9_win64.dll, liboo2corelinux64.so.9, tcmd115801x64_portable.7z
#
# Steps: system packages, WineHQ 11.0, Rust Windows target, fork checkout + local cargo patch,
#        samples, Oodle, repak + retoc CLIs, N2 legacy reference, Wine prefix with TC + plugin.
# Usage: setup.sh [step...]   steps: apt wine rust repos samples tools legacyref tc  (default: all)
set -euo pipefail
H=${HOME_DIR:-/home/claude}
ARCHIVES=${ARCHIVES:-$H/archives}
REPO=$(cd "$(dirname "$0")/../.." && pwd)
FORK=$H/retoc
T=$H/testdata
WINE_VERSION=11.0.0.0~noble-1
export DEBIAN_FRONTEND=noninteractive
say() { printf '\n== %s\n' "$*"; }
steps=${*:-apt wine rust repos samples tools legacyref tc}

for step in $steps; do case $step in
apt)
  say "system packages"
  apt-get update -qq
  apt-get install -y -qq build-essential pkg-config mingw-w64 p7zip-full unzip xvfb openbox xdotool \
    imagemagick python3-pil curl git >/dev/null ;;
wine)
  say "WineHQ $WINE_VERSION (same as the earlier test runs; Ubuntu's own Wine 9 has the TMPDIR crash)"
  if ! /opt/wine-stable/bin/wine --version 2>/dev/null | grep -q '^wine-11.0'; then
    dpkg --add-architecture i386
    mkdir -pm755 /etc/apt/keyrings
    curl -sS -o /etc/apt/keyrings/winehq-archive.key https://dl.winehq.org/wine-builds/winehq.key
    curl -sS -o /etc/apt/sources.list.d/winehq-noble.sources https://dl.winehq.org/wine-builds/ubuntu/dists/noble/winehq-noble.sources
    apt-get update -qq
    apt-get install -y -qq --install-recommends winehq-stable=$WINE_VERSION wine-stable=$WINE_VERSION \
      wine-stable-amd64=$WINE_VERSION wine-stable-i386=$WINE_VERSION >/dev/null
  fi
  /opt/wine-stable/bin/wine --version ;;
rust)
  say "Rust targets"
  command -v cargo >/dev/null || { curl -sSf https://sh.rustup.rs | sh -s -- -y --profile minimal; . "$HOME/.cargo/env"; }
  rustup target add x86_64-pc-windows-gnu ;;
repos)
  say "fork checkout (branch tcl-iostore) + local cargo patch"
  [ -d "$FORK/.git" ] || git clone -q https://github.com/Civ01/retoc.git "$FORK"
  (cd "$FORK" && git fetch -q && git checkout -q tcl-iostore && git pull -q --ff-only)
  mkdir -p "$H/.cargo"
  cat > "$H/.cargo/config.toml" <<EOF
# Local development: build the plugin against the fork checkout next to it.
# Rewrites Cargo.lock on every build: \`git checkout Cargo.lock\` before committing.
[patch."https://github.com/Civ01/retoc"]
iostore = { path = "$FORK/iostore" }
retoc = { path = "$FORK/retoc" }
EOF
  [ -d "$H/src/repak/.git" ] || git clone -q -b oodle-search-paths https://github.com/Civ01/repak.git "$H/src/repak"
  [ -d "$H/src/tcl-uepak/.git" ] || git clone -q https://github.com/Civ01/tcl-uepak.git "$H/src/tcl-uepak" || true ;;
samples)
  say "samples → $T, $H/samples (IOSTORE_SAMPLES), Oodle → $H/deps"
  for f in IOStore_UEVanilla_test_containers_v3.7z IOStore_UEVanilla58_test_containers_COMPRESSED.7z \
           IOStore_GameSpecific_test_containers_v1.7z IOStore_GameSpecific_test_containers_UE50_v2.7z \
           IOStore_UEVanilla58_test_containers_SHADERBYTECODE_v2.7z 5.8_samples_full_same_asset.7z \
           oo2core_9_win64.dll liboo2corelinux64.so.9 tcmd115801x64_portable.7z; do
    [ -f "$ARCHIVES/$f" ] || { echo "missing $ARCHIVES/$f (project file)"; exit 1; }
  done
  rm -rf "$T"; mkdir -p "$T"/{vanilla,c58,g1r,ue50,shaders,same58}
  x() { 7z x -y -bd -o"$T/$1" "$ARCHIVES/$2" >/dev/null; }
  x vanilla IOStore_UEVanilla_test_containers_v3.7z
  x c58 IOStore_UEVanilla58_test_containers_COMPRESSED.7z
  x g1r IOStore_GameSpecific_test_containers_v1.7z
  x ue50 IOStore_GameSpecific_test_containers_UE50_v2.7z
  x shaders IOStore_UEVanilla58_test_containers_SHADERBYTECODE_v2.7z
  x same58 5.8_samples_full_same_asset.7z
  # shader-only sets break the read tests: not in IOSTORE_SAMPLES
  rm -rf "$H/samples"; mkdir "$H/samples"
  for d in vanilla c58 g1r ue50 same58; do ln -s "$T/$d" "$H/samples/$d"; done
  mkdir -p "$H/deps"; cp "$ARCHIVES/oo2core_9_win64.dll" "$ARCHIVES/liboo2corelinux64.so.9" "$H/deps/"
  echo "games (global.utoc): $(find -L "$H/samples" -name global.utoc | wc -l)" ;;
tools)
  say "repak CLI, retoc CLI, wkeys.exe"
  (cd "$H/src/repak" && cargo build -q --release -p repak_cli)
  (cd "$FORK" && cargo build -q --release -p retoc_cli && cp "$H/deps/liboo2corelinux64.so.9" target/release/)
  (cd "$REPO/tools/tc-wine/wkeys" && cargo build -q --release --target x86_64-pc-windows-gnu) ;;
legacyref)
  say "N2 engine legacy reference → $H/legacyref (IOSTORE_LEGACY_REF)"
  "$REPO/tools/env/make_legacyref.sh" "$T" "$H/src/repak/target/release/repak" "$H/legacyref" ;;
tc)
  say "plugin DLL + Wine prefix with Total Commander"
  (cd "$REPO" && cargo build -q --release --target x86_64-pc-windows-gnu && git checkout -q Cargo.lock)
  TC_ARCHIVE="$ARCHIVES/tcmd115801x64_portable.7z" "$REPO/tools/tc-wine/t" init ;;
*) echo "unknown step $step"; exit 1 ;;
esac; done
say "done"
