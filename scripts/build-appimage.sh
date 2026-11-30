#!/usr/bin/env bash
set -euo pipefail

arch=${1:-$(uname -m)}
case $arch in
    x86_64|aarch64) target=$arch-unknown-linux-gnu ;;
    *) echo "usage: $0 [x86_64|aarch64]" >&2; exit 2 ;;
esac
root=$(cd "$(dirname "$0")/.." && pwd)
"$root/scripts/build-mpv.sh" "$arch"
build=$root/target/appimage
tools=$root/target/tools
toolchain=$(sed -n 's/^channel = "\(.*\)"$/\1/p' "$root/rust-toolchain.toml")
appimagetool_version=1.9.1
appimagetool=$tools/appimagetool-$appimagetool_version-$arch.AppImage
mkdir -p "$build/cargo-home" "$tools"

docker run --rm -u "$(id -u):$(id -g)" -v "$root:/src" -w /src \
    -e CARGO_HOME=/src/target/appimage/cargo-home \
    -e CARGO_TARGET_DIR=/src/target/appimage/target \
    -e RUSTUP_TOOLCHAIN="$toolchain" -e "TARGET=$target" \
    -e "ARCH=$arch" -e "FILEPAD_FEATURES=${FILEPAD_FEATURES:-}" \
    "filepad-mpv:$toolchain" bash -c 'set -euo pipefail
        args=()
        if [[ -n $FILEPAD_FEATURES ]]; then args=(--features "$FILEPAD_FEATURES"); fi
        cargo build --release --locked --target "$TARGET" "${args[@]}"
        appdir=target/appimage/Filepad-$ARCH.AppDir
        rm -rf "$appdir"
        mkdir -p "$appdir/usr/bin" "$appdir/usr/lib/filepad" "$appdir/usr/share/doc/filepad-media"
        cp "target/appimage/target/$TARGET/release/filepad" "$appdir/usr/bin/"
        cp -a "target/mpv/$ARCH/lib/." "$appdir/usr/lib/filepad/"
        cp -a "target/mpv/$ARCH/licenses" "target/mpv/$ARCH/NOTICE" "$appdir/usr/share/doc/filepad-media/"
        python3 scripts/rust-notices.py "$appdir/usr/share/doc/filepad-media" "$TARGET" packaging/licenses/Apache-2.0.txt
        mkdir -p "$appdir/usr/share/doc/filepad"
        cp LICENSE "$appdir/usr/share/doc/filepad/LICENSE"
        patchelf --set-rpath '\''$ORIGIN/../lib/filepad'\'' "$appdir/usr/bin/filepad"
        cp packaging/filepad.desktop packaging/filepad.png "$appdir/"
        mkdir -p "$appdir/usr/share/icons/hicolor/256x256/apps" "$appdir/usr/share/icons/hicolor/scalable/apps"
        cp packaging/filepad.png "$appdir/usr/share/icons/hicolor/256x256/apps/"
        cp packaging/filepad.svg "$appdir/usr/share/icons/hicolor/scalable/apps/"
        cp packaging/AppRun "$appdir/AppRun"
        python3 scripts/check-bundle.py "$appdir/usr/lib/filepad" "$appdir/usr/bin/filepad"
        ldd "$appdir/usr/bin/filepad"'

if [[ ! -x $appimagetool ]]; then
    curl --retry 3 -fL -o "$appimagetool" \
        "https://github.com/AppImage/appimagetool/releases/download/$appimagetool_version/appimagetool-$arch.AppImage"
    chmod +x "$appimagetool"
fi
suffix=${APPIMAGE_SUFFIX:-}
ARCH=$arch APPIMAGE_EXTRACT_AND_RUN=1 "$appimagetool" --no-appstream \
    "$build/Filepad-$arch.AppDir" "$root/target/Filepad-$arch$suffix.AppImage"
tar -C "$root/target/mpv/$arch/sources" -I 'xz -T2 -1' -cf "$root/target/Filepad-media-sources-$arch.tar.xz" .
du -h "$root/target/Filepad-$arch$suffix.AppImage"
