#!/usr/bin/env bash
# Builds "Arch Hiero - Application View.zip": this app's architecture as Arch Hiero diagrams,
# with a sub diagram for each component and each entity (Rust type).
#
#   tools/arch-diagrams/build.sh [out.zip]    default: target/arch-diagrams/Arch Hiero - Application View.zip
set -euo pipefail
here=$(cd "$(dirname "$0")" && pwd)
root=$(cd "$here/../.." && pwd)
work="$root/target/arch-diagrams"
out=${1:-"$work/Arch Hiero - Application View.zip"}
mkdir -p "$work"

python3 -I "$here/rust_types.py" "$work/types.json"
(cd "$root" && cargo run -q -p hiero-registry --example kinds -- "$work/kinds.json")
python3 -I "$here/make_views.py" "$out" "$work/types.json" "$work/kinds.json"
