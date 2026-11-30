#!/usr/bin/env bash
set -euo pipefail
root=$(cd "$(dirname "$0")/.." && pwd)
arch=${1:-$(uname -m)}
docker build --build-arg "TEST_UID=$(id -u)" --build-arg "TEST_GID=$(id -g)" -t filepad-appimage-test -f "$root/packaging/mpv/test.Dockerfile" "$root/packaging/mpv"
docker run --rm --network none -u "$(id -u):$(id -g)" -v "$root:/src:ro" -w /src -e "ARCH=$arch" \
    filepad-appimage-test bash -c 'set -euo pipefail
        work=$(mktemp -d)
        trap '\''kill "${weston:-}" 2>/dev/null || true; rm -rf "$work"'\'' EXIT
        cd "$work"
        /src/target/Filepad-$ARCH.AppImage --appimage-extract >/dev/null
        export XDG_RUNTIME_DIR=$work/runtime HOME=$work/home XDG_CONFIG_HOME=$work/home/.config
        mkdir -m 700 "$XDG_RUNTIME_DIR" && mkdir -p "$HOME"
        weston -B headless --renderer=pixman -S smoke --idle-time=0 >"$work/weston.log" 2>&1 &
        weston=$!
        for _ in $(seq 100); do [[ -S $XDG_RUNTIME_DIR/smoke ]] && break; sleep 0.05; done
        [[ -S $XDG_RUNTIME_DIR/smoke ]] || { cat "$work/weston.log"; exit 1; }
        status=0
        WAYLAND_DISPLAY=smoke DISPLAY= dbus-run-session -- timeout 8 squashfs-root/AppRun >"$work/filepad.log" 2>&1 || status=$?
        if [[ $status != 124 ]] || grep -q panicked "$work/filepad.log"; then
            echo "The production AppImage exited early (status $status):" >&2
            cat "$work/filepad.log" >&2
            exit 1
        fi
        status=0
        WAYLAND_DISPLAY= dbus-run-session -- xvfb-run -a timeout 8 squashfs-root/AppRun >"$work/filepad-x11.log" 2>&1 || status=$?
        if [[ $status != 124 ]] || grep -q panicked "$work/filepad-x11.log"; then
            echo "The production AppImage exited early on X11 (status $status):" >&2
            cat "$work/filepad-x11.log" >&2
            exit 1
        fi
        echo "production AppImage started and kept running on Wayland and X11"'
