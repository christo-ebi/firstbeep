#!/bin/sh
# Trunk tells the loading bar how large the app is before it is made smaller. The
# bar would then end at an eighth. This writes the true size into the page.
set -eu
cd "$TRUNK_STAGING_DIR"
size=$(cat ./*_bg.wasm | wc -c)
sed -i "s/_bg\.wasm', [0-9][0-9]*,/_bg.wasm', $size,/" index.html
grep -q "_bg\.wasm', $size," index.html || { echo "The page does not name the size of the app any more" >&2; exit 1; }
