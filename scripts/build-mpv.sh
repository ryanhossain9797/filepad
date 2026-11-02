#!/usr/bin/env bash
set -euo pipefail
export BUILDX_NO_DEFAULT_ATTESTATIONS=1

root=$(cd "$(dirname "$0")/.." && pwd)
arch=${1:-$(uname -m)}
case $arch in
    x86_64|aarch64) ;;
    *) echo "usage: $0 [x86_64|aarch64]" >&2; exit 2 ;;
esac
[[ $arch == "$(uname -m)" ]] || { echo "Build $arch on a matching runner." >&2; exit 2; }
toolchain=$(sed -n 's/^channel = "\(.*\)"$/\1/p' "$root/rust-toolchain.toml")
out=$root/target/mpv/$arch
mkdir -p "$root/target/mpv-downloads" "$out"
image=filepad-mpv:$toolchain
docker build --quiet --tag "$image" --build-arg "TOOLCHAIN=$toolchain" -f "$root/packaging/mpv/Dockerfile" "$root/packaging/mpv" >/dev/null
key=$(cat "$root/scripts/build-mpv.sh" "$root/scripts/compile-mpv.sh" \
    "$root/scripts/stage-mpv.py" "$root/scripts/check-bundle.py" "$root/packaging/mpv/Dockerfile" "$root/packaging/mpv/"*.sha256 "$root/packaging/mpv/"*.lock "$root/rust-toolchain.toml" <(docker image inspect --format "{{.Id}}" "$image") | sha256sum | cut -d' ' -f1)
if [[ -f $out/build-key && $(cat "$out/build-key") == "$key" ]]; then
    echo "using cached libmpv ($arch)"
    exit 0
fi
docker run --rm -u "$(id -u):$(id -g)" -v "$root:/src" -w /src \
    -e "MPV_ARCH=$arch" -e "BUILD_JOBS=${BUILD_JOBS:-$(nproc)}" \
    "$image" bash scripts/compile-mpv.sh
printf '%s\n' "$key" > "$out/build-key"
