#!/usr/bin/env bash
# Lists the Angular prototype's commits since the last one synced (docs/prototype-sync.md),
# oldest first, with the files each changed.
#
#   scripts/prototype-changes.sh            commits and their files
#   scripts/prototype-changes.sh --short    commits only
#   PROTOTYPE=<path> scripts/...            another checkout than ../arch_hiero
set -euo pipefail
cd "$(dirname "$0")/.."
proto=${PROTOTYPE:-../arch_hiero}
since=$(sed -n 's/^Last synced: *\([0-9a-f]\{7,\}\).*/\1/p' docs/prototype-sync.md)
[ -n "$since" ] || { echo "no 'Last synced:' line in docs/prototype-sync.md" >&2; exit 1; }
count=$(git -C "$proto" rev-list --count "$since..HEAD")
echo "$count prototype commit(s) since $since"
if [ "${1:-}" = "--short" ]; then
  git -C "$proto" log --reverse --format='%h %ad %s' --date=short "$since..HEAD"
else
  git -C "$proto" log --reverse --format='%n%h %ad %s' --date=short --stat=120 "$since..HEAD"
fi
if [ "$count" -gt 0 ]; then
  echo
  echo "once these are checked, docs/prototype-sync.md gets: Last synced: $(git -C "$proto" rev-parse --short HEAD)"
fi
