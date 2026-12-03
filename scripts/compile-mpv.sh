#!/usr/bin/env bash
set -euo pipefail

arch=${MPV_ARCH:?run scripts/build-mpv.sh instead}
source /src/scripts/lib.sh
export FFMPEG PLACEBO DISPLAY_INFO MPV PLACEBO_COMMIT MPV_COMMIT DEBIAN_SNAPSHOT
work=/src/target/mpv-work/$arch
prefix=$work/install
out=/src/target/mpv/$arch
sources=/src/target/mpv-downloads
rm -rf "$work" "$out"
mkdir -p "$work" "$out/sources" "$prefix"
cached() {
    awk -v name="$1" '$2 == name' /src/packaging/mpv/sources.sha256 | (cd "$sources" && sha256sum --check --status) 2>/dev/null
}
fetch() {
    local name=$1 url=$2
    if ! cached "$name"; then
        curl --retry 3 -fL "$url" -o "$sources/$name.part"
        mv "$sources/$name.part" "$sources/$name"
    fi
}
fetch_git() {
    local name=$1 url=$2 commit=$3
    if ! cached "$name.tar.gz"; then
        (
            repo=$(mktemp -d)
            trap 'rm -rf "$repo"' EXIT
            git -C "$repo" init --quiet
            git -C "$repo" fetch --quiet --depth 1 "$url" "$commit"
            [[ $(git -C "$repo" rev-parse FETCH_HEAD) == "$commit" ]]
            git -C "$repo" archive --format=tar --prefix="$name/" "$commit" | gzip -n -9 >"$sources/$name.tar.gz.part"
        )
        mv "$sources/$name.tar.gz.part" "$sources/$name.tar.gz"
    fi
}
archives=("$FFMPEG.tar.xz" "$PLACEBO.tar.gz" "$DISPLAY_INFO.tar.bz2" "$MPV.tar.gz")
fetch "${archives[0]}" "https://ffmpeg.org/releases/$FFMPEG.tar.xz"
fetch_git "$PLACEBO" https://github.com/haasn/libplacebo.git "$PLACEBO_COMMIT"
fetch "${archives[2]}" "https://snapshot.debian.org/archive/debian/$DEBIAN_SNAPSHOT/pool/main/libd/libdisplay-info/libdisplay-info_${DISPLAY_INFO##*-}.orig.tar.bz2"
fetch_git "$MPV" https://github.com/mpv-player/mpv.git "$MPV_COMMIT"
for archive in "${archives[@]}"; do
    if ! cached "$archive"; then
        echo "$archive: $(sha256sum "$sources/$archive" | cut -d' ' -f1) isn't in packaging/mpv/sources.sha256; check the source, then add it" >&2
        exit 1
    fi
    echo "$archive: OK"
    tar xf "$sources/$archive" -C "$work"
    cp "$sources/$archive" "$out/sources/"
done
export PKG_CONFIG_PATH=$prefix/lib/pkgconfig
export PKG_CONFIG_LIBDIR=/usr/lib/$(gcc -dumpmachine)/pkgconfig:/usr/share/pkgconfig
cd "$work/$FFMPEG"
./configure --prefix="$prefix" --libdir="$prefix/lib" \
    --enable-shared --disable-static --enable-pic \
    --disable-autodetect --disable-gpl --disable-nonfree \
    --disable-programs --disable-doc --disable-debug \
    --disable-encoders --disable-muxers --disable-devices --disable-avdevice --disable-postproc --disable-network \
    --enable-vaapi --enable-libdav1d --enable-zlib
make -j"$BUILD_JOBS"
make install
meson setup "$work/placebo-build" "$work/$PLACEBO" \
    --prefix="$prefix" --libdir=lib --buildtype=release --wrap-mode=nofallback \
    -Ddefault_library=shared -Dauto_features=disabled -Ddemos=false -Dtests=false \
    "-Dcpp_link_args=['-static-libstdc++', '-Wl,--exclude-libs,ALL', '-Wl,--gc-sections']" \
    -Dvulkan=disabled -Dshaderc=disabled -Dglslang=disabled
ninja -C "$work/placebo-build" -j"$BUILD_JOBS"
ninja -C "$work/placebo-build" install
meson setup "$work/display-build" "$work/$DISPLAY_INFO" \
    --prefix="$prefix" --libdir=lib --buildtype=release --wrap-mode=nofallback
ninja -C "$work/display-build" -j"$BUILD_JOBS"
ninja -C "$work/display-build" install
meson setup "$work/mpv-build" "$work/$MPV" \
    --prefix="$prefix" --libdir=lib --buildtype=release --wrap-mode=nofallback \
    -Dauto_features=disabled -Dgpl=false -Dlibmpv=true -Dcplayer=false -Dbuild-date=false \
    -Dlua=disabled -Djavascript=disabled -Dgl=enabled -Degl=enabled -Dplain-gl=enabled \
    -Dvaapi=enabled -Dvaapi-drm=enabled -Ddrm=enabled \
    -Dpipewire=disabled -Dpulse=enabled -Dalsa=enabled -Dzlib=enabled
ninja -C "$work/mpv-build" -j"$BUILD_JOBS"
ninja -C "$work/mpv-build" install
expat=$(sed -n 's/^expat=//p' /src/packaging/mpv/debian-sources.lock)
mkdir -p "$sources/debian"
(cd "$sources/debian" && apt-get source --download-only "expat=$expat" && grep '  expat_' /src/packaging/mpv/debian-sources.sha256 | sha256sum -c)
dpkg-source -x "$sources/debian/expat_${expat#*:}.dsc" "$work/expat"
cd "$work/expat/expat"
./buildconf.sh
./configure --prefix="$prefix" --libdir="$prefix/lib" --disable-static \
    --without-docbook --without-xmlwf --without-examples --without-tests \
    CFLAGS="$(dpkg-buildflags --get CFLAGS) -DXML_GE=1" CPPFLAGS="$(dpkg-buildflags --get CPPFLAGS)" \
    LDFLAGS="-Wl,-Bsymbolic-functions $(dpkg-buildflags --get LDFLAGS)"
sed -i '/define HAVE_ARC4RANDOM/d' expat_config.h
make -j"$BUILD_JOBS"
make install
python3 /src/scripts/stage-mpv.py "$prefix" "$out" "$work"
mkdir -p "$out/sources/build/scripts" "$out/sources/build/packaging/mpv"
cp /src/scripts/{lib.sh,build-mpv.sh,compile-mpv.sh,stage-mpv.py,check-bundle.py} "$out/sources/build/scripts/"
cp /src/packaging/mpv/{Dockerfile,sources.sha256,debian-sources.lock,debian-sources.sha256} "$out/sources/build/packaging/mpv/"
cp /src/rust-toolchain.toml "$out/sources/build/"
cat > "$out/sources/README" <<'REBUILD'
Filepad media runtime: corresponding sources and build definitions

The upstream source archives and Debian .dsc/original/patch archives in this
folder are the exact sources of the bundled libraries. SHA256SUMS covers all
files. Debian .dsc files also list the hashes of each Debian source archive.
The Debian copyright files and source package versions are in the AppImage's
usr/share/doc/filepad-media directory.

To rebuild the upstream media libraries on a matching Linux architecture:
  cp -a build media-build
  mkdir -p media-build/target/mpv-downloads
  cp ffmpeg-*.tar.xz libplacebo-*.tar.gz mpv-*.tar.gz libdisplay-info-*.tar.bz2 media-build/target/mpv-downloads/
  cd media-build
  scripts/build-mpv.sh
Docker and an internet connection for Debian build tools are required. The
build scripts record every configure/Meson option. To rebuild a Debian library,
use dpkg-source -x on its .dsc file and the package's debian/rules instructions;
its complete source, Debian patches and packaging are included here. The build
installs Debian packages from the snapshot.debian.org date in scripts/lib.sh,
so a fresh run gets the versions in the NOTICE.
REBUILD
(cd "$out/sources" && find . -type f ! -name SHA256SUMS -print0 | sort -z | xargs -0 sha256sum > SHA256SUMS)
