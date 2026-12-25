#!/usr/bin/env bash
# Runs every check CI runs, printing only what fails and a one-line summary.
#
#   scripts/check.sh          fmt (fixing), clippy, tests, no-UI tests, dependency rules
#   scripts/check.sh --quick  fmt, clippy, and the workspace tests only
#
# Exits non-zero when any check fails. Each failing check's output is shown in full.
set -uo pipefail
cd "$(dirname "$0")/.."

quick=false
[ "${1:-}" = "--quick" ] && quick=true

diagrams=(hiero-conceptual hiero-physical hiero-deployed hiero-c4 hiero-flowchart hiero-sequence
  hiero-high-level hiero-archimate)
failed=()
log=$(mktemp)
trap 'rm -f "$log"' EXIT

# Runs a check quietly; on failure prints its name and output.
check() {
  local name=$1
  shift
  if ! "$@" >"$log" 2>&1; then
    failed+=("$name")
    echo "--- FAILED: $name"
    # Keep the useful part: errors and failing tests, not the passing lines.
    grep -v -E '^(test .* \.\.\. ok|running [0-9]+ tests?|\s*Compiling|\s*Checking|\s*Finished|\s*Running|\s*Doc-tests)' "$log" | tail -200
  fi
}

check "fmt" cargo fmt --all
check "clippy" cargo clippy --workspace --all-targets --examples --quiet -- -D warnings
check "tests" cargo test --workspace --quiet
passed=$(awk '/test result/ {n += $4} END {print n + 0}' "$log")

if ! $quick; then
  for c in "${diagrams[@]}"; do
    check "tests without ui: $c" cargo test -p "$c" --no-default-features --quiet
  done
  for c in hiero-mcp hiero-registry hiero-core hiero-store; do
    if cargo tree -p "$c" -e normal -i egui >/dev/null 2>&1; then
      failed+=("$c depends on egui")
      echo "--- FAILED: $c depends on egui"
    fi
  done
  for c in "${diagrams[@]}"; do
    deps=$(cargo tree -p "$c" -e normal --prefix none 2>/dev/null)
    for other in "${diagrams[@]}"; do
      [ "$c" = "$other" ] && continue
      if grep -q "^$other " <<<"$deps"; then
        failed+=("$c depends on $other")
        echo "--- FAILED: $c depends on $other"
      fi
    done
  done
fi

if [ ${#failed[@]} -eq 0 ]; then
  echo "all checks passed ($passed tests)"
else
  echo "${#failed[@]} check(s) failed: ${failed[*]}"
  exit 1
fi
