#!/usr/bin/env bash
set -euo pipefail

out=${1:-shot.png}
shift || true
[[ ${1:-} == -- ]] && shift

root=$(cd "$(dirname "$0")/.." && pwd)
if [[ -z ${BIN:-} ]]; then
    cargo build --quiet --features dev-tools --manifest-path "$root/Cargo.toml"
fi
bin=${BIN:-$root/target/debug/filepad}
width=${WIDTH:-1280}
height=${HEIGHT:-800}
socket=filepad-headless-$$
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

weston -B headless --renderer="${RENDERER:-gl}" --width="$width" --height="$height" \
    -S "$socket" --idle-time=0 >"$tmp/weston.log" 2>&1 &
weston_pid=$!
for _ in $(seq 100); do
    [[ -S $XDG_RUNTIME_DIR/$socket ]] && break
    sleep 0.05
done
[[ -S $XDG_RUNTIME_DIR/$socket ]] || exit 1

WAYLAND_DISPLAY=$socket DISPLAY= "$bin" --screenshot "$tmp/shot.ppm" "$@"
if [[ $out == *.ppm ]]; then
    mv "$tmp/shot.ppm" "$out"
else
    python3 -I -c 'import sys; from PIL import Image; Image.open(sys.argv[1]).save(sys.argv[2])' \
        "$tmp/shot.ppm" "$out"
fi
echo "$out"
