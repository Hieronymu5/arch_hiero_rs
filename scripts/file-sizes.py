"""Fails when a Rust file is over 600 lines, or a function over 150, unless it's excused.

  python3 -I scripts/file-sizes.py            check, for scripts/check.sh
  python3 -I scripts/file-sizes.py --prune    drop what's excused and gone, or now short enough

scripts/large-files.txt and scripts/long-functions.txt hold what was over when each check was
added. Don't add to them: split the file, its tests into a sibling `tests.rs` or its sections into
a folder of the same name (scripts/split.py), or the function, a step or a case each. Tests'
functions may be as long as they need.
"""
import os
import subprocess
import sys

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
from outline import HEAD, items  # noqa: E402

FILE_LIMIT = 600
FUNCTION_LIMIT = 150
# Written by scripts, not by hand.
GENERATED = {
    "crates/diagrams/hiero-deployed/src/tech_stack_data.rs",
    "crates/hiero-core/src/export/stencils.rs",
}
root = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))


def functions(lines, indent=0, first=0, end=None):
    """The name and length of each function, in blocks at any depth but in other functions."""
    for name, start, stop in items(lines, indent, first, end):
        head = next(i for i in range(start, stop)
                    if HEAD.match(lines[i].strip()) and not lines[i].strip().startswith(("//", "#")))
        kind = HEAD.match(lines[head].strip())[1]
        if kind == "fn":
            yield name, stop - head
        elif kind in ("impl", "trait", "mod") and name != "tests" and stop - head > 2:
            yield from functions(lines, indent + 4, head + 1, stop - 1)


def check(over, list_name, limit, what):
    """Compares what's over with what's excused, pruning the list when asked, for how it went."""
    path = os.path.join(root, "scripts", list_name)
    with open(path, encoding="utf-8") as f:
        lines = f.read().splitlines()
    excused = {line for line in lines if line and not line.startswith("#")}
    done = excused - over.keys()
    if "--prune" in sys.argv[1:]:
        with open(path, "w", encoding="utf-8") as f:
            f.writelines(line + "\n" for line in lines if line not in done)
        done = set()
    for name in sorted(over.keys() - excused):
        print(f"{name}: {over[name]} lines, over {limit}: split {what} (AGENTS.md, Conventions)")
    for name in sorted(done):
        print(f"{name}: no longer over {limit} lines: run python3 -I scripts/file-sizes.py --prune")
    return bool(over.keys() - excused or done)


files = subprocess.run(
    ["git", "ls-files", "-co", "--exclude-standard", "*.rs"],
    cwd=root, check=True, capture_output=True, text=True).stdout.splitlines()
large, long = {}, {}
for name in sorted(set(files) - GENERATED):
    path = os.path.join(root, name)
    if not os.path.exists(path):
        continue
    with open(path, encoding="utf-8") as f:
        lines = f.read().split("\n")
    if len(lines) - 1 > FILE_LIMIT:
        large[name] = len(lines) - 1
    if "/tests" not in name:
        for function, count in functions(lines):
            if count > FUNCTION_LIMIT:
                long[f"{name} {function}"] = count
if "--list" in sys.argv[1:]:
    for name, count in sorted(long.items(), key=lambda i: -i[1]):
        print(count, name)
    sys.exit()
failed = check(large, "large-files.txt", FILE_LIMIT, "it")
sys.exit(check(long, "long-functions.txt", FUNCTION_LIMIT, "the function") or failed)
