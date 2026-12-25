#!/usr/bin/env bash
# Draws a diagram .zip, and its sub diagrams, as SVG and PNG files, without the app.
#
#   scripts/render.sh <file.zip> <output folder> [name]
#
# Only diagrams whose name contains `name` (case ignored) are drawn. The PNGs (made with
# rsvg-convert when it's installed, else macOS's qlmanage) are for looking at.
set -euo pipefail
[ $# -ge 2 ] || { sed -n 2,7p "$0"; exit 2; }
cd "$(dirname "$0")/.."
file=$(cd "$(dirname "$1")" && pwd)/$(basename "$1")
mkdir -p "$2"
out=$(cd "$2" && pwd)
cargo run -q -p hiero-registry --example render -- "$file" "$out" "${3:-}" | while read -r svg; do
  png="${svg%.svg}.png"
  if command -v rsvg-convert >/dev/null; then
    rsvg-convert -z 1 -b white -o "$png" "$svg"
  else
    qlmanage -t -s 2000 -o "$out" "$svg" >/dev/null 2>&1 && mv "$svg.png" "$png"
  fi
  echo "$png"
done
