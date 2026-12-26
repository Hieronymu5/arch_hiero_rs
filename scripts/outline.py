"""Lists the items of Rust files with their line ranges, so only the part needed is read.

  python3 -I scripts/outline.py <file.rs | folder>...

Each line is `first-last item`, its docs and attributes included; the methods of a longer `impl`
or `trait` follow it, indented. A folder lists its files, each with its first doc line. It goes by
rustfmt's indentation, so format a file first.
"""
import os
import re
import sys

HEAD = re.compile(r"(?:pub(?:\([a-z ]+\))? )?(?:default |const |unsafe |async )*(fn|struct|enum|trait|mod|static|type|const|impl|macro_rules!|use)\b\s*(.*)")
QUOTED = re.compile(r'"(?:\\.|[^"\\])*"|//.*')


def value_end(lines, j):
    """The line a `const` or `static` starting on line `j` ends on: its `;` outside any bracket."""
    depth = 0
    while True:
        t = QUOTED.sub("", lines[j]).rstrip()
        depth += sum(t.count(c) for c in "([{") - sum(t.count(c) for c in ")]}")
        if depth == 0 and t.endswith(";"): return j
        j += 1


def items(lines, ind=0, lo=0, hi=None):
    """(name, start, end) of each item indented by `ind`, end exclusive."""
    p = " " * ind; hi = len(lines) if hi is None else hi; out = []; i = lo; start = None
    while i < hi:
        l = lines[i]
        if not l.strip(): start = None; i += 1; continue
        if not l.startswith(p) or l[ind:ind+1] in (" ", "}"): i += 1; continue
        b = l[ind:]
        if b.startswith(("///", "#[", "//")) and not b.startswith("//!"):
            if start is None: start = i
            if b.startswith("#[") and b.rstrip().count("[") > b.rstrip().count("]"):
                while not lines[i].startswith(p + ")]"): i += 1
            i += 1; continue
        m = HEAD.match(b)
        if not m: i += 1; continue
        s = i if start is None else start
        j = value_end(lines, i) if m[1] in ("const", "static") else i
        while m[1] not in ("const", "static"):
            t = lines[j].rstrip()
            if j == i and (t.endswith(";") or t.endswith("}") and t.count("{") == t.count("}")): break
            if j > i and (t in (p + "}", p + "};", p + "];", p + ");") or t.startswith(p + "}") and t.endswith(";") or (t.endswith(";") and lines[j].startswith(p) and lines[i].count("{") == 0 and not any("{" in x for x in lines[i:j+1]))): break
            j += 1
        kind = m[1]; rest = m[2]
        name = rest.strip() if kind in ("impl", "use") else re.match(r"\w+", rest)[0] if re.match(r"\w+", rest) else rest
        out.append((("impl " if kind == "impl" else "use " if kind == "use" else "") + name, s, j + 1)); i = j + 1; start = None
    return out


def outline(path):
    lines = open(path, encoding="utf-8").read().split("\n")
    print(f"## {path} ({len(lines) - 1} lines)")
    for name, first, end in items(lines):
        if name.startswith("use "):
            continue
        print(f"{first + 1}-{end} {name.rstrip(' {')[:90]}")
        head = next(l for l in lines[first:end] if HEAD.match(l) and not l.startswith(("//", "#")))
        if (name.startswith("impl ") or " trait " in f" {head}") and end - first > 40:
            for method, a, b in items(lines, 4, lines.index(head, first) + 1, end - 1):
                print(f"    {a + 1}-{b} {method}")


if __name__ == "__main__":
    if len(sys.argv) < 2:
        sys.exit(__doc__)
    for path in sys.argv[1:]:
        if not os.path.isdir(path):
            outline(path)
            continue
        for folder, _, names in sorted(os.walk(path)):
            for name in sorted(n for n in names if n.endswith(".rs")):
                file = os.path.join(folder, name)
                text = open(file, encoding="utf-8").read()
                doc = text.split("\n", 1)[0].removeprefix("//! ") if text.startswith("//!") else ""
                print(f"{text.count(chr(10)):5} {file}  {doc}")
