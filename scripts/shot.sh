#!/usr/bin/env bash
# Takes a screenshot of the app on a fresh scratch database, whose settings are its own, so the
# user's diagrams and settings are never touched.
#
#   scripts/shot.sh [options] <out.png>
#     -i <file>     import a diagram .zip (or a Structurizr workspace) first
#     -s            load the sample diagrams first
#     -o <name>     open this diagram ("A > B" opens each in turn)
#     -e            edit it (the default is to view it)
#     -c <clicks>   clicks, as ARCH_HIERO_CLICKS: points or widget labels, `;` between them,
#                   such as "Perspective;Crate". An element or arrow on the canvas goes by its
#                   name, or "canvas:<name>" when a widget has the same one
#     -w <state>    window: maximized (the default), windowed, or fullscreen
#     -t <theme>    light or dark
#     -a <seconds>  wait this long before the screenshot (default 1)
#     -d <db>       use this database, kept, in place of a fresh one
#
# Also writes <out>.labels.txt: each labelled widget and its middle, in points, which -c can
# name or click. Extra ARCH_HIERO_* variables set by the caller are passed on.
set -euo pipefail
cd "$(dirname "$0")/.."
usage() { sed -n 2,18p "$0"; exit 2; }

view=1 window=maximized after=1 db=""
while getopts "i:so:ec:w:t:a:d:" opt; do
  case $opt in
    i) export ARCH_HIERO_IMPORT=$(cd "$(dirname "$OPTARG")" && pwd)/$(basename "$OPTARG") ;;
    s) export ARCH_HIERO_SAMPLES=1 ;;
    o) export ARCH_HIERO_OPEN=$OPTARG ;;
    e) view="" ;;
    c) export ARCH_HIERO_CLICKS=$OPTARG ;;
    w) window=$OPTARG ;;
    t) export ARCH_HIERO_THEME=$OPTARG ;;
    a) after=$OPTARG ;;
    d) db=$OPTARG ;;
    *) usage ;;
  esac
done
shift $((OPTIND - 1))
[ $# -eq 1 ] || usage
mkdir -p "$(dirname "$1")"
out=$(cd "$(dirname "$1")" && pwd)/$(basename "$1")

if [ -z "$db" ]; then
  scratch=$(mktemp -d "${TMPDIR:-/tmp}/arch-hiero-shot.XXXXXX")
  trap 'rm -rf "$scratch"' EXIT
  db="$scratch/db.sqlite3"
fi
[ -n "$view" ] && export ARCH_HIERO_VIEW=1
export ARCH_HIERO_DB=$db ARCH_HIERO_WINDOW=$window ARCH_HIERO_SCREENSHOT=$out \
  ARCH_HIERO_SCREENSHOT_AFTER=$after ARCH_HIERO_LABELS="${out%.png}.labels.txt"
cargo run -q -p hiero-app
[ -f "$out" ] || { echo "no screenshot was taken" >&2; exit 1; }
echo "$out"
