#!/usr/bin/env bash
set -euo pipefail
source "$(dirname "$0")/lib.sh"
arch=${1:-$(uname -m)}
check_arch "$arch"
test_image
docker run --rm --network none -u "$(id -u):$(id -g)" -v "$root:/src:ro" -w /src \
    filepad-appimage-test bash /src/scripts/smoke-run.sh "/src/target/Filepad-$arch.AppImage"
