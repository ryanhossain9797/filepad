#!/usr/bin/env bash
set -euo pipefail
source "$(dirname "$0")/lib.sh"

out=${1:-shot.png}
shift || true
[[ ${1:-} == -- ]] && shift

if [[ -z ${BIN:-} ]]; then
    cargo build --quiet --features dev-tools --manifest-path "$root/Cargo.toml"
fi
bin=${BIN:-$root/target/debug/filepad}
export FILEPAD_NO_UPDATE_CHECK=1
tmp=$(mktemp -d)
cleanup() {
    local result=$?
    if [[ $result != 0 && -f $tmp/weston.log ]]; then
        cat "$tmp/weston.log" >&2
    fi
    kill "${weston_pid:-}" 2>/dev/null || true
    wait "${weston_pid:-}" 2>/dev/null || true
    rm -rf "$tmp"
}
trap cleanup EXIT

if [[ -z ${XDG_RUNTIME_DIR:-} ]]; then
    export XDG_RUNTIME_DIR=$tmp/runtime
    mkdir -m 700 "$XDG_RUNTIME_DIR"
fi

args=(--renderer="${RENDERER:-gl}" --width="${WIDTH:-1280}" --height="${HEIGHT:-800}")
if [[ -n ${KIOSK:-} ]]; then
    args+=(--xwayland --shell=kiosk-shell.so)
fi
start_weston "filepad-headless-$$" "$tmp/weston.log" "${args[@]}"
if [[ -n ${KIOSK:-} ]]; then
    display=$(xwayland_display "$tmp/weston.log")
    export WAYLAND_DISPLAY= DISPLAY=$display
else
    export WAYLAND_DISPLAY=filepad-headless-$$ DISPLAY=
fi
"$bin" --screenshot "$out" "$@"
echo "$out"
