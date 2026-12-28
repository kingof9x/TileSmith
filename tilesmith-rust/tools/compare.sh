#!/bin/sh
# Compares the Rust renderer with today's app for each test pattern (needs Node + Playwright and ImageMagick).
# Usage, from tilesmith-rust/: tools/compare.sh [pattern...]
set -e
D=$(mktemp -d)
FONTCONFIG_FILE="$PWD/tools/fonts.conf" node tools/golden.js "$D/web" "$@" >/dev/null
cargo run -q --release -p tilesmith-render --example pattern -- "$D/rust" "$@"
for f in "$D"/web/*.png; do
  n=$(basename "$f")
  [ -f "$D/rust/$n" ] || { echo "$n: missing in Rust"; continue; }
  # pixels that differ by more than 2% in any channel, out of all pixels
  d=$(compare -metric AE -fuzz 2% "$f" "$D/rust/$n" "$D/diff-$n" 2>&1 >/dev/null || true)
  t=$(identify -format '%[fx:w*h]' "$f")
  echo "$n: $d of $t pixels differ"
done
echo "pictures in $D"
