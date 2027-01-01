#!/usr/bin/env bash
# Builds the public demo into a folder that any web server can serve, such as
# GitHub Pages:
#
#   crates/demo/build.sh <folder> [<where>]
#
# It is the app as it is, and next to it, in demo/, the pretend server. <where> is
# the folder in its address: /firstbeep for https://name.github.io/firstbeep/.
# Without it, the demo is at the top of its address.
set -euo pipefail
out=$(realpath -m "${1:?Usage: build.sh <folder> [<where>]}")
where=${2:-}
where=${where%/}/
[[ $where =~ ^/([A-Za-z0-9._-]+/)*$ ]] || { echo "Not a folder in an address: $2" >&2; exit 1; }
cd "$(dirname "$0")/../.."
profile=${DEMO_PROFILE:-release}
target=${CARGO_TARGET_DIR:-$PWD/target}

if [ -n "${DEMO_APP:-}" ]; then
  # Built already, for example by the browser checks.
  rm -rf "$out" && cp -r "$DEMO_APP" "$out"
else
  # Only with its own word for it, Trunk makes the app small.
  [ "$profile" = release ] && how=(--release) || how=(--cargo-profile "$profile")
  (cd crates/ui && trunk build "${how[@]}" --dist "$out")
fi
cargo build --quiet --profile "$profile" -p firstbeep-demo --lib --target wasm32-unknown-unknown
cargo build --quiet --profile "$profile" -p firstbeep-script

mkdir -p "$out/demo"
wasm-bindgen --target web --no-typescript --out-dir "$out/demo" \
  "$target/wasm32-unknown-unknown/$profile/firstbeep_demo.wasm"
# Trunk has fetched it for the app.
smaller=$(command -v wasm-opt || find ~/.cache/trunk -name wasm-opt -type f 2> /dev/null | head -1)
if [ "$profile" = release ] && [ -n "$smaller" ]; then
  "$smaller" -Oz --all-features -o "$out/demo/firstbeep_demo_bg.wasm" "$out/demo/firstbeep_demo_bg.wasm"
fi

cp crates/demo/web/* "$out/demo/"
"$target/$profile/firstbeep-script" missions/demo/mission.kdl --list > "$out/demo/tests.txt"

# Packed recordings go to the pretend server, their reports and tables are files.
mkdir -p "$out/demo/recordings" "$out/recordings"
: > "$out/demo/recordings.txt"
for folder in crates/demo/recordings/*/; do
  [ -d "$folder" ] || continue
  name=$(basename "$folder")
  cp "$folder/packed.bin" "$out/demo/recordings/$name.bin"
  echo "$name.bin" >> "$out/demo/recordings.txt"
  mkdir -p "$out/recordings/$name"
  cp "$folder"/*.html "$folder"/*.csv "$out/recordings/$name/"
done

# The app is built for the top of an address. Its page names all its files.
sed -i "s#href=\"/#href=\"$where#g; s#from '/#from '$where#; s#(init, '/#(init, '$where#" "$out/index.html"
# Before everything else, because the app must not see the real WebSocket.
scripts="<script src=\"${where}demo/demo.js\"></script>\n  <script src=\"${where}demo/panel.js\"></script>"
sed -i "s#<head>#<head>\n  $scripts#" "$out/index.html"
sed -i "s#</head>#  <link rel=\"stylesheet\" href=\"${where}demo/demo.css\">\n</head>#" "$out/index.html"
for part in "<base href=\"$where\">" "from '${where}firstbeep-ui" "(init, '${where}firstbeep-ui" demo/demo.js demo/demo.css; do
  grep -qF "$part" "$out/index.html" || { echo "The page does not contain $part" >&2; exit 1; }
done
# What others wrote, and how all of it may be used.
cp LICENSE "$out/LICENSE.txt"
crates/demo/notices.py > "$out/licenses.txt"
# The app has addresses of its own. GitHub Pages shows this file for them.
cp "$out/index.html" "$out/404.html"
touch "$out/.nojekyll"
echo "The demo is in $out, $(du -sh "$out" | cut -f1)"
