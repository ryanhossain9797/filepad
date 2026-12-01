#!/usr/bin/env python3
import ctypes
import os
import pathlib
import re
import subprocess
import sys

# The display driver stack must match the host GPU; everything else is shipped. ~keep
HOST = re.compile(
    r"^(?:ld-linux[^/]*\.so(?:\.[0-9]+)*|"
    r"lib(?:c|m|dl|pthread|rt|resolv|util)\.so\.[0-9]+|"
    r"lib(?:GL|GLX|GLdispatch|EGL|OpenGL|GLESv[12]|gbm|drm(?:_[a-z0-9]+)?)\.so\.[0-9]+)$"
)


def dependencies(path):
    result = subprocess.run(["ldd", str(path)], text=True, capture_output=True, check=True)
    found = []
    for line in result.stdout.splitlines():
        if "not found" in line:
            raise RuntimeError(f"{path}: {line.strip()}")
        match = re.match(r"\s*(\S+) => (/\S+)", line)
        if match:
            found.append((match[1], pathlib.Path(match[2])))
        elif match := re.match(r"\s*(/\S+)", line):
            file = pathlib.Path(match[1])
            found.append((file.name, file))
    return found


def check_dependencies(file, lib):
    for name, resolved in dependencies(file):
        if not HOST.fullmatch(name) and not resolved.resolve().is_relative_to(lib):
            raise RuntimeError(f"{file.name}: {name} escaped bundle: {resolved}")


def check(directory):
    lib = directory.resolve()
    if any(lib.glob("libstdc++*")):
        raise RuntimeError("bundled libstdc++ would override the host GPU driver's C++ runtime")
    files = [p for p in lib.rglob("*") if p.is_file() and not p.is_symlink()]
    if not files:
        raise RuntimeError(f"no libraries in {lib}")
    for file in files:
        runpath = subprocess.check_output(["patchelf", "--print-rpath", str(file)], text=True).strip()
        relative = os.path.relpath(lib, file.parent)
        expected = "$ORIGIN" if relative == "." else f"$ORIGIN/{relative}"
        if runpath != expected:
            raise RuntimeError(f"{file}: unexpected RUNPATH {runpath!r}")
        check_dependencies(file, lib)
    print(f"checked {len(files)} bundled libraries: all dependencies resolve inside the bundle or allowed host stack")


GLIBC_FLOOR = (2, 35)


def check_glibc(paths):
    newest = (0, 0)
    for path in paths:
        for major, minor in re.findall(rb"GLIBC_([0-9]+)\.([0-9]+)", path.read_bytes()):
            version = (int(major), int(minor))
            if version > GLIBC_FLOOR:
                raise RuntimeError(f"{path.name} needs GLIBC_{version[0]}.{version[1]}, newer than {GLIBC_FLOOR[0]}.{GLIBC_FLOOR[1]}")
            newest = max(newest, version)
    print(f"checked glibc floor: newest required GLIBC_{newest[0]}.{newest[1]} (limit {GLIBC_FLOOR[0]}.{GLIBC_FLOOR[1]})")


def check_codecs(lib):
    def load(name):
        return ctypes.CDLL(str(next(lib.glob(f"lib{name}.so.*"))))

    avutil = load("avutil")
    avutil.avutil_license.restype = ctypes.c_char_p
    license_text = avutil.avutil_license().decode()
    if license_text != "LGPL version 2.1 or later":
        raise RuntimeError(f"unexpected FFmpeg license: {license_text}")
    codec = load("avcodec")
    codec.avcodec_find_decoder_by_name.argtypes = [ctypes.c_char_p]
    codec.avcodec_find_decoder_by_name.restype = ctypes.c_void_p
    for name in ["h264", "hevc", "vp9", "libdav1d", "aac", "ac3", "eac3", "opus"]:
        if not codec.avcodec_find_decoder_by_name(name.encode()):
            raise RuntimeError(f"missing decoder: {name}")
    codec.av_codec_iterate.argtypes = [ctypes.POINTER(ctypes.c_void_p)]
    codec.av_codec_iterate.restype = ctypes.c_void_p
    codec.av_codec_is_encoder.argtypes = [ctypes.c_void_p]
    state = ctypes.c_void_p()
    while entry := codec.av_codec_iterate(ctypes.byref(state)):
        if codec.av_codec_is_encoder(entry):
            raise RuntimeError("FFmpeg includes an encoder")
    avformat = load("avformat")
    avformat.av_muxer_iterate.argtypes = [ctypes.POINTER(ctypes.c_void_p)]
    avformat.av_muxer_iterate.restype = ctypes.c_void_p
    state = ctypes.c_void_p()
    if avformat.av_muxer_iterate(ctypes.byref(state)):
        raise RuntimeError("FFmpeg includes a muxer")
    avformat.avio_enum_protocols.argtypes = [ctypes.POINTER(ctypes.c_void_p), ctypes.c_int]
    avformat.avio_enum_protocols.restype = ctypes.c_char_p
    state = ctypes.c_void_p()
    protocols = set()
    while name := avformat.avio_enum_protocols(ctypes.byref(state), 0):
        protocols.add(name.decode())
    if "file" not in protocols:
        raise RuntimeError("FFmpeg can't read files")
    network = protocols & {"tcp", "udp", "unix", "http", "https", "tls", "rtmp", "rtp", "rtsp", "ftp", "srt"}
    if network:
        raise RuntimeError(f"FFmpeg includes network protocols: {', '.join(sorted(network))}")
    print("checked LGPL FFmpeg, required video/audio decoders, and absence of encoders/muxers/network protocols")


if __name__ == "__main__":
    lib = pathlib.Path(sys.argv[1]).resolve()
    check(pathlib.Path(sys.argv[1]))
    check_codecs(lib)
    libraries = [p for p in lib.rglob("*.so*") if p.is_file() and not p.is_symlink()]
    if len(sys.argv) > 2:
        binary = pathlib.Path(sys.argv[2])
        runpath = subprocess.check_output(["patchelf", "--print-rpath", str(binary)], text=True).strip()
        if runpath != "$ORIGIN/../lib/filepad":
            raise RuntimeError(f"unexpected executable RUNPATH: {runpath!r}")
        check_dependencies(binary, pathlib.Path(sys.argv[1]).resolve())
        libraries.append(binary)
    check_glibc(libraries)
