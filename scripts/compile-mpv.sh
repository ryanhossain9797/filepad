#!/usr/bin/env bash
set -euo pipefail

arch=${MPV_ARCH:?run scripts/build-mpv.sh instead}
export FFMPEG=ffmpeg-7.1.5 PLACEBO=libplacebo-7.349.0 DISPLAY_INFO=libdisplay-info-0.2.0 MPV=mpv-0.41.0
work=/src/target/mpv-work/$arch
prefix=$work/install
out=/src/target/mpv/$arch
sources=/src/target/mpv-downloads
rm -rf "$work" "$out"
mkdir -p "$work" "$out/sources" "$prefix"
fetch() {
    local name=$1 url=$2
    if [[ ! -f $sources/$name ]]; then
        curl --retry 3 -fL "$url" -o "$sources/$name.part"
        mv "$sources/$name.part" "$sources/$name"
    fi
}
archives=("$FFMPEG.tar.xz" "$PLACEBO.tar.gz" "$DISPLAY_INFO.tar.bz2" "$MPV.tar.gz")
fetch "${archives[0]}" "https://ffmpeg.org/releases/$FFMPEG.tar.xz"
fetch "${archives[1]}" "https://codeload.github.com/haasn/libplacebo/tar.gz/refs/tags/v${PLACEBO#*-}"
fetch "${archives[2]}" "https://deb.debian.org/debian/pool/main/libd/libdisplay-info/libdisplay-info_${DISPLAY_INFO##*-}.orig.tar.bz2"
fetch "${archives[3]}" "https://codeload.github.com/mpv-player/mpv/tar.gz/refs/tags/v${MPV#*-}"
(cd "$sources" && sha256sum -c /src/packaging/mpv/sources.sha256)
for archive in "${archives[@]}"; do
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
    -Dpipewire=enabled -Dpulse=enabled -Dalsa=enabled -Dzlib=enabled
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
its complete source, Debian patches and packaging are included here. Debian
repository updates can change the prebuilt dependency versions on a fresh run;
use the supplied Debian sources to reproduce the versions in the NOTICE.
REBUILD
(cd "$out/sources" && find . -type f ! -name SHA256SUMS -print0 | sort -z | xargs -0 sha256sum > SHA256SUMS)
