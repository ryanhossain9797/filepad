#!/usr/bin/env bash
set -euo pipefail
source "$(dirname "$0")/lib.sh"
arch=${1:-$(uname -m)}
check_arch "$arch"
test_image
docker run --rm --network none -u "$(id -u):$(id -g)" -v "$root:/src:ro" -w /src -e "ARCH=$arch" \
    filepad-appimage-test bash -c 'set -euo pipefail
        source /src/scripts/lib.sh
        work=$(mktemp -d)
        trap '\''kill "${weston_pid:-}" 2>/dev/null || true; rm -rf "$work"'\'' EXIT
        cd "$work"
        /src/target/Filepad-$ARCH.AppImage --appimage-extract >/dev/null
        export XDG_RUNTIME_DIR=$work/runtime HOME=$work/home XDG_CONFIG_HOME=$work/home/.config
        mkdir -m 700 "$XDG_RUNTIME_DIR" && mkdir -p "$HOME"
        start_weston smoke "$work/weston.log" --renderer=pixman
        runs() {
            local name=$1 status=0
            shift
            dbus-run-session -- "$@" timeout 8 squashfs-root/AppRun >"$work/$name.log" 2>&1 || status=$?
            if [[ $status != 124 ]] || grep -q panicked "$work/$name.log"; then
                echo "The production AppImage exited early on $name (status $status):" >&2
                cat "$work/$name.log" >&2
                exit 1
            fi
        }
        WAYLAND_DISPLAY=smoke DISPLAY= runs Wayland
        WAYLAND_DISPLAY= runs X11 xvfb-run -a
        echo "production AppImage started and kept running on Wayland and X11"'
