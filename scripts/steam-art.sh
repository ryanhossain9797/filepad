#!/usr/bin/env bash
set -euo pipefail
source "$(dirname "$0")/lib.sh"

command -v resvg >/dev/null || { echo "resvg is needed: cargo install resvg --version 0.50.0 --locked" >&2; exit 1; }
art=$root/packaging/steam
for name in cover wide hero logo; do
    resvg "$art/$name.svg" "$art/$name.png"
done
resvg -w 512 -h 512 "$root/packaging/filepad.svg" "$art/icon.png"
ls -l "$art"/*.png
