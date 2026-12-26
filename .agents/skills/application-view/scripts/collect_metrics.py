"""Measures the modules of a codebase, and which module calls which, for the application-view skill.

  python3 -I collect_metrics.py --repo <repo-root> --modules <modules.json>

`modules.json` names the modules by their files:

  {"sourceRoots": ["src"],
   "modules": [{"id": "app-shell", "name": "App Shell", "paths": ["src/app/app.ts", "src/shell"]}]}

Each path is a file or a folder, relative to the repo. A file in several modules' paths counts for
the longest one, for commits too: a module's leave out those that only touched modules nested in its
folders. A file's path also takes the tests beside it, such as `foo.spec.ts` for `foo.ts` and
`foo/tests.rs` for `foo.rs`. Commits made before a file moved count for the module holding its old
path, if any. Prints JSON. Which module calls which is read from relative JavaScript and
TypeScript imports only (`importsRead` counts them): for other languages, read the code instead.

Cognitive complexity is scored for each function, as SonarSource defines it, in Rust and Python only.
`if`, loops, `match`, and `except` add 1, and 1 more for each level they're nested in; `else`, `elif`,
each run of the same `&&` or `||`, and a jump to a label add 1. A function in another is scored by
itself, and a closure as part of its function; recursion isn't counted. Files in other languages are
counted in `cognitiveUnmeasuredFiles`, and a module with none measured gets null.
"""
import argparse
import ast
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
# SonarSource's usual limit for one function.
LIMIT = 15
RUST_TOKEN = re.compile(r"""(?P<skip>\s+|//[^\n]*|/\*.*?\*/)
    |(?P<text>\b(?:br|cr|r)(?P<hash>\#*)".*?"(?P=hash)|(?:\b[bc])?"(?:\\.|[^"\\])*"|b?'(?:\\[^\n]+?|[^'\\\n])')
    |(?P<label>'\w+)|(?P<word>(?:r\#)?\w+)|(?P<sign>&&|\|\||=>|->|.)""", re.S | re.X)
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


def is_test_beside(path, wanted):
    """Whether `path` holds the tests of the file `wanted`."""
    stem, kind = posixpath.splitext(wanted)
    return kind in CODE and TEST_FILE.search(path) is not None and path.startswith((stem + ".", stem + "/"))


def module_of(path, modules):
    """The id of the module with the longest path that holds `path`."""
    held = [(len(p), m["id"]) for m in modules for p in (q.rstrip("/") for q in m["paths"])
            if path == p or path.startswith(p + "/") or is_test_beside(path, p)]
    return max(held)[1] if held else None


def imported(path, wanted, files):
    """The file a relative import in `path` names, if it's one of `files`."""
    if not wanted.startswith("."):
        return None
    base = posixpath.normpath(posixpath.join(posixpath.dirname(path), wanted))
    ends = ("", ".ts", ".tsx", ".js", ".mjs", "/index.ts", "/index.js")
    return next((base + e for e in ends if base + e in files), None)


def git(repo, *args):
    """What a git command prints; nothing outside a git repo."""
    run = subprocess.run(["git", "-c", "core.quotePath=false", *args], cwd=repo,
                         capture_output=True, text=True, errors="replace", check=False)
    return run.stdout if run.returncode == 0 else ""


def commits_by_module(repo, roots, modules):
    """How many commits touched each module's own files."""
    counts, owners = {}, {}
    log = git(repo, "log", "--format=%x00", "--name-only", "--relative", "--", *roots)
    for commit in log.split("\0"):
        touched = set()
        for path in filter(None, commit.split("\n")):
            if path not in owners:
                owners[path] = module_of(path, modules)
            touched.add(owners[path])
        for module in touched - {None}:
            counts[module] = counts.get(module, 0) + 1
    return counts


def python_functions(text):
    """Each function in a Python file: its name, line, and score."""
    found = []
    functions = (ast.FunctionDef, ast.AsyncFunctionDef)

    def visit(node, nesting):
        if isinstance(node, (*functions, ast.ClassDef)):
            return 0
        score, deeper = 0, []
        if isinstance(node, ast.If):
            score, deeper = 1 + nesting, node.body
            rest = node.orelse
            while rest:
                score += 1
                # An `elif` is an `if` alone in the `else`, starting where this one does.
                if len(rest) == 1 and isinstance(rest[0], ast.If) and rest[0].col_offset == node.col_offset:
                    score += visit(rest[0].test, nesting) + sum(visit(n, nesting + 1) for n in rest[0].body)
                    rest = rest[0].orelse
                else:
                    score += sum(visit(n, nesting + 1) for n in rest)
                    rest = []
            return score + visit(node.test, nesting) + sum(visit(n, nesting + 1) for n in deeper)
        if isinstance(node, ast.IfExp):
            score, deeper = 1 + nesting, [node.body, node.orelse]
        elif isinstance(node, (ast.For, ast.AsyncFor, ast.While)):
            score, deeper = 1 + nesting + bool(node.orelse), node.body + node.orelse
        elif isinstance(node, ast.ExceptHandler):
            score, deeper = 1 + nesting, node.body
        elif isinstance(node, ast.Match):
            score, deeper = 1 + nesting, node.cases
        elif isinstance(node, ast.BoolOp):
            score = 1
        return score + sum(visit(n, nesting + (n in deeper)) for n in ast.iter_child_nodes(node))

    def find(node, owner):
        for child in ast.iter_child_nodes(node):
            if isinstance(child, functions):
                score = sum(visit(n, 0) for n in child.body)
                found.append({"name": owner + child.name, "line": child.lineno, "score": score})
            find(child, child.name + "." if isinstance(child, ast.ClassDef) else owner)

    find(ast.parse(text), "")
    return found


class RustFunctions:
    """Each function in a Rust file but its tests: its name, line, and score."""

    def __init__(self, text):
        self.tokens = []
        line = 1
        for m in RUST_TOKEN.finditer(text):
            if m.lastgroup != "skip" and not m["skip"]:
                self.tokens.append(("label" if m["label"] else "text" if m["text"] else "", m[0], line))
            line += m[0].count("\n")
        self.tokens.append(("", "", line))
        self.at, self.found = 0, []
        while self.word():
            self.item("")

    def word(self, ahead=0):
        kind, word, _ = self.tokens[min(self.at + ahead, len(self.tokens) - 1)]
        return word if not kind else kind + ":"

    def group(self):
        """Passes over a bracketed group, or one token."""
        depth = 0
        while self.word():
            depth += (self.word() in "([{") - (self.word() in ")]}")
            self.at += 1
            if depth <= 0:
                return

    def item(self, owner):
        """Passes over one token outside any function, or a whole function or block."""
        words = [self.word(n) for n in range(7)]
        if words[:3] == ["#", "[", "cfg"] and words[3:7] == ["(", "test", ")", "]"]:
            self.at += 7
            while self.word() not in ("{", ";", ""):
                self.group() if self.word() in "([" else self.skip()
            self.group()
        elif words[0] == "fn" and re.match(r"\w", words[1] or "."):
            self.function(owner)
        elif words[0] in ("impl", "trait"):
            name, depth = "", 0
            self.at += 1
            while self.word() not in ("{", ";", ""):
                word = self.word()
                depth += (word == "<") - (word == ">")
                if word == "where":
                    while self.word() not in ("{", ";", ""):
                        self.at += 1
                    break
                if depth == 0 and re.match(r"[A-Za-z]", word) and word != "for":
                    name = word
                self.at += 1
            if self.word() == "{":
                self.at += 1
                while self.word() not in ("}", ""):
                    self.item(name + "::")
                self.at += 1
        elif words[0] in "([" and words[0]:
            self.group()
        else:
            self.at += 1

    def skip(self):
        self.at += 1

    def function(self, owner):
        name, line = self.word(1), self.tokens[self.at][2]
        while self.word() not in ("{", ";", ""):
            self.group() if self.word() in "([" else self.skip()
        if self.word() == "{":
            score = self.block(0)
            self.found.append({"name": owner + name.removeprefix("r#"), "line": line, "score": score})

    def is_logical(self):
        """Whether the token here is an and or an or, not a `&&` reference or a closure's `||`."""
        kind, before, _ = self.tokens[self.at - 1]
        ends_value = kind or before in (")", "]", "}", "?") or (
            re.match(r"\w", before) and before not in ("move", "return", "else", "in", "for", "if", "match"))
        return self.word() in ("&&", "||") and bool(ends_value)

    def block(self, nesting):
        """The score of the bracketed group here, passing over it."""
        self.at += 1
        score, last = 0, None
        while self.word() not in (")", "]", "}", ""):
            word = self.word()
            if word in ("impl", "trait") and self.tokens[self.at - 1][1] in ("{", "}", ";"):
                self.item("")
            elif word == "fn" and re.match(r"\w", self.word(1) or "."):
                self.function("")
            elif word in ("if", "match", "for", "while", "loop") and self.word(1) != "<":
                score += self.branch(nesting)
                last = None
            elif word == "else":
                # A `let … else`: an `if`'s own is passed over with it.
                self.at += 1
                score += 1 + self.block(nesting + 1)
            elif self.is_logical():
                score += word != last
                last = word
                self.at += 1
            elif word in ("(", "[", "{"):
                score += self.block(nesting)
                last = None if word == "{" else last
            else:
                if word in ("break", "continue") and self.word(1) == "label:" and self.word(2) != ":":
                    score += 1
                if word in (";", ",", "=>", "="):
                    last = None
                self.at += 1
        self.at += 1
        return score

    def branch(self, nesting):
        """The score of an `if`, `match`, or loop, with any `else`s, passing over it."""
        word = self.word()
        score, last = 1 + nesting, None
        while True:
            self.at += 1
            # What it tests, up to its block; a `match` arm's guard is only its `&&` and `||`.
            while self.word() not in ("{", "=>", ")", "]", "}", ""):
                if self.is_logical():
                    score += self.word() != last
                    last = self.word()
                if self.word() == "let" or self.tokens[self.at - 1][1] == "for":
                    # A pattern, whose braces aren't the block.
                    while self.word() not in ("=", "in", ""):
                        self.group()
                elif self.word() in ("(", "["):
                    score += self.block(nesting)
                else:
                    self.at += 1
            if self.word() != "{":
                return score - 1 - nesting
            score += self.block(nesting + 1)
            if word != "if" or self.word() != "else":
                return score
            score, last = score + 1, None
            self.at += 1
            if self.word() != "if":
                return score + self.block(nesting + 1)


def functions_in(path, text):
    """Each function in a file and its score, or None for a language that isn't measured."""
    kind = os.path.splitext(path)[1].lower()
    if kind == ".rs":
        return RustFunctions(text).found
    if kind == ".py":
        try:
            return python_functions(text)
        except SyntaxError:
            return None
    return None


def cognitive(s):
    """A module's cognitive complexity, its worst functions first."""
    functions, measured = s.pop("functions"), s.pop("measured")
    worst = sorted(functions, key=lambda f: -f["score"])
    return {
        "functions": len(functions) if measured else None,
        "maxCognitive": (worst[0]["score"] if worst else 0) if measured else None,
        "functionsOverLimit": sum(f["score"] > LIMIT for f in functions) if measured else None,
        "worstFunctions": [f for f in worst[:3] if f["score"]],
        "cognitiveUnmeasuredFiles": s.pop("unmeasured"),
    }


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
    stats = {m["id"]: {"files": 0, "loc": 0, "maxFileLines": 0, "maxFile": "", "functions": [], "measured": 0,
                       "unmeasured": 0, "testFiles": 0, "testCases": 0, "calls": set(), "calledBy": set()} for m in modules}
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
            functions = functions_in(path, text)
            s["measured" if functions is not None else "unmeasured"] += 1
            s["functions"] += [{**f, "file": path} for f in functions or []]
        if kind in SCRIPT:
            for a, b in IMPORT.findall(text):
                target = imported(path, a or b, files)
                imports += target is not None
                if target and owner[target] not in (None, module):
                    s["calls"].add(owner[target])
                    stats[owner[target]]["calledBy"].add(module)
    total = int(git(repo, "rev-list", "--count", "HEAD", "--", ".") or 0)
    touched = commits_by_module(repo, config.get("sourceRoots", ["src"]), modules)
    out = []
    for m in modules:
        s = stats[m["id"]]
        count = touched.get(m["id"], 0)
        complexity = cognitive(s)
        out.append({
            "id": m["id"], "name": m["name"], **s, **complexity,
            "avgFileLines": round(s["loc"] / s["files"]) if s["files"] else 0,
            "commits": count, "commitShare": round(count / total * 100) if total else 0,
            "fanIn": len(s["calledBy"]), "fanOut": len(s["calls"]),
            "calledBy": sorted(s["calledBy"]), "calls": sorted(s["calls"]),
        })
    keys = ("files", "loc", "functions", "functionsOverLimit", "testFiles", "testCases")
    print(json.dumps({
        "repo": os.path.basename(repo), "totalCommits": total, "importsRead": imports, "cognitiveLimit": LIMIT,
        "totals": {k: sum(m[k] or 0 for m in out) for k in keys},
        "unmatchedCount": len(unmatched), "unmatched": unmatched[:20], "modules": out,
    }, indent=2, ensure_ascii=False))


if __name__ == "__main__":
    main()
