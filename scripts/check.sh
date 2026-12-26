#!/usr/bin/env bash
# Runs every check CI runs, printing only what fails and a one-line summary.
#
#   scripts/check.sh            fmt (fixing), file sizes, the files docs name, clippy,
#                               tests, no-UI tests, dependency rules
#   scripts/check.sh --quick    fmt, clippy, and the workspace tests only
#   scripts/check.sh --changed  fmt, then clippy and tests of only the crates changed since HEAD
#                               and those depending on them: for steps while working, not
#                               before a commit
#   scripts/check.sh -p <crates...>  fmt, then clippy and tests of only the named crate(s)
#
# Exits non-zero when any check fails. Each failing check's output is shown in full.
set -uo pipefail
cd "$(dirname "$0")/.."

mode=${1:-all}
shift || true
pkg_crates=()
if [ "$mode" = "-p" ] || [ "$mode" = "--pkg" ]; then
  pkg_crates=("$@")
  if [ ${#pkg_crates[@]} -eq 0 ]; then
    echo "usage: scripts/check.sh -p <crate>..." >&2
    exit 2
  fi
fi
read -r -a diagrams <<<"$(python3 -I scripts/crates.py diagrams)"
failed=()
passed=0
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

count() { passed=$((passed + $(sed -n 's/^\([0-9]*\) passed$/\1/p' "$log"))); }

check "fmt" cargo fmt --all
check "file sizes" python3 -I scripts/file-sizes.py
check "doc paths" python3 -I scripts/doc-paths.py

if [ "$mode" = "-p" ] || [ "$mode" = "--pkg" ]; then
  args=()
  for c in "${pkg_crates[@]}"; do args+=(-p "$c"); done
  check "clippy" cargo clippy "${args[@]}" --all-targets --examples --quiet -- -D warnings
  check "tests" python3 -I scripts/test.py "${args[@]}"
  count
  scope="${pkg_crates[*]}"
elif [ "$mode" = "--changed" ]; then
  read -r -a crates <<<"$(python3 -I scripts/crates.py changed)"
  if [ ${#crates[@]} -eq 0 ]; then
    echo "no crate has changed since HEAD"
    exit 0
  fi
  args=()
  for c in "${crates[@]}"; do args+=(-p "$c"); done
  check "clippy" cargo clippy "${args[@]}" --all-targets --examples --quiet -- -D warnings
  check "tests" python3 -I scripts/test.py "${args[@]}"
  count
  scope="${crates[*]}"
else
  check "clippy" cargo clippy --workspace --all-targets --examples --quiet -- -D warnings
  check "tests" python3 -I scripts/test.py --workspace
  count
  scope="the workspace"
fi

if [ "$mode" = "all" ]; then
  # Each diagram type's rules build and pass without its UI: one build for them all.
  args=()
  for c in "${diagrams[@]}"; do args+=(-p "$c"); done
  check "tests without ui" python3 -I scripts/test.py "${args[@]}" --no-default-features
  for c in hiero-mcp hiero-registry hiero-core hiero-structurizr hiero-store; do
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
  echo "all checks passed ($passed tests, in $scope)"
else
  echo "${#failed[@]} check(s) failed: ${failed[*]}"
  exit 1
fi
