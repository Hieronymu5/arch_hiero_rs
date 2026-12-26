"""Fails when a Rust file is over LIMIT lines, unless scripts/large-files.txt excuses it.

  python3 -I scripts/file-sizes.py            check, for scripts/check.sh
  python3 -I scripts/file-sizes.py --prune    drop excused files that are gone or now within it

The list holds the files that were over it when the check was added. Don't add to it: split the
file, its tests into a sibling `tests.rs` or its sections into a folder of the same name.
"""
import os
import subprocess
import sys

LIMIT = 600
# Written by scripts, not by hand.
GENERATED = {
    "crates/diagrams/hiero-deployed/src/tech_stack_data.rs",
    "crates/hiero-core/src/export/stencils.rs",
}
root = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))
listed = os.path.join(root, "scripts", "large-files.txt")

files = subprocess.run(
    ["git", "ls-files", "-co", "--exclude-standard", "*.rs"],
    cwd=root, check=True, capture_output=True, text=True).stdout.splitlines()
large = {}
for name in sorted(set(files) - GENERATED):
    path = os.path.join(root, name)
    if os.path.exists(path):
        with open(path, encoding="utf-8") as f:
            count = sum(1 for _ in f)
        if count > LIMIT:
            large[name] = count
with open(listed, encoding="utf-8") as f:
    lines = f.read().splitlines()
excused = {line for line in lines if line and not line.startswith("#")}

done = excused - large.keys()
if "--prune" in sys.argv[1:]:
    with open(listed, "w", encoding="utf-8") as f:
        f.writelines(line + "\n" for line in lines if line not in done)
    done = set()
for name in sorted(large.keys() - excused):
    print(f"{name}: {large[name]} lines, over {LIMIT}: split it (AGENTS.md, Conventions)")
for name in sorted(done):
    print(f"{name}: no longer over {LIMIT} lines: run python3 -I scripts/file-sizes.py --prune")
sys.exit(bool(large.keys() - excused or done))
