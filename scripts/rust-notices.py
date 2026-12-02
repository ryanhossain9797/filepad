#!/usr/bin/env python3
import json
import pathlib
import shutil
import subprocess
import sys

LICENSE_FILE = ("LICENSE", "LICENCE", "COPYING", "NOTICE", "UNLICENSE", "COPYRIGHT")
FONT_FILE = ("OFL", "UFL", "LICENSE", "LICENCE")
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
SOFTWARE.
"""


def shipped(target):
    metadata = json.loads(
        subprocess.run(
            ["cargo", "metadata", "--locked", "--format-version", "1", "--filter-platform", target],
            check=True,
            capture_output=True,
            text=True,
        ).stdout
    )
    packages = {p["id"]: p for p in metadata["packages"]}
    nodes = {n["id"]: n for n in metadata["resolve"]["nodes"]}
    root = metadata["resolve"]["root"]
    seen, stack = set(), [root]
    while stack:
        node = stack.pop()
        if node in seen:
            continue
        seen.add(node)
        for dep in nodes[node]["deps"]:
            if any(kind["kind"] in (None, "build") for kind in dep["dep_kinds"]):
                stack.append(dep["pkg"])
    seen.discard(root)
    return sorted((packages[i] for i in seen), key=lambda p: (p["name"], p["version"]))


def license_files(folder):
    found = [f for f in folder.iterdir() if f.is_file() and f.name.upper().startswith(LICENSE_FILE)]
    for sub in folder.iterdir():
        if sub.is_dir() and sub.name not in ("src", "tests", "benches", "examples", "target"):
            found += [f for f in sub.iterdir() if f.is_file() and f.suffix == ".txt" and f.stem.upper().startswith(FONT_FILE)]
    return sorted(found)


def main():
    out, target, apache = pathlib.Path(sys.argv[1]), sys.argv[2], pathlib.Path(sys.argv[3])
    licenses = out / "licenses" / "rust"
    licenses.mkdir(parents=True)
    lines = ["", "Rust crates statically linked into filepad:"]
    for package in shipped(target):
        name, version = package["name"], package["version"]
        folder = pathlib.Path(package["manifest_path"]).parent
        declared = package.get("license_file")
        if not package["license"] and not declared:
            raise RuntimeError(f"{name} {version} declares no licence")
        expression = package["license"] or f"see {pathlib.Path(declared).name}"
        destination = licenses / f"{name}-{version}"
        destination.mkdir()
        files = license_files(folder)
        if declared and (folder / declared).is_file() and (folder / declared) not in files:
            files.append(folder / declared)
        for file in files:
            shutil.copy2(file, destination / file.name)
        if not files:
            authors = ", ".join(package.get("authors") or []) or f"The {name} authors"
            info = [f"{name} {version}", f"Licence: {expression}", f"Authors: {authors}"]
            if package.get("repository"):
                info.append(f"Source: {package['repository']}")
            (destination / "LICENSE-INFO.txt").write_text("\n".join(info) + "\n")
            if "MIT" in expression:
                (destination / "LICENSE-MIT").write_text(f"Copyright (c) {authors}\n\n{MIT}")
            if "Apache-2.0" in expression:
                shutil.copy2(apache, destination / "LICENSE-APACHE")
        source = package.get("repository") or f"https://crates.io/crates/{name}/{version}"
        lines.append(f"{name} {version} ({expression}); {source}")
    with (out / "NOTICE").open("a") as notice:
        notice.write("\n".join(lines) + "\n")


if __name__ == "__main__":
    main()
