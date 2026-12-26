"""Measures the modules of a codebase, and which module calls which, for the application-view skill.

  python3 -I collect_metrics.py --repo <repo-root> --modules <modules.json>

`modules.json` names the modules by their files:

  {"sourceRoots": ["src"],
   "modules": [{"id": "app-shell", "name": "App Shell", "paths": ["src/app/app.ts", "src/shell"]}]}

Each path is a file or a folder, relative to the repo. A file in several modules' paths counts for
the longest one. Prints JSON. Which module calls which is read from relative JavaScript and
TypeScript imports only (`importsRead` counts them): for other languages, read the code instead.
"""
import argparse
import json
import os
import posixpath
import re
import subprocess

SCRIPT = {".ts", ".tsx", ".js", ".jsx", ".mjs", ".cjs"}
LOGIC = SCRIPT | {".py", ".java", ".kt", ".go", ".rs", ".cs", ".rb", ".php"}
CODE = LOGIC | {".html", ".scss", ".css", ".sql"}
SKIP = {"node_modules", "dist", ".git", ".angular", "build", "target", "vendor"}

TEST_FILE = re.compile(r"(?:\.spec|\.test|_test|Test|Spec)\.[a-z]+$|(?:^|/)tests?\.rs$|(?:^|/)test_\w+\.py$")
TEST_SUPPORT = re.compile(r"\.test-helpers\.ts$|(?:^|/)(?:__tests__|tests|fixtures)/")
TEST_CASE = re.compile(r"\b(?:it|test)\s*\(|@Test\b|\bfunc\s+Test\w+|\bdef\s+test_\w+|#\[(?:\w+::)?test\]")
QUIET = re.compile(r"""/\*.*?\*/|//[^\n]*|(["'`])(?:\\.|(?!\1)[^\\\n])*\1""", re.S)
BRANCH = re.compile(r"\b(?:if|for|while|case|catch|elif|except)\b|\?\?|\|\||&&|\?[^.?:]")
IMPORT = re.compile(r"""(?:import|export)\s+(?:[^'"]*?\s+from\s+)?['"]([^'"]+)['"]"""
                    r"""|(?:import|require)\(\s*['"]([^'"]+)['"]\s*\)""")


def code_files(repo, root):
    """The code files in `root`, relative to `repo`."""
    start = os.path.join(repo, root)
    if os.path.isfile(start):
        return [root]
    found = []
    for folder, folders, names in os.walk(start):
        folders[:] = sorted(f for f in folders if f not in SKIP)
        found += [os.path.relpath(os.path.join(folder, n), repo).replace(os.sep, "/")
                  for n in sorted(names) if os.path.splitext(n)[1].lower() in CODE]
    return found


def module_of(path, modules):
    """The id of the module with the longest path that holds `path`."""
    held = [(len(p), m["id"]) for m in modules for p in (q.rstrip("/") for q in m["paths"])
            if path == p or path.startswith(p + "/")]
    return max(held)[1] if held else None


def imported(path, wanted, files):
    """The file a relative import in `path` names, if it's one of `files`."""
    if not wanted.startswith("."):
        return None
    base = posixpath.normpath(posixpath.join(posixpath.dirname(path), wanted))
    ends = ("", ".ts", ".tsx", ".js", ".mjs", "/index.ts", "/index.js")
    return next((base + e for e in ends if base + e in files), None)


def commits(repo, paths):
    """How many commits touch `paths`; none outside a git repo."""
    if not paths:
        return 0
    run = subprocess.run(["git", "rev-list", "--count", "HEAD", "--", *paths], cwd=repo,
                         capture_output=True, text=True, check=False)
    return int(run.stdout) if run.returncode == 0 else 0


def main():
    parser = argparse.ArgumentParser(description=__doc__.split("\n")[0])
    parser.add_argument("--repo", default=".")
    parser.add_argument("--modules", required=True)
    args = parser.parse_args()
    repo = os.path.abspath(args.repo)
    with open(args.modules, encoding="utf-8") as f:
        config = json.load(f)
    modules = config["modules"]
    files = dict.fromkeys(f for root in config.get("sourceRoots", ["src"]) for f in code_files(repo, root))
    stats = {m["id"]: {"files": 0, "loc": 0, "maxFileLines": 0, "maxFile": "", "logic": 0, "complexity": 0,
                       "testFiles": 0, "testCases": 0, "calls": set(), "calledBy": set()} for m in modules}
    owner = {f: module_of(f, modules) for f in files}
    unmatched, imports = [], 0
    for path, module in owner.items():
        is_test = TEST_FILE.search(path) is not None
        if module is None:
            if not is_test and not TEST_SUPPORT.search(path):
                unmatched.append(path)
            continue
        with open(os.path.join(repo, path), encoding="utf-8", errors="replace") as f:
            text = f.read()
        s = stats[module]
        if is_test:
            s["testFiles"] += 1
        # Rust keeps small tests in the file they test.
        s["testCases"] += len(TEST_CASE.findall(text)) if is_test or path.endswith(".rs") else 0
        if is_test or TEST_SUPPORT.search(path):
            continue
        lines = len(text.splitlines())
        s["files"] += 1
        s["loc"] += lines
        if lines > s["maxFileLines"]:
            s["maxFileLines"], s["maxFile"] = lines, path
        kind = os.path.splitext(path)[1].lower()
        if kind in LOGIC:
            s["logic"] += 1
            s["complexity"] += 1 + len(BRANCH.findall(QUIET.sub('""', text)))
        if kind in SCRIPT:
            for a, b in IMPORT.findall(text):
                target = imported(path, a or b, files)
                imports += target is not None
                if target and owner[target] not in (None, module):
                    s["calls"].add(owner[target])
                    stats[owner[target]]["calledBy"].add(module)
    total = commits(repo, ["."])
    out = []
    for m in modules:
        s = stats[m["id"]]
        touched = commits(repo, [p for p in m["paths"] if os.path.exists(os.path.join(repo, p))])
        logic = s.pop("logic")
        out.append({
            "id": m["id"], "name": m["name"], **s,
            "avgFileLines": round(s["loc"] / s["files"]) if s["files"] else 0,
            "avgComplexity": round(s["complexity"] / logic) if logic else 0,
            "commits": touched, "commitShare": round(touched / total * 100) if total else 0,
            "fanIn": len(s["calledBy"]), "fanOut": len(s["calls"]),
            "calledBy": sorted(s["calledBy"]), "calls": sorted(s["calls"]),
        })
    keys = ("files", "loc", "complexity", "testFiles", "testCases")
    print(json.dumps({
        "repo": os.path.basename(repo), "totalCommits": total, "importsRead": imports,
        "totals": {k: sum(m[k] for m in out) for k in keys},
        "unmatchedCount": len(unmatched), "unmatched": unmatched[:20], "modules": out,
    }, indent=2, ensure_ascii=False))


if __name__ == "__main__":
    main()
