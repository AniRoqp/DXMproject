# SPDX-FileCopyrightText: 2027 AniRoqp
# SPDX-License-Identifier: LicenseRef-PolyForm-Strict-1.0.0
"""Writes THIRD-PARTY.txt: the libraries inside DXMproject.exe with their licenses.

    python tools/make_credits.py
"""

import json
import subprocess
from collections import defaultdict
from pathlib import Path

HERE = Path(__file__).parent.parent
TARGET = "x86_64-pc-windows-msvc"

run = subprocess.run(
    ["cargo", "metadata", "--format-version", "1", "--locked", "--filter-platform", TARGET],
    cwd=HERE, capture_output=True, check=True,
)
data = json.loads(run.stdout)
packages = {p["id"]: p for p in data["packages"]}
needs = {n["id"]: n["deps"] for n in data["resolve"]["nodes"]}

# What only helps to build or test is not in the program.
root = data["resolve"]["root"]
inside, todo = set(), [root]
while todo:
    for dep in needs[todo.pop()]:
        if dep["pkg"] not in inside and any(kind["kind"] is None for kind in dep["dep_kinds"]):
            inside.add(dep["pkg"])
            todo.append(dep["pkg"])

# Many libraries share the very same text, so each one is printed once.
users = defaultdict(list)
without = []
for p in sorted((packages[i] for i in inside), key=lambda p: (p["name"], p["version"])):
    name = f"{p['name']} {p['version']}"
    folder = Path(p["manifest_path"]).parent
    files = [f for f in sorted(folder.iterdir()) if f.is_file() and f.name.upper().startswith(("LICEN", "COPYING", "NOTICE", "COPYRIGHT", "UNLICENSE"))]
    for file in files:
        text = "\n".join(line.rstrip() for line in file.read_text(encoding="utf-8", errors="replace").splitlines()).strip()
        users[text].append(name)
    if not files:
        without.append(f"{name}: {p['license']}, {', '.join(p['authors']) or 'no author named'}, {p['repository'] or 'crates.io'}")

line = "=" * 100
parts = ["DXMproject.exe contains the libraries below. Their authors keep their rights; these are their terms."]
if without:
    parts.append("These name a license but come without its text:\n\n" + "\n".join(without))
for text, names in sorted(users.items(), key=lambda x: (-len(x[1]), x[1])):
    parts.append(f"{line}\n{', '.join(dict.fromkeys(names))}\n{line}\n\n{text}")
(HERE / "THIRD-PARTY.txt").write_text("\n\n\n".join(parts) + "\n", encoding="utf-8", newline="\n")
print(len(inside), "libraries,", len(users), "texts,", len(without), "without a text")
licenses = defaultdict(int)
for i in inside:
    licenses[packages[i]["license"]] += 1
for name, n in sorted(licenses.items(), key=lambda x: -x[1]):
    print(f"{n:5} {name}")
