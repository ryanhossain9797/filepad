#!/usr/bin/env bash
set -euo pipefail
source "$(dirname "$0")/lib.sh"

arch=${1:-$(uname -m)}
check_arch "$arch"
target=$arch-unknown-linux-gnu
"$root/scripts/build-mpv.sh" "$arch"
build=$root/target/appimage
tools=$root/target/tools
toolchain=$(toolchain)
appimagetool=appimagetool-1.9.1-$arch.AppImage
mkdir -p "$build/cargo-home" "$tools"

docker run --rm -u "$(id -u):$(id -g)" -v "$root:/src" -w /src \
    -e CARGO_HOME=/src/target/appimage/cargo-home \
    -e CARGO_TARGET_DIR=/src/target/appimage/target \
    -e RUSTUP_TOOLCHAIN="$toolchain" -e "TARGET=$target" \
    -e "ARCH=$arch" -e "FILEPAD_FEATURES=${FILEPAD_FEATURES:-}" \
    "filepad-mpv:$toolchain" bash -c 'set -euo pipefail
        args=()
        if [[ -n $FILEPAD_FEATURES ]]; then args=(--features "$FILEPAD_FEATURES"); fi
        cargo auditable build --release --locked --target "$TARGET" "${args[@]}"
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
        readelf -S --wide "$appdir/usr/bin/filepad" | grep -q "\.dep-v0"
        python3 scripts/sbom.py "$TARGET" "target/mpv/$ARCH/components.json" "$appdir/usr/share/doc/filepad/sbom.cdx.json"
        ldd "$appdir/usr/bin/filepad"'

if [[ ! -f $tools/$appimagetool ]]; then
    curl --retry 3 -fL -o "$tools/$appimagetool.part" \
        "https://github.com/AppImage/appimagetool/releases/download/1.9.1/appimagetool-$arch.AppImage"
    mv "$tools/$appimagetool.part" "$tools/$appimagetool"
fi
(cd "$tools" && grep "  $appimagetool\$" "$root/packaging/appimagetool.sha256" | sha256sum -c --quiet)
chmod +x "$tools/$appimagetool"
suffix=${APPIMAGE_SUFFIX:-}
appimage=Filepad-$arch$suffix.AppImage
update=()
if [[ -z $suffix ]]; then
    update=(-u "gh-releases-zsync|ryanhossain9797|filepad|latest|$appimage.zsync")
fi
rm -f "$root/target/$appimage.zsync"
(cd "$root/target" && ARCH=$arch APPIMAGE_EXTRACT_AND_RUN=1 "$tools/$appimagetool" --no-appstream "${update[@]}" \
    "$build/Filepad-$arch.AppDir" "$appimage")
if [[ -z $suffix ]]; then
    if [[ $("$root/target/$appimage" --appimage-updateinformation) != "${update[1]}" ]]; then
        echo "$appimage doesn't carry its update information" >&2
        exit 1
    fi
    if [[ $(sed -n "s/^SHA-1: //p" "$root/target/$appimage.zsync" 2>/dev/null) != $(sha1sum "$root/target/$appimage" | cut -d" " -f1) ]]; then
        echo "$appimage.zsync is missing or doesn't match $appimage" >&2
        exit 1
    fi
fi
cp "$build/Filepad-$arch.AppDir/usr/share/doc/filepad/sbom.cdx.json" "$root/target/Filepad-sbom-$arch$suffix.cdx.json"
tar -C "$root/target/mpv/$arch/sources" -I 'xz -T2 -1' -cf "$root/target/Filepad-media-sources-$arch.tar.xz" .
du -h "$root/target/$appimage"
