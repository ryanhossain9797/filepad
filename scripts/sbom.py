#!/usr/bin/env python3
import importlib.util
import json
import pathlib
import subprocess
import sys
import tomllib
from urllib.parse import quote

sys.dont_write_bytecode = True

spec = importlib.util.spec_from_file_location("notices", pathlib.Path(__file__).with_name("rust-notices.py"))
notices = importlib.util.module_from_spec(spec)
spec.loader.exec_module(notices)

REPOSITORY = "https://github.com/ryanhossain9797/filepad"


def licences(expression):
    if not expression:
        return []
    return [{"expression": " OR ".join(part.strip() for part in expression.split("/"))}]


def crate(package, checksums):
    name, version, source = package["name"], package["version"], package["source"] or ""
    component = {"type": "library", "name": name, "version": version, "licenses": licences(package["license"])}
    if source.startswith("git+"):
        url, commit = source.removeprefix("git+").split("#")
        url = url.split("?")[0]
        owner_repo = url.removeprefix("https://github.com/").removesuffix(".git")
        component["purl"] = f"pkg:github/{owner_repo}@{commit}"
        component["externalReferences"] = [{"type": "vcs", "url": f"{url}#{commit}"}]
    else:
        component["purl"] = f"pkg:cargo/{name}@{version}"
        checksum = checksums.get((name, version))
        if checksum:
            component["hashes"] = [{"alg": "SHA-256", "content": checksum}]
        if package.get("repository"):
            component["externalReferences"] = [{"type": "vcs", "url": package["repository"]}]
    component["bom-ref"] = component["purl"]
    return component


def native(library):
    component = {
        "type": "library",
        "bom-ref": library["purl"],
        "name": library["name"],
        "version": library["version"],
        "licenses": [{"expression": library["license"]}],
        "purl": library["purl"],
        "externalReferences": [
            {
                "type": "source-distribution",
                "url": library["page"],
                "comment": (
                    f"{library['archive']}, in Filepad-media-sources"
                    + (f", made with git archive and gzip -n from commit {library['commit']}" if library.get("commit") else "")
                ),
                "hashes": [{"alg": "SHA-256", "content": library["sha256"]}],
            }
        ],
    }
    if library["cpe"]:
        component["cpe"] = library["cpe"]
    return component


def debian(package):
    upstream = package["source"]
    if package["source_version"] != package["version"]:
        upstream += "@" + package["source_version"]
    purl = (
        f"pkg:deb/debian/{package['package']}@{quote(package['version'], safe=':')}"
        f"?arch={package['arch']}&distro=debian-12&upstream={quote(upstream, safe='')}"
    )
    return {"type": "library", "bom-ref": purl, "name": package["package"], "version": package["version"], "purl": purl}


def main():
    target, components, output = sys.argv[1], pathlib.Path(sys.argv[2]), pathlib.Path(sys.argv[3])
    root = json.loads(
        subprocess.run(
            ["cargo", "metadata", "--locked", "--no-deps", "--format-version", "1"], check=True, capture_output=True, text=True
        ).stdout
    )["packages"][0]
    lock = tomllib.loads(pathlib.Path("Cargo.lock").read_text())
    checksums = {(p["name"], p["version"]): p["checksum"] for p in lock["package"] if "checksum" in p}
    rustc = dict(
        line.split(": ", 1) for line in subprocess.check_output(["rustc", "-vV"], text=True).splitlines() if ": " in line
    )
    std = {
        "type": "library",
        "bom-ref": "rust-std",
        "name": "rust-std",
        "version": rustc["release"],
        "description": "The Rust standard library, statically linked",
        "licenses": [{"expression": "MIT OR Apache-2.0"}],
        "purl": f"pkg:generic/rust-std@{rustc['release']}",
        "cpe": f"cpe:2.3:a:rust-lang:rust:{rustc['release']}:*:*:*:*:*:*:*",
    }
    native_runtime = json.loads(components.read_text())
    distro = {"type": "operating-system", "bom-ref": "debian-12", "name": "debian", "version": "12"}
    packages = [debian(package) for package in native_runtime["debian"]]
    direct = [
        std,
        *(crate(package, checksums) for package in notices.shipped(target)),
        *(native(library) for library in native_runtime["upstream"]),
        distro,
    ]
    listed = direct + packages
    application = {
        "type": "application",
        "bom-ref": "filepad",
        "name": root["name"],
        "version": root["version"],
        "licenses": licences(root["license"]),
        "purl": f"pkg:github/ryanhossain9797/filepad@v{root['version']}",
        "externalReferences": [{"type": "vcs", "url": REPOSITORY}],
        "properties": [{"name": "filepad:target", "value": target}],
    }
    bom = {
        "bomFormat": "CycloneDX",
        "specVersion": "1.6",
        "version": 1,
        "metadata": {"component": application},
        "components": listed,
        "dependencies": [
            {"ref": "filepad", "dependsOn": [c["bom-ref"] for c in direct]},
            {"ref": "debian-12", "dependsOn": [c["bom-ref"] for c in packages]},
        ],
    }
    output.write_text(json.dumps(bom, indent=1, ensure_ascii=False) + "\n")


main()
