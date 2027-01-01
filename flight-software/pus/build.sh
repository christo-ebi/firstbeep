#!/usr/bin/env bash
# Builds the PUS apps, which run inside cFS and F´ alike.
set -euo pipefail
cd "$(dirname "$0")"
build=${FIRSTBEEP_BUILD:-$PWD/../build}/pus
../fetch.sh pus
mkdir -p "$build"
cmake -S . -B "$build" -DCMAKE_BUILD_TYPE=Release > /dev/null
make -C "$build" -j"$(nproc)" > "$build/make.log" 2>&1 ||
  { grep -A8 -E "error:|\*\*\* " "$build/make.log" | head -40; exit 1; }
