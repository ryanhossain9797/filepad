#!/usr/bin/env bash
set -euo pipefail
root=$(cd "$(dirname "$0")/.." && pwd)
if [[ -z ${BIN:-} ]]; then
    cargo build --quiet --locked --features dev-tools --manifest-path "$root/Cargo.toml"
fi
bin=${BIN:-$root/target/debug/filepad}
work=$(mktemp -d)
trap 'kill "${weston_pid:-}" 2>/dev/null || true; rm -rf "$work"' EXIT
export XDG_RUNTIME_DIR=$work/runtime
mkdir -m700 "$XDG_RUNTIME_DIR"
export LIBGL_ALWAYS_SOFTWARE=1
mkdir -p "$work/home/alpha" "$work/home/beta" "$root/target/scale-shots"
for dimensions in 1280x800 1920x1080 3840x2160; do
    width=${dimensions%x*}
    height=${dimensions#*x}
    log=$root/target/scale-shots/weston-$dimensions.log
    weston -B headless --renderer=pixman --width="$width" --height="$height" --xwayland --shell=kiosk-shell.so \
        -S filepad-scale --idle-time=0 >"$log" 2>&1 &
    weston_pid=$!
    for _ in $(seq 100); do
        if rg -q 'xserver listening on display' "$log"; then break; fi
        sleep 0.05
    done
    display=$(sed -nE 's/.*xserver listening on display (:[0-9]+).*/\1/p' "$log" | tail -1)
    [[ -n $display ]] || { cat "$log"; exit 1; }
    HOME=$work/home XDG_CONFIG_HOME=$work/config-$dimensions WAYLAND_DISPLAY= DISPLAY=$display \
        WINIT_X11_SCALE_FACTOR=2.25 FILEPAD_SCREENSHOT_DELAY_MS=1000 \
        timeout --kill-after=5 40 "$bin" --screenshot "$root/target/scale-shots/native-$dimensions.ppm" \
        >"$root/target/scale-shots/filepad-$dimensions.log" 2>&1
    python3 - "$root/target/scale-shots/native-$dimensions.ppm" "$width" "$height" \
        "$root/target/scale-shots/filepad-$dimensions.log" <<'PY'
import re
import sys
from PIL import Image
image = Image.open(sys.argv[1])
width, height = int(sys.argv[2]), int(sys.argv[3])
assert image.size == (width, height), image.size
image.save(sys.argv[1].replace('.ppm', '.png'))
log = open(sys.argv[4]).read()
ppp = float(re.search(r'pixels per point: ([0-9.]+)', log).group(1))
expected = min(width / 1280, height / 800)
assert abs(ppp - expected) < 0.01, (ppp, expected)
print('native framebuffer', image.size, 'pixels per point', ppp)
PY
    kill "$weston_pid"
    wait "$weston_pid" || true
    sleep 0.2
done
