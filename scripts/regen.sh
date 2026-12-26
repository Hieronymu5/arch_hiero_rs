#!/usr/bin/env bash
# Regenerates checked-in artifacts derived from the code.
#
#   scripts/regen.sh            agent type references + MCP tools.json
#   scripts/regen.sh --refs     only .agents/skills/arch-hiero-app/references/types/
#   scripts/regen.sh --tools    only crates/hiero-mcp/tests/tools.json
#   scripts/regen.sh --golden   only crates/hiero-registry/tests/golden/*
#   scripts/regen.sh --all      refs, tools, and golden drawings/draw.io exports
set -euo pipefail
cd "$(dirname "$0")/.."

refs=false
tools=false
golden=false

if [ $# -eq 0 ]; then
  refs=true
  tools=true
else
  for arg in "$@"; do
    case "$arg" in
      --refs) refs=true ;;
      --tools) tools=true ;;
      --golden) golden=true ;;
      --all) refs=true; tools=true; golden=true ;;
      *)
        echo "usage: scripts/regen.sh [--refs] [--tools] [--golden] [--all]" >&2
        exit 2
        ;;
    esac
  done
fi

if $refs; then
  cargo run -q -p hiero-registry --example agent_reference
  echo "regenerated agent type references"
fi
if $tools; then
  UPDATE_TOOLS=1 cargo test -q -p hiero-mcp --test tools
  echo "regenerated crates/hiero-mcp/tests/tools.json"
fi
if $golden; then
  UPDATE_GOLDEN=1 cargo test -q -p hiero-registry --test golden
  echo "regenerated crates/hiero-registry/tests/golden/*"
fi
