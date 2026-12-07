#!/usr/bin/env bash
set -euo pipefail
source "$(dirname "$0")/lib.sh"
arch=${1:-$(uname -m)}
check_arch "$arch"
FILEPAD_FEATURES=dev-tools APPIMAGE_SUFFIX=-e2e "$root/scripts/build-appimage.sh" "$arch"
test_image
artifacts=${E2E_ARTIFACTS:-$root/target/e2e-failures}
mkdir -p "$artifacts"
docker run --rm --network none --add-host api.github.com:192.0.2.1 -u "$(id -u):$(id -g)" \
    -v "$root:/src:ro" -v "$artifacts:/artifacts" -w /src \
    -e "ARCH=$arch" -e E2E_ARTIFACTS=/artifacts \
    -e "RENDERER=${RENDERER:-gl}" \
    filepad-appimage-test bash -c 'set -euo pipefail
        if ldconfig -p | grep "libmpv\\.so"; then
            echo "The acceptance test requires a host without libmpv." >&2
            exit 1
        fi
        work=$(mktemp -d)
        trap '\''rm -rf "$work"'\'' EXIT
        cd "$work"
        /src/target/Filepad-$ARCH-e2e.AppImage --appimage-extract >/dev/null
        BIN=$work/squashfs-root/AppRun dbus-run-session -- /src/scripts/e2e.sh'
