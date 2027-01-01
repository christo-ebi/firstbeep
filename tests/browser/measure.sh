#!/usr/bin/env bash
# Builds the release app and measures it.
#
#   ./measure.sh         speed and memory, 6 times slower (measure.js)
#   ./measure.sh 1       the same at full speed
#   ./measure.sh soak    memory while changing pages 500 times (soak.js)
set -euo pipefail
cd "$(dirname "$0")"

cache="${FIRSTBEEP_CACHE:-$HOME/.cache/firstbeep-build}"
export FIRSTBEEP_DIST="$cache/release-dist"
export CARGO_TARGET_DIR="$cache/target"

(cd ../../crates/ui && trunk build --release --dist "$FIRSTBEEP_DIST" >/dev/null)
ls -l "$FIRSTBEEP_DIST"/*.wasm | awk '{printf "Download: %.2f MB\n", $5 / 1e6}'
node serve.js 8093 &
trap 'kill $!' EXIT
sleep 1
if [ "${1:-6}" = soak ]; then
  node soak.js http://127.0.0.1:8093
else
  node measure.js "${1:-6}" http://127.0.0.1:8093
fi
