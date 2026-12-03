#!/usr/bin/env bash
set -euo pipefail
source "$(dirname "$0")/lib.sh"
if [[ $# -ne 2 ]]; then
    echo "usage: $0 <AppImage> <distro image, such as fedora:latest>" >&2
    exit 2
fi
appimage=$(realpath "$1")
image=$2
docker pull --quiet "$image" >/dev/null
docker run --rm -v "$root:/src:ro" -v "$appimage:/mnt/Filepad.AppImage:ro" "$image" bash -c 'set -euo pipefail
    install -m 755 /mnt/Filepad.AppImage /Filepad.AppImage
    if command -v apt-get >/dev/null; then
        apt-get update -qq
        DEBIAN_FRONTEND=noninteractive apt-get install -y -qq --no-install-recommends \
            weston xvfb xauth dbus libegl1 libegl-mesa0 libgl1-mesa-dri xkb-data fonts-dejavu-core \
            libx11-xcb1 libxcursor1 libxrandr2 libxi6 >/dev/null
    elif command -v dnf >/dev/null; then
        dnf install -y -q weston xorg-x11-server-Xvfb xorg-x11-xauth dbus-daemon dbus-tools \
            mesa-dri-drivers mesa-libEGL mesa-libGL xkeyboard-config dejavu-sans-fonts \
            libX11-xcb libXcursor libXrandr libXi util-linux >/dev/null
    elif command -v pacman >/dev/null; then
        pacman -Syu --noconfirm --needed weston xorg-server-xvfb xorg-xauth dbus mesa \
            xkeyboard-config libxcursor libxrandr libxi ttf-dejavu >/dev/null
    else
        echo "unknown package manager" >&2
        exit 2
    fi
    useradd --create-home filepad-smoke
    su filepad-smoke -s /bin/bash -c "bash /src/scripts/smoke-run.sh /Filepad.AppImage"'
