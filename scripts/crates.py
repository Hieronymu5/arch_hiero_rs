"""The workspace's crates, read from `cargo metadata`, for scripts/check.sh and CI.

  python3 -I scripts/crates.py diagrams   the diagram type crates, under crates/diagrams/
  python3 -I scripts/crates.py changed    the crates with changes since HEAD (staged, unstaged,
                                          or new), and every workspace crate depending on them
"""
import json
import os
import subprocess
import sys

root = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))
meta = json.loads(subprocess.run(
    ["cargo", "metadata", "--no-deps", "--format-version", "1", "--offline"],
    cwd=root, check=True, capture_output=True, text=True).stdout)
packages = {p["name"]: p for p in meta["packages"]}
folder = {name: os.path.dirname(p["manifest_path"]) for name, p in packages.items()}


def diagrams():
    base = os.path.join(root, "crates", "diagrams") + os.sep
    return sorted(n for n, d in folder.items() if d.startswith(base))


def changed():
    git = lambda *a: subprocess.run(["git", *a], cwd=root, check=True, capture_output=True,
                                    text=True).stdout.split("\n")
    files = git("diff", "--name-only", "HEAD") + git("ls-files", "--others", "--exclude-standard")
    paths = [os.path.join(root, f) for f in files if f]
    if any(os.path.basename(p) in ("Cargo.toml", "Cargo.lock") and os.path.dirname(p) == root
           for p in paths):
        return sorted(packages)  # the workspace's own manifest: everything
    touched = {n for n, d in folder.items() for p in paths if p.startswith(d + os.sep)}
    # Add whatever depends on a touched crate, until nothing more does.
    users = {n: {d["name"] for d in p["dependencies"] if d["name"] in packages}
             for n, p in packages.items()}
    grew = True
    while grew:
        more = {n for n, deps in users.items() if deps & touched} - touched
        touched |= more
        grew = bool(more)
    return sorted(touched)


if __name__ == "__main__":
    what = sys.argv[1] if len(sys.argv) > 1 else ""
    if what == "diagrams":
        print(" ".join(diagrams()))
    elif what == "changed":
        print(" ".join(changed()))
    else:
        sys.exit(__doc__)
