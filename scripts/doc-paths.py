"""Fails when a doc names a source file that isn't there, for scripts/check.sh.

  python3 -I scripts/doc-paths.py

It reads the names in backticks, such as `editor/canvas.rs` or `dsl/{parse,write}.rs`, in
AGENTS.md, docs/, and the skills, and the files that links go to. A name matches any file whose
path ends with it. History, such as docs/diagrams/done.md, may name what's gone.
"""
import os
import re
import subprocess
import sys

HISTORY = {"docs/diagrams/done.md", "docs/prototype-sync-log.md"}
os.chdir(os.path.dirname(os.path.dirname(os.path.abspath(__file__))))
files = subprocess.run(["git", "ls-files", "-co", "--exclude-standard"], check=True,
                       capture_output=True, text=True).stdout.splitlines()
files = [f for f in files if os.path.exists(f)]
ends = {"/".join(f.split("/")[i:]) for f in files for i in range(f.count("/") + 1)}


def spelled_out(name):
    m = re.search(r"\{([^{}]*)\}", name)
    if not m:
        return [name]
    return [n for part in m[1].split(",")
            for n in spelled_out(name[:m.start()] + part.strip() + name[m.end():])]


wrong = []
for doc in files:
    if not doc.endswith(".md") or doc in HISTORY or not doc.startswith(("AGENTS", "docs/", ".agents/")):
        continue
    for number, line in enumerate(open(doc, encoding="utf-8"), 1):
        for name in re.findall(r"`([\w./{},-]+\.(?:rs|py|sh))`", line):
            for n in spelled_out(name):
                if not n.startswith("..") and n not in ends:
                    wrong.append(f"{doc}:{number}: there's no {n}")
        for link in re.findall(r"\]\(([^)#:\s]+)(?:#[^)]*)?\)", line):
            if not os.path.exists(os.path.join(os.path.dirname(doc), link)):
                wrong.append(f"{doc}:{number}: the link to {link} goes nowhere")
print("\n".join(wrong), end="\n" if wrong else "")
sys.exit(bool(wrong))
