#!/usr/bin/env bash
# Builds the app and checks it in a browser.
#
#   ./run.sh                 everything
#   ./run.sh charts          only specs/charts.spec.js
#   ./run.sh -g "damaged"    only tests whose name matches
#
# Build files go to ~/.cache/firstbeep-build. They are too large for /tmp,
# which is often held in memory.
set -euo pipefail
cd "$(dirname "$0")"

cache="${FIRSTBEEP_CACHE:-$HOME/.cache/firstbeep-build}"
export FIRSTBEEP_DIST="$cache/checked-dist"
export CARGO_TARGET_DIR="$cache/target"

[ -d node_modules ] || npm ci --no-audit --no-fund
(cd ../../crates/ui && trunk build --cargo-profile checked --dist "$FIRSTBEEP_DIST")
# The programs that specs/server.spec.js and specs/recordings.spec.js run.
export FIRSTBEEP_PROGRAMS="$CARGO_TARGET_DIR/checked"
(cd ../.. && cargo build --quiet --profile checked -p firstbeep-recorder -p firstbeep-script -p firstbeep-server -p firstbeep-sim -p firstbeep-tool)
# The demo is the app with a pretend server next to it. Most checks use it.
export FIRSTBEEP_DEMO="$cache/checked-demo"
DEMO_PROFILE=checked DEMO_APP="$FIRSTBEEP_DIST" ../../crates/demo/build.sh "$FIRSTBEEP_DEMO"
# Once more for a folder, as on GitHub Pages.
export FIRSTBEEP_DEMO_IN_FOLDER="$cache/checked-demo-in-folder"
DEMO_PROFILE=checked DEMO_APP="$FIRSTBEEP_DIST" ../../crates/demo/build.sh "$FIRSTBEEP_DEMO_IN_FOLDER" /firstbeep
npx playwright test "$@"
