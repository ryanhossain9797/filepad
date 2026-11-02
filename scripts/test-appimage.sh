#!/usr/bin/env bash
set -euo pipefail
root=$(cd "$(dirname "$0")/.." && pwd)
arch=${1:-$(uname -m)}
FILEPAD_FEATURES=dev-tools APPIMAGE_SUFFIX=-e2e "$root/scripts/build-appimage.sh" "$arch"
docker build --build-arg "TEST_UID=$(id -u)" --build-arg "TEST_GID=$(id -g)" -t filepad-appimage-test -f "$root/packaging/mpv/test.Dockerfile" "$root/packaging/mpv"
artifacts=${E2E_ARTIFACTS:-$root/target/e2e-failures}
mkdir -p "$artifacts"
docker run --rm --network none -u "$(id -u):$(id -g)" \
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
        app=$work/squashfs-root
        python3 /src/scripts/check-bundle.py "$app/usr/lib/filepad" "$app/usr/bin/filepad"
        BIN=$app/AppRun dbus-run-session -- /src/scripts/e2e.sh'
