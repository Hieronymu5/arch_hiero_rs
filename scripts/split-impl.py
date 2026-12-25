"""Moves sections of a big `impl` block into modules of their own, then fixes their imports.

  python3 -I scripts/split-impl.py <file.rs> <crate> <impl line> <name>:<first>:<last>:<doc> ...

Each section, lines `first` to `last` (1-based, inclusive, inside the impl block that starts on
`impl line`), goes to `<file>/<name>.rs` as an `impl` block of its own, with `doc` as its module
doc. Its leading section comment, such as `    // Views.`, is dropped. Private methods become
`pub(super)`, so the rest of the module still reaches them, and `super::` paths in the moved
code get one more `super::`. The modules are declared at the end of the file, or before its
`tests` module.

Then it runs clippy on `crate` to replace each `use super::*;` with what the module uses, drops
what's unused, and runs rustfmt. Check the result with `scripts/check.sh --changed`: clippy can
suggest a generic parameter, such as `T`, as an import, which is dropped again.

  python3 -I scripts/split-impl.py --fix <crate> <module.rs> ...   only the import fixing
"""
import os
import re
import subprocess
import sys


def split(path, impl_line, sections):
    lines = open(path).read().split("\n")
    head = lines[impl_line - 1]
    if not (head.startswith("impl") and head.endswith("{")):
        sys.exit(f"line {impl_line} isn't the start of an impl block: {head}")
    folder = path[:-3]
    os.makedirs(folder, exist_ok=True)
    for name, first, last, doc in sorted(sections, key=lambda s: -s[1]):
        chunk = lines[first - 1:last]
        if chunk and re.match(r"^    // [A-Z]", chunk[0]):
            chunk = chunk[1:]
        while chunk and not chunk[0].strip():
            chunk = chunk[1:]
        while chunk and not chunk[-1].strip():
            chunk = chunk[:-1]
        body = "\n".join(
            re.sub(r"^    (const )?fn ", lambda m: "    pub(super) " + (m.group(1) or "") + "fn ", l)
            for l in chunk)
        body = re.sub(r"(?<![\w:])super::", "super::super::", body)
        target = os.path.join(folder, f"{name}.rs")
        if os.path.exists(target):
            sys.exit(f"{target} exists already")
        open(target, "w").write(f"//! {doc}\n\nuse super::*;\n\n{head}\n{body}\n}}\n")
        del lines[first - 1:last]
    text = "\n".join(lines)
    mods = "".join(f"mod {s[0]};\n" for s in sorted(sections))
    tests = "#[cfg(test)]\nmod tests;"
    if tests in text:
        text = text.replace(tests, mods + "\n" + tests, 1)
    else:
        text = text.rstrip("\n") + "\n\n" + mods
    open(path, "w").write(text)
    return [os.path.join(folder, f"{s[0]}.rs") for s in sections]


def clippy(crate):
    run = subprocess.run(["cargo", "clippy", "-q", "-p", crate, "--all-targets", "--", "-D",
                          "warnings"], capture_output=True, text=True)
    return run.stderr


def fix_imports(crate, moved):
    for _ in range(3):
        out = clippy(crate)
        changed = False
        for m in re.finditer(r"--> (\S+?):\d+:\d+\n(?:.*\n){2}.*help: try: `(super::\{[^`]*\})`", out):
            f, imp = m.group(1), m.group(2)
            s = open(f).read()
            if f in moved and "use super::*;" in s:
                open(f, "w").write(s.replace("use super::*;", f"use {imp};", 1))
                changed = True
        unused = {}
        for m in re.finditer(r"(?:error|warning): unused imports?: (.*)\n\s*--> (\S+?):\d+:\d+", out):
            unused.setdefault(m.group(2), set()).update(re.findall(r"`([^`]+)`", m.group(1)))
        # A generic parameter, such as `T`, that clippy took for an import.
        for m in re.finditer(r"unresolved import `super::(\w+)`\n\s*--> (\S+?):\d+:\d+", out):
            unused.setdefault(m.group(2), set()).add(m.group(1))
        for f, names in unused.items():
            if f not in moved:
                continue
            s = open(f).read()
            i = s.find("use super::{")
            if i < 0:
                continue
            j = s.index("};", i)
            items = [x.strip() for x in s[i + 12:j].split(",") if x.strip() and x.strip() not in names]
            open(f, "w").write(s[:i] + "use super::{" + ", ".join(items) + "};" + s[j + 2:])
            changed = True
        subprocess.run(["cargo", "fmt", "--all"], check=True)
        if not changed:
            break


if __name__ == "__main__":
    if len(sys.argv) > 3 and sys.argv[1] == "--fix":
        fix_imports(sys.argv[2], sys.argv[3:])
        sys.exit()
    if len(sys.argv) < 5:
        sys.exit(__doc__)
    path, crate, impl_line = sys.argv[1], sys.argv[2], int(sys.argv[3])
    sections = []
    for arg in sys.argv[4:]:
        name, first, last, doc = arg.split(":", 3)
        sections.append((name, int(first), int(last), doc))
    moved = split(path, impl_line, sections)
    subprocess.run(["cargo", "fmt", "--all"], check=True)
    fix_imports(crate, moved)
    print("\n".join(moved))
