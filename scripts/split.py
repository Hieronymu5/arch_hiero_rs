"""Moves items and methods of a Rust file to modules under it, with the imports each side needs.

  python3 -I scripts/split.py <file.rs> <crate> <module>:<name>,<name>...:<doc> ...

Each name is an item of the file, whose own `impl`s go with it, or a method of an `impl` in it,
which goes to an `impl` block of its own. They go to `<file>/<module>.rs`, with `doc` as its
module doc, or to the end of that file when it's there already. What the rest still uses becomes
`pub(super)`, and what was `pub` is re-exported, so no caller changes. List the names with
scripts/outline.py.

  python3 -I scripts/split.py --fix <crate> <file.rs> <module.rs>...    only what follows

Then it runs clippy on `crate` to make visible what's still private, drops imports and visibility
that aren't needed, and prints what's left to fix by hand. Read the result, and check it with
`scripts/check.sh --changed`.
"""
import glob
import json
import os
import re
import subprocess
import sys

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
from outline import items  # noqa: E402

# Strings, then comments, as they come: either can hold what starts the other.
QUIET = re.compile(r"""'"'|"(?:\\.|[^"\\])*"|//[^\n]*""")
code = lambda t: QUIET.sub(lambda m: "" if m[0].startswith("/") else '""', t)
has = lambda n, t: re.search(rf"\b{re.escape(n)}\b", t) is not None
def flatten(tree, pre=""):
    tree = tree.strip(); out = []
    m = re.match(r"^((?:\w+::)*)\{(.*)\}$", tree, re.S)
    if m:
        depth = 0; cur = ""; parts = []
        for ch in m[2]:
            if ch == "," and depth == 0: parts.append(cur); cur = ""; continue
            depth += ch == "{"; depth -= ch == "}"; cur += ch
        parts.append(cur)
        for p in parts:
            if p.strip(): out += flatten(p, pre + m[1])
        return out
    return [(pre + tree)]
def bound(path):
    if " as " in path: return path.split(" as ")[1].strip()
    last = path.split("::")[-1]
    return path.split("::")[-2] if last == "self" else last
def render(paths):
    groups = {}
    for p in sorted(set(paths)):
        base, _, last = p.rpartition("::")
        groups.setdefault(base, []).append(last)
    blocks = {0: [], 1: [], 2: []}
    for base, names in sorted(groups.items()):
        root = (base or names[0]).split("::")[0]
        k = 0 if root == "std" else 2 if root in ("crate", "super", "self") else 1
        s = (base + "::" if base else "")
        if names == ["self"]: blocks[k].append(f"use {base};")
        else: blocks[k].append(f"use {s}{names[0]};" if len(names) == 1 else f"use {s}{{{', '.join(names)}}};")
    return "\n\n".join("\n".join(b) for b in blocks.values() if b)
def vis(block, ind=0):
    """The block's own item made pub(super), if it's private."""
    L = block.split("\n")
    for i, l in enumerate(L):
        b = l[ind:]
        if l.startswith(" " * ind) and re.match(r"(const |static |fn |struct |enum |type |unsafe |trait )", b): L[i] = " " * ind + "pub(super) " + b; break
        if l.startswith(" " * ind) and b.startswith("pub"): break
    return "\n".join(L)
def without_uses(text, gone):
    """`text` without its imports of the paths in `gone`, which it now declares itself."""
    L = text.split("\n")
    for n, s, e in reversed(items(L)):
        if not n.startswith("use "): continue
        m = re.search(r"use (.*);", "\n".join(L[s:e]), re.S)
        paths = flatten(re.sub(r"\s+", " ", m[1]))
        if gone & set(paths): L[s:e] = render([p for p in paths if p not in gone]).split("\n")
    return "\n".join(L)
def split(src, folder, plan, append=()):
    text = open(src).read(); L = text.split("\n"); its = items(L)
    uses = [(s, e) for n, s, e in its if n.startswith("use ") and not re.search(r"(?m)^pub", "\n".join(L[s:e]))]
    imports = {}
    for s, e in uses:
        body = re.sub(r"(?m)^\s*//.*$", "", "\n".join(L[s:e])); m = re.search(r"use (.*);", body, re.S)
        for p in flatten(re.sub(r"\s+", " ", m[1])): imports[bound(p)] = p
    folder_mods = {re.search(r"mod (\w+)", "\n".join(L[s:e]))[1] for n, s, e in its
                   if re.search(r"(?m)^(pub(\([a-z ]+\))? )?mod \w+;", "\n".join(L[s:e]))}
    def down(path):
        """An import of the source's, as a module under it writes it."""
        root = path.split("::")[0]
        return "super::" + path if root in folder_mods or root in ("super", "self") else path
    def deeper(t):
        t = re.sub(r"(?<![\w:])super::", "super::super::", t)
        return re.sub(rf"(?<![\w:.])({'|'.join(folder_mods)})::", r"super::\1::", t) if folder_mods else t
    where = {}; pubs = {}; cutl = set(); chunks = {}
    tops = {}
    for n, s, e in its: tops.setdefault(n, []).append((s, e))
    impls = [(n, s, e) for n, s, e in its if n.startswith("impl ")]
    for mod, spec in plan.items():
        ch = []
        for name in spec.get("items", []):
            assert name in tops, (src, name, list(tops))
            for s, e in tops[name]:
                ch.append([0, name, "\n".join(L[s:e])]); cutl.update(range(s, e))
            # its own impls go with it
            for n, s, e in impls:
                if re.match(rf"impl(?:<[^>]*>)? (?:.* for )?{name}\b(?:<.*>)? \{{", n) and not (set(range(s, e)) & cutl):
                    ch.append([0, n, "\n".join(L[s:e])]); cutl.update(range(s, e))
            where[name] = mod
            pubs[name] = bool(re.search(rf"(?m)^pub (?:const fn|fn|struct|enum|const|static|type|trait) {name}\b", ch and "\n".join(c[2] for c in ch if c[1] == name)))
        by = {}
        for name in spec.get("methods", []):
            hit = [(n, a, b) for n, s, e in impls for m, a, b in items(L, 4, s + 1, e - 1) if m == name]
            assert len(hit) == 1, (name, hit)
            n, a, b = hit[0]; by.setdefault(n, []).append([name, "\n".join(L[a:b])]); cutl.update(range(a, b))
        chunks[mod] = (ch, by)
    rest_lines = [l for i, l in enumerate(L) if i not in cutl]
    rest = "\n".join(rest_lines)
    rest = re.sub(r"(?m)^impl[^\n]*\{\n\s*\}\n?", "", rest)
    others = {p: open(p).read() for p in glob.glob(folder + "/*.rs") if not p.endswith("tests.rs") and os.path.abspath(p) != os.path.abspath(src)}
    alltext = {m: code("\n".join(c[2] for c in ch) + "\n".join(t for v in by.values() for _, t in v)) for m, (ch, by) in chunks.items()}
    rc = code(rest)
    def outside(name, mod): return has(name, rc) or any(has(name, t) for m, t in alltext.items() if m != mod) or any(has(name, code(t)) for t in others.values())
    local = {n for n in tops if not n.startswith(("impl ", "use ")) and n not in where and n not in ("tests",)}
    tests = folder + "/tests.rs"; tt = open(tests).read() if os.path.exists(tests) else ""
    for mod, (ch, by) in chunks.items():
        body = []
        for _, name, t in ch: body.append(vis(t) if name in where and (outside(name, mod) or has(name, tt)) else t)
        for n, ms in by.items(): body.append(n if False else n.rstrip() + "\n" + "\n\n".join(vis(t, 4) if outside(m, mod) or has(m, tt) else t for m, t in ms) + "\n}")
        need = [down(p).replace("super::self::", "super::") for n, p in imports.items() if has(n, alltext[mod])]
        need += [f"super::{n}" for n in local if has(n, alltext[mod]) and L[tops[n][0][0]:] and not re.match(r"\s*(pub )?mod ", "\n".join(L[tops[n][0][0]:tops[n][0][1]]))]
        need += [f"super::{where[n]}::{n}" for n in where if where[n] != mod and has(n, alltext[mod])]
        # the type of a moved method's impl
        for n in by:
            for w in re.findall(r"\w+", n[5:]):
                if w in imports: need.append(down(imports[w]))
                elif w in local: need.append(f"super::{w}")
                elif w in where and where[w] != mod: need.append(f"super::{where[w]}::{w}")
        out = f"{folder}/{mod}.rs"; new = deeper("\n\n".join(b.strip("\n") for b in body))
        if mod in append:
            old = without_uses(open(out).read(), {f"super::{n}" for n in where if where[n] == mod}); u = [(s, e) for n, s, e in items(old.split("\n")) if n.startswith("use ")]
            ol = old.split("\n"); have = set()
            for s, e in u:
                m = re.search(r"use (.*);", "\n".join(ol[s:e]), re.S)
                have |= {bound(p) for p in flatten(re.sub(r"\s+", " ", m[1]))}
            need = [p for p in need if bound(p) not in have and p != f"super::{mod}"]
            at = u[-1][1] if u else 0
            top = ol[:at] + render(need).split("\n")
            # What's declared goes above what's there, and methods below it.
            if by: new = "\n".join(top + ol[at:]).rstrip() + "\n\n" + new
            else: new = "\n".join(top) + "\n\n" + new + "\n\n" + "\n".join(ol[at:]).strip("\n")
            open(out, "w").write(new + "\n")
        else:
            assert not os.path.exists(out), out; os.makedirs(folder, exist_ok=True)
            open(out, "w").write("\n".join("//! " + d for d in plan[mod]["doc"].split("\n")) + "\n\n" + render(need) + "\n\n" + new + "\n")
    # the source: imports still used, by it or through it, and the moved names
    supers = " ".join(re.findall(r"use super::(?:\{[^}]*\}|\w+)", "\n".join(others.values())))
    b2 = code(re.sub(r"(?ms)^use .*?;$", "", rest))
    keep = [p for n, p in imports.items() if has(n, b2) or has(n, supers)]
    dropped = {n: p for n, p in imports.items() if p not in keep}
    pubuse = {}; privuse = {}
    for n, m in where.items():
        if pubs[n]: pubuse.setdefault(m, []).append(n)
        elif has(n, b2) or has(n, supers): privuse.setdefault(m, []).append(n)
    if dropped or True:
        rl = rest.split("\n"); ru = [(s, e) for n, s, e in items(rl) if n.startswith("use ") and not re.search(r"(?m)^pub", "\n".join(rl[s:e]))]
        first = ru[0][0]
        for s, e in reversed(ru): del rl[s:e]
        mods = [f"mod {m};" for m in plan if m not in append]
        pu = [f"pub use {m}::" + (v[0] if len(v) == 1 else "{" + ", ".join(sorted(v)) + "}") + ";" for m, v in sorted(pubuse.items())]
        pr = [f"use {m}::" + (v[0] if len(v) == 1 else "{" + ", ".join(sorted(v)) + "}") + ";" for m, v in sorted(privuse.items())]
        rl[first:first] = [render(keep), "", *mods, "", *pu, *pr, ""]
        rest = "\n".join(rl)
    open(src, "w").write(re.sub(r"\n{3,}", "\n\n", rest))
    if tt:
        add = [p for n, p in dropped.items() if has(n, code(tt)) and not re.search(rf"use [^;]*\b{n}\b", tt)]
        add += [f"super::{where[n]}::{n}" for n in where if not pubs[n] and n not in sum(privuse.values(), []) and has(n, code(tt))]
        if add: open(tests, "w").write(tt.replace("use super::*;\n", render(add) + "\nuse super::*;\n", 1))


def clippy(crate, *more):
    run = subprocess.run(["cargo", "clippy", "-q", "-p", crate, "--all-targets",
                          "--message-format=json", *more], capture_output=True, text=True)
    out = [json.loads(l) for l in run.stdout.splitlines() if l.startswith("{")]
    return [m["message"] for m in out if m.get("reason") == "compiler-message"]


def show(files, crate):
    """Makes what the compiler finds private in the moved code visible to the rest."""
    for _ in range(6):
        changed = False
        for m in clippy(crate):
            text = m["message"]
            # A trait used only by its methods, which nothing in the code names.
            for hint in m["children"]:
                for span in hint["spans"]:
                    use = (span["suggested_replacement"] or "").strip()
                    if "in scope" not in hint["message"] or not use.startswith("use "):
                        continue
                    old = open(span["file_name"], encoding="utf-8").read()
                    if span["file_name"] in files and use not in old:
                        new = re.sub(r"(?m)^use ", f"{use}\nuse ", old, count=1)
                        open(span["file_name"], "w", encoding="utf-8").write(new)
                        changed = True
            names = re.findall(r"`([^`]+)`", text)
            if "private" not in text or not names:
                continue
            fields = names[:-1] if text.startswith("field") else names[:1]
            for f in files:
                old = new = open(f, encoding="utf-8").read()
                for n in fields:
                    n = re.escape(n.split("::")[-1])
                    if text.startswith("field"):
                        owner = names[-1].split("::")[-1]
                        body = re.search(rf"(?ms)^(pub(\([a-z]+\))? )?struct {owner}\b.*?(^\}}|;)$", new)
                        if body and n == "0":
                            part = re.sub(r"\((?!pub|super)", "(pub(super) ", body[0], count=1)
                        elif body:
                            part = re.sub(rf"(?m)^    {n}: ", f"    pub(super) {n}: ", body[0])
                        else:
                            continue
                        new = new.replace(body[0], part)
                    else:
                        new = re.sub(rf"(?m)^( *)((?:const )?fn|struct|enum|const|static|type) {n}\b",
                                     rf"\1pub(super) \2 {n}", new)
                if new != old:
                    open(f, "w", encoding="utf-8").write(new)
                    changed = True
        if not changed:
            return


def hide(files, near):
    """Makes an item private again when no other file names it as this module's."""
    for f in files:
        mod = os.path.basename(f)[:-3]
        used = set()
        for other in near:
            if other == f or not os.path.exists(other):
                continue
            text = open(other, encoding="utf-8").read()
            for tree in re.findall(r"(?ms)^\s*(?:pub(?:\([a-z]+\))? )?use (.*?);", text):
                for path in flatten(re.sub(r"\s+", " ", tree)):
                    parts = path.split(" as ")[0].split("::")
                    if mod in parts or parts[-1] == "*":
                        used.add(parts[-1])
            used |= set(re.findall(rf"\b{mod}::(\w+)", text))
        text = open(f, encoding="utf-8").read()
        if "*" not in used:
            text = re.sub(r"(?m)^pub\(super\) ((?:const )?fn|const|static) (\w+)",
                          lambda m: m[0] if m[2] in used else f"{m[1]} {m[2]}", text)
        rest = "".join(open(o, encoding="utf-8").read() for o in near if o != f and os.path.exists(o))
        text = re.sub(r"(?m)^    pub\(super\) ((?:const )?fn) (\w+)",
                      lambda m: m[0] if re.search(rf"\b{m[2]}\b", rest) else f"    {m[1]} {m[2]}", text)
        open(f, "w", encoding="utf-8").write(text)


def finish(crate, src, files):
    """Fixes up what's been moved, and prints what the compiler still says."""
    subprocess.run(["cargo", "fmt", "--all"], check=True)
    show([src, *files], crate)
    fix = ["--fix", "--allow-dirty", "--allow-staged"]
    clippy(crate, *fix)
    hide(files, [src, *glob.glob(os.path.dirname(files[0]) + "/**/*.rs", recursive=True)])
    show([src, *files], crate)
    clippy(crate, *fix)
    subprocess.run(["cargo", "fmt", "--all"], check=True)
    left = {m["rendered"] for m in clippy(crate) if m["level"] in ("error", "warning") and m["spans"]}
    print("".join(sorted(left)), end="")
    for f in [src, *files]:
        print(sum(1 for _ in open(f, encoding="utf-8")), f)


def main():
    if len(sys.argv) < 4:
        sys.exit(__doc__)
    if sys.argv[1] == "--fix":
        finish(sys.argv[2], sys.argv[3], sys.argv[4:])
        return
    src, crate = sys.argv[1:3]
    folder = os.path.dirname(src) if os.path.basename(src) in ("mod.rs", "lib.rs", "main.rs") else src[:-3]
    lines = open(src, encoding="utf-8").read().split("\n")
    tops = {n for n, _, _ in items(lines)}
    plan, append = {}, []
    for arg in sys.argv[3:]:
        mod, names, doc = arg.split(":", 2)
        names = [n for n in names.split(",") if n]
        plan[mod] = {"doc": doc, "items": [n for n in names if n in tops],
                     "methods": [n for n in names if n not in tops]}
        if os.path.exists(f"{folder}/{mod}.rs"):
            append.append(mod)
    split(src, folder, plan, append)
    finish(crate, src, [f"{folder}/{m}.rs" for m in plan])


if __name__ == "__main__":
    main()
