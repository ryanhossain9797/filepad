#!/usr/bin/env bash
set -euo pipefail
source "$(dirname "$0")/lib.sh"

if [[ $(resvg --version 2>/dev/null) != 0.50.0 ]]; then
    echo "resvg 0.50.0 is needed: cargo install resvg --version 0.50.0 --locked" >&2
    exit 1
fi
art=$root/packaging/steam
for name in cover wide hero logo; do
    resvg "$art/$name.svg" "$art/$name.png"
done
resvg -w 512 -h 512 "$root/packaging/filepad.svg" "$art/icon.png"
ls -l "$art"/*.png
