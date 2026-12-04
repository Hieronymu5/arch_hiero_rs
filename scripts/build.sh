#!/usr/bin/env bash
set -euo pipefail
cd "$(dirname "$0")/.."

# Clean the build cache only once target/ has grown past 10 GB.
limit_kb=$((10 * 1024 * 1024))
if [ -d target ]; then
    size_kb=$(du -sk target | cut -f1)
    if [ "$size_kb" -gt "$limit_kb" ]; then
        echo "target/ is $((size_kb / 1024 / 1024)) GB, over 10 GB: cleaning."
        cargo clean
    fi
fi

cargo run -p hiero-app
