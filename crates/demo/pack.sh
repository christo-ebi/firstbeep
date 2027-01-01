#!/usr/bin/env bash
# Puts a recording into the demo, with its report and its tables:
#
#   crates/demo/pack.sh <recording.db> <name> <title>
#
# Recordings are public once the demo is, so only pack what anyone may see.
set -euo pipefail
recording=$(realpath "$1") name=$2 title=$3
cd "$(dirname "$0")/../.."
folder=crates/demo/recordings/$name.db
mkdir -p "$folder"
cargo run --quiet -p firstbeep-demo --example pack -- "$recording" "$title" "$folder/packed.bin"
cargo run --quiet -p firstbeep-tool -- export "$recording" "$folder"
cargo run --quiet -p firstbeep-tool -- report "$recording" "$folder/report.html"
du -sh "$folder"
