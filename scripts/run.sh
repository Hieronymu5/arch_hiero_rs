#!/usr/bin/env bash
set -euo pipefail
cd "$(dirname "$0")/.."

# Once target/ has grown past 10 GB, drop the incremental caches first: they're most of the
# growth, and the compiled dependencies stay, so the next build is quick. Only when that isn't
# enough is everything cleaned.
limit_kb=$((10 * 1024 * 1024))
size_kb() { du -sk target | cut -f1; }
if [ -d target ] && [ "$(size_kb)" -gt "$limit_kb" ]; then
    echo "target/ is $(($(size_kb) / 1024 / 1024)) GB, over 10 GB: removing the incremental caches."
    rm -rf target/*/incremental
    if [ "$(size_kb)" -gt "$limit_kb" ]; then
        echo "Still over 10 GB: cleaning."
        cargo clean
    fi
fi

cargo run -p hiero-app
