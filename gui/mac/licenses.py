"""Prints the licenses of the libraries inside the Mac app, for its bundle."""
import collections
import json
import os
import subprocess

MIT = """Permission is hereby granted, free of charge, to any person obtaining a copy
of this software and associated documentation files (the "Software"), to deal
in the Software without restriction, including without limitation the rights
to use, copy, modify, merge, publish, distribute, sublicense, and/or sell
copies of the Software, and to permit persons to whom the Software is
furnished to do so, subject to the following conditions:

The above copyright notice and this permission notice shall be included in all
copies or substantial portions of the Software.

THE SOFTWARE IS PROVIDED "AS IS", WITHOUT WARRANTY OF ANY KIND, EXPRESS OR
IMPLIED, INCLUDING BUT NOT LIMITED TO THE WARRANTIES OF MERCHANTABILITY,
FITNESS FOR A PARTICULAR PURPOSE AND NONINFRINGEMENT. IN NO EVENT SHALL THE
AUTHORS OR COPYRIGHT HOLDERS BE LIABLE FOR ANY CLAIM, DAMAGES OR OTHER
LIABILITY, WHETHER IN AN ACTION OF CONTRACT, TORT OR OTHERWISE, ARISING FROM,
OUT OF OR IN CONNECTION WITH THE SOFTWARE OR THE USE OR OTHER DEALINGS IN THE
SOFTWARE."""

here = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))
out = subprocess.run(
    ["cargo", "metadata", "--locked", "--format-version", "1", "--filter-platform", "aarch64-apple-darwin"],
    cwd=here, check=True, capture_output=True, text=True).stdout
meta = json.loads(out)
packages = {p["id"]: p for p in meta["packages"]}
nodes = {n["id"]: n for n in meta["resolve"]["nodes"]}

# what is linked in, not what is only used to build or test
seen, todo = set(), [meta["resolve"]["root"]]
while todo:
    at = todo.pop()
    if at not in seen:
        seen.add(at)
        todo += [d["pkg"] for d in nodes[at]["deps"] if any(k["kind"] is None for k in d["dep_kinds"])]

texts = collections.defaultdict(list)
for p in (packages[i] for i in seen):
    if p["name"] in ("guion", "guion-mac"):
        continue
    home = os.path.dirname(p["manifest_path"])
    files = sorted(f for f in os.listdir(home) if f.upper().startswith(("LICENSE", "LICENCE", "COPYING", "NOTICE")))
    files = [f for f in files if os.path.isfile(os.path.join(home, f))]
    # one license of a choice is enough, and MIT is the shortest
    mit = [f for f in files if "MIT" in f.upper()]
    if mit and " AND " not in p["license"]:
        files = mit
    text = "\n\n".join(open(os.path.join(home, f), encoding="utf-8").read().strip() for f in files)
    if not text:
        if "MIT" not in p["license"]:
            raise SystemExit(f"no license text for {p['name']}")
        text = f"Copyright (c) {', '.join(p['authors']) or 'the ' + p['name'] + ' authors'}\n\n{MIT}"
    texts[text].append(f"{p['name']} {p['version']} ({p['license']})")

print("Guion is free software under the GNU General Public License, version 3 or")
print("later: see LICENSE. It contains these libraries and the IBM Plex Mono font.")
font = open(os.path.join(here, "fonts/OFL.txt"), encoding="utf-8").read().strip()
for text, names in sorted([(font, ["IBM Plex Mono (OFL-1.1)"]), *texts.items()], key=lambda t: sorted(t[1])):
    print("\n" + "-" * 72 + "\n" + "\n".join(sorted(names)) + "\n\n" + text)
