"""Builds the tests as `cargo test` does, then runs the test binaries side by side, as cargo
runs them one after another. Prints only what fails, then how many passed.

  python3 -I scripts/test.py [cargo test's own arguments, such as -p <crate>]
"""
import json
import os
import re
import subprocess
import sys
from concurrent.futures import ThreadPoolExecutor

args = sys.argv[1:]
build = subprocess.run(
    ["cargo", "test", "--no-run", "--quiet", "--message-format=json-render-diagnostics", *args],
    stdout=subprocess.PIPE, text=True)
if build.returncode:
    sys.exit(build.returncode)
runs = []
for line in build.stdout.splitlines():
    message = json.loads(line)
    if message.get("executable") and message.get("profile", {}).get("test"):
        folder = os.path.dirname(message["manifest_path"])
        name = f"{os.path.basename(folder)} {message['target']['name']}"
        runs.append((name, [message["executable"], "--quiet"], folder))
# Only a library has doc tests, and cargo fails when every crate named is a program.
named = {b for a, b in zip(args, args[1:]) if a in ("-p", "--package")}
packages = json.loads(subprocess.run(
    ["cargo", "metadata", "--no-deps", "--format-version", "1"],
    stdout=subprocess.PIPE, text=True, check=True).stdout)["packages"]
if any("lib" in t["kind"] for p in packages if not named or p["name"] in named for t in p["targets"]):
    runs.append(("doc tests", ["cargo", "test", "--doc", "--quiet", *args], None))


def run(job):
    name, command, folder = job
    env = {**os.environ, "CARGO_MANIFEST_DIR": folder} if folder else None
    done = subprocess.run(command, cwd=folder, env=env, stdin=subprocess.DEVNULL,
                          stdout=subprocess.PIPE, stderr=subprocess.STDOUT, text=True)
    return name, done.returncode, done.stdout


passed, failed = 0, 0
# Each binary has threads of its own, so only some run at once.
with ThreadPoolExecutor(max(2, (os.cpu_count() or 4) // 2)) as pool:
    for name, code, out in pool.map(run, runs):
        passed += sum(int(n) for n in re.findall(r"^test result: .*?(\d+) passed", out, re.M))
        if code:
            failed += 1
            # From its first failure on: what's before it are the dots of those that passed.
            start = out.find("\nfailures:\n")
            print(f"--- {name}\n{out[max(start, 0):].strip()}")
print(f"{passed} passed")
sys.exit(1 if failed else 0)
