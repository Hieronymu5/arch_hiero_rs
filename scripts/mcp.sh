#!/usr/bin/env bash
# Starts the MCP server (stdio) for agents, from wherever it's built: the app bundle if
# scripts/bundle-macos.sh made one, else a build with the `mcp` profile (optimized, without LTO),
# made first when it's missing or older than the source. Arguments are passed on, such as
# `--db <path>`; without one it uses the app's database. Nothing but the server writes to
# stdout, which carries the protocol.
set -euo pipefail
root=$(cd "$(dirname "$0")/.." && pwd)
bundle="$root/target/bundle/ArchHiero.app/Contents/MacOS/arch-hiero-mcp"
built="$root/target/mcp/arch-hiero-mcp"
if [ -x "$bundle" ]; then
  exec "$bundle" "$@"
fi
if [ ! -x "$built" ] || [ -n "$(find "$root/crates" "$root/Cargo.lock" -newer "$built" -print -quit)" ]; then
  (cd "$root" && cargo build -q --profile mcp -p hiero-mcp) >&2
fi
exec "$built" "$@"
