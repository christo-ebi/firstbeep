#!/usr/bin/env bash
# Builds FirstBeep and installs it for the present user, without administrator
# rights. Another place: PREFIX=/some/folder ./install.sh
set -euo pipefail
cd "$(dirname "$0")"

prefix=${PREFIX:-$HOME/.local}
target=${CARGO_TARGET_DIR:-$PWD/target}
place=$prefix/lib/firstbeep

# Side by side. The page takes longer.
(cd crates/ui && trunk build --release --dist "$target/web") &
cargo build --release -p firstbeep-recorder -p firstbeep-script -p firstbeep-server -p firstbeep-sim -p firstbeep-tool
wait $!

mkdir -p "$place" "$prefix/bin"
# A running program cannot be written over, but it can be replaced.
for name in firstbeep firstbeep-recorder firstbeep-script firstbeep-server firstbeep-sim; do
  cp "$target/release/$name" "$place/$name.new"
  mv "$place/$name.new" "$place/$name"
done
rm -rf "$place/web"
cp -r "$target/web" "$place/web"
# Runsheets that were changed or added since stay.
mkdir -p "$place/demo/runsheets" "$place/demo/tests"
cp missions/demo/mission.kdl "$place/demo/"
cp missions/demo/tests/* "$place/demo/tests/"
cp --update=none missions/demo/runsheets/* "$place/demo/runsheets/"
cp LICENSE LICENSE-EXCEPTION.md "$place/"
ln -sf "$place/firstbeep" "$prefix/bin/firstbeep"
echo "Installed. Start it with: firstbeep up"
