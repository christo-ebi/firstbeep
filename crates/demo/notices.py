#!/usr/bin/env python3
"""Writes the licences of everything that is part of the demo. Most of them ask to
be passed on together with the program."""
import json
import pathlib
import subprocess

TARGET = "wasm32-unknown-unknown"
PARTS = ("firstbeep-ui", "firstbeep-demo")
NAMES = ("license", "licence", "copying", "notice", "unlicense", "copyright")
ROOT = pathlib.Path(__file__).resolve().parents[2]


def main():
    command = ["cargo", "metadata", "--format-version", "1", "--filter-platform", TARGET]
    data = json.loads(subprocess.run(command, cwd=ROOT, check=True, capture_output=True).stdout)
    packages = {package["id"]: package for package in data["packages"]}
    nodes = {node["id"]: node for node in data["resolve"]["nodes"]}
    todo = [id for id, package in packages.items() if package["name"] in PARTS]
    found = set()
    while todo:
        id = todo.pop()
        if id in found:
            continue
        found.add(id)
        # Only what ends up in the program, not what builds or tests it.
        todo += [d["pkg"] for d in nodes[id]["deps"] if any(kind["kind"] is None for kind in d["dep_kinds"])]

    print("FirstBeep is free software under the GNU Affero General Public License, version 3: see /LICENSE.txt\n")
    print("It contains the following work of others.\n")
    print("The fonts Geist and Geist Mono\n")
    print((ROOT / "crates/ui/fonts/OFL-LICENSE.txt").read_text())
    others = (packages[id] for id in found if packages[id]["source"])
    seen = {}
    for package in sorted(others, key=lambda package: package["name"]):
        print("=" * 80)
        print(f"{package['name']} {package['version']}, {package['license']}")
        print(", ".join(package["authors"]) or package["repository"] or "")
        folder = pathlib.Path(package["manifest_path"]).parent
        files = sorted(file for file in folder.iterdir() if file.is_file() and file.name.lower().startswith(NAMES))
        for file in files:
            text = file.read_text(errors="replace").strip()
            first = seen.setdefault(text, package["name"])
            print(f"\n--- {file.name}\n\n{text if first == package['name'] else f'The same text as for {first}'}")
        print()


main()
