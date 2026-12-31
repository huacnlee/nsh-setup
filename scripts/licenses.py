#!/usr/bin/env python3
"""Writes the licenses of the Rust crates that are linked into the programs.

    scripts/licenses.py <output file>
"""

import json
import pathlib
import subprocess
import sys

PROGRAMS = {"setup", "setup-ldr", "iss-compiler", "iscmplr"}
NAMES = ("LICENSE", "LICENCE", "COPYING", "NOTICE", "UNLICENSE", "COPYRIGHT")

metadata = json.loads(
    subprocess.run(
        ["cargo", "metadata", "--format-version", "1", "--locked"],
        check=True,
        stdout=subprocess.PIPE,
    ).stdout
)
packages = {package["id"]: package for package in metadata["packages"]}
nodes = {node["id"]: node for node in metadata["resolve"]["nodes"]}

# What the programs need, without what only tests and build scripts do.
rest = [id for id, package in packages.items() if package["name"] in PROGRAMS and package["source"] is None]
linked = set()
while rest:
    id = rest.pop()
    if id in linked:
        continue
    linked.add(id)
    for dependency in nodes[id]["deps"]:
        if any(kind["kind"] is None for kind in dependency["dep_kinds"]):
            rest.append(dependency["pkg"])

# Crates often share a text, which is written once.
crates, texts, missing = [], {}, []
for package in sorted((packages[id] for id in linked), key=lambda package: (package["name"], package["version"])):
    if package["source"] is None:
        continue
    name = f"{package['name']} {package['version']}"
    crates.append(f"{name}: {package['license'] or 'see its file'}, {package['repository'] or 'crates.io'}")
    directory = pathlib.Path(package["manifest_path"]).parent
    # Crates of a Git repository have their license at its root.
    places = [directory, directory.parent, directory.parent.parent] if package["source"].startswith("git+") else [directory]
    for place in places:
        files = sorted(file for file in place.iterdir() if file.is_file() and file.name.upper().startswith(NAMES))
        if files:
            break
    if not files:
        missing.append(name)
    for file in files:
        text = file.read_text(encoding="utf-8", errors="replace").replace("\r\n", "\n").strip()
        texts.setdefault(text, []).append(name)

line = "=" * 80
parts = ["The programs of nsh-setup contain these Rust crates:\n", "\n".join(crates)]
if missing:
    parts.append("\nThese come without a file. The licenses named above apply:\n\n" + "\n".join(missing))
for text, names in texts.items():
    parts.append(f"\n{line}\n{', '.join(names)}\n{line}\n\n{text}")
pathlib.Path(sys.argv[1]).write_text("\n".join(parts) + "\n", encoding="utf-8")
print(f"{len(crates)} crates, {len(texts)} texts, {len(missing)} without a file")
