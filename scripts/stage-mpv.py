#!/usr/bin/env python3
import hashlib
import json
import pathlib
import shutil
import subprocess
import sys

import importlib.util
import os

sys.dont_write_bytecode = True

spec = importlib.util.spec_from_file_location("bundle", pathlib.Path(__file__).with_name("check-bundle.py"))
bundle = importlib.util.module_from_spec(spec)
spec.loader.exec_module(bundle)

prefix, out, work = map(pathlib.Path, sys.argv[1:])
lib = out / "lib"
notices = out / "licenses"
lib.mkdir()
notices.mkdir()
for file in (prefix / "lib").glob("*.so*"):
    if not file.is_symlink():
        subprocess.run(["patchelf", "--set-rpath", "$ORIGIN", str(file)], check=True)

packages = {"hwdata"}
triplet = subprocess.check_output(["gcc", "-dumpmachine"], text=True).strip()
queue = [
    prefix / "lib/libmpv.so.2",
    pathlib.Path(subprocess.check_output(["gcc", "-print-file-name=libgcc_s.so.1"], text=True).strip()),
    pathlib.Path(f"/usr/lib/{triplet}/libxkbcommon-x11.so.0"),
]
seen = set()


def owner(file):
    real = file.resolve()
    candidates = [str(real), str(file)]
    if str(real).startswith("/usr/lib/"):
        candidates.append(str(real).removeprefix("/usr"))
    owners = subprocess.run(["dpkg-query", "-S", *candidates], text=True, capture_output=True)
    if not owners.stdout:
        raise RuntimeError(f"no Debian source package owns {real}")
    return owners.stdout.splitlines()[0].split(": ")[0]


while queue:
    file = queue.pop()
    real = file.resolve()
    if real in seen:
        continue
    seen.add(real)
    shutil.copy2(real, lib / real.name)
    soname = subprocess.check_output(["patchelf", "--print-soname", str(real)], text=True).strip()
    if soname and soname != real.name:
        (lib / soname).symlink_to(real.name)
    for name, resolved in bundle.dependencies(real):
        if bundle.HOST.fullmatch(name):
            continue
        rebuilt = prefix / "lib" / name
        if rebuilt.exists() and not resolved.resolve().is_relative_to(prefix):
            packages.add(owner(resolved))
            resolved = rebuilt
        queue.append(resolved)
    if not real.is_relative_to(prefix):
        packages.add(owner(file))

(lib / "libmpv.so").symlink_to("libmpv.so.2")
for file in lib.iterdir():
    if not file.is_symlink():
        subprocess.run(["strip", "--strip-unneeded", str(file)], check=True)
        subprocess.run(["patchelf", "--set-rpath", "$ORIGIN", str(file)], check=True)
bundle.check(lib)

checksums = dict(
    reversed(line.split("  ", 1)) for line in pathlib.Path("/src/packaging/mpv/sources.sha256").read_text().splitlines()
)


def upstream(name, folder, licence, page, purl, cpe=None, commit=None):
    version = folder.rsplit("-", 1)[1]
    archive = next(a for a in checksums if a.startswith(f"{folder}.tar."))
    return {
        "name": name,
        "folder": folder,
        "version": version,
        "license": licence,
        "page": page.format(version=version, folder=folder, commit=commit),
        "commit": commit,
        "purl": purl.format(version=version),
        "cpe": cpe and cpe.format(version=version),
        "archive": archive,
        "sha256": checksums[archive],
    }


libraries = [
    upstream("mpv", os.environ["MPV"], "LGPL-2.1-or-later", "https://github.com/mpv-player/mpv/tree/{commit}",
             "pkg:github/mpv-player/mpv@v{version}", "cpe:2.3:a:mpv:mpv:{version}:*:*:*:*:*:*:*", os.environ["MPV_COMMIT"]),
    upstream("libdisplay-info", os.environ["DISPLAY_INFO"], "MIT",
             f"https://snapshot.debian.org/archive/debian/{os.environ['DEBIAN_SNAPSHOT']}/pool/main/libd/libdisplay-info/",
             "pkg:generic/libdisplay-info@{version}"),
    upstream("FFmpeg", os.environ["FFMPEG"], "LGPL-2.1-or-later", "https://ffmpeg.org/releases/{folder}.tar.xz",
             "pkg:generic/ffmpeg@{version}",
             "cpe:2.3:a:ffmpeg:ffmpeg:{version}:*:*:*:*:*:*:*"),
    upstream("libplacebo", os.environ["PLACEBO"], "LGPL-2.1-or-later", "https://github.com/haasn/libplacebo/tree/{commit}",
             "pkg:github/haasn/libplacebo@v{version}", commit=os.environ["PLACEBO_COMMIT"]),
]
notice = [
    "Filepad native runtime\n",
    *(f"{library['name']} {library['version']} — {library['license']} — {library['page']}" for library in libraries),
    "\nBuild options and source hashes are in the accompanying Filepad-media-sources archive.",
    "FFmpeg: GPL and nonfree disabled; no encoders, muxers, devices, network protocols or programs.",
    "mpv: GPL, Lua and JavaScript disabled; libmpv, OpenGL/EGL, VAAPI, PipeWire, PulseAudio and ALSA enabled.",
    "libplacebo: Vulkan, shaderc and glslang disabled.",
    "expat: built from its Debian source below, with Debian's patches, without arc4random so it runs on glibc 2.35.",
    "\nDebian dependencies (exact source versions and license texts below):",
]
for library in libraries:
    directory = library["folder"]
    dest = notices / directory.rsplit("-", 1)[0]
    dest.mkdir()
    for pattern in ["LICENSE*", "COPYING*"]:
        for text in (work / directory).glob(pattern):
            if text.is_file():
                shutil.copy2(text, dest / text.name)
shutil.copytree("/usr/share/common-licenses", notices / "common-licenses")
sources = set()
debian = []
for package in sorted(packages):
    meta = subprocess.check_output(
        ["dpkg-query", "-W", "-f=${Package}\t${Version}\t${source:Package}\t${source:Version}\t${Architecture}", package],
        text=True,
    ).split("\t")
    binary, version, source, source_version, architecture = meta
    debian.append(
        {"package": binary, "version": version, "arch": architecture, "source": source, "source_version": source_version}
    )
    sources.add(f"{source}={source_version}")
    notice.append(f"{binary} {version}; source {source} {source_version}; https://deb.debian.org/debian/pool/")
    copyright = pathlib.Path("/usr/share/doc") / binary / "copyright"
    shutil.copy2(copyright, notices / f"{binary}.copyright")
debian_sources = pathlib.Path("/src/target/mpv-downloads/debian")
debian_sources.mkdir(exist_ok=True)
locked = set(pathlib.Path("/src/packaging/mpv/debian-sources.lock").read_text().splitlines())
if sources != locked:
    raise RuntimeError(
        "Debian sources changed; review and update packaging/mpv/debian-sources.lock and .sha256: "
        f"new {sorted(sources - locked)}, unused {sorted(locked - sources)}"
    )
for source in sorted(locked):
    subprocess.run(["apt-get", "source", "--download-only", source], cwd=debian_sources, check=True)
for line in pathlib.Path("/src/packaging/mpv/debian-sources.sha256").read_text().splitlines():
    expected, name = line.split("  ", 1)
    archive = debian_sources / name
    if hashlib.sha256(archive.read_bytes()).hexdigest() != expected:
        raise RuntimeError(f"Debian source checksum mismatch: {name}")
    shutil.copy2(archive, out / "sources" / name)
(out / "NOTICE").write_text("\n".join(notice) + "\n")
(out / "components.json").write_text(json.dumps({"upstream": libraries, "debian": debian}, indent=1) + "\n")
