#!/usr/bin/env bash
set -euo pipefail
export BUILDX_NO_DEFAULT_ATTESTATIONS=1

root=$(cd "$(dirname "$0")/.." && pwd)
arch=$(uname -m)
if [[ $# -ne 0 || $(uname -s) != Linux || ! $arch =~ ^(x86_64|aarch64)$ ]]; then
    echo "usage: $0 on an x86_64 or aarch64 Linux machine" >&2
    exit 2
fi
cd "$root"
docker info >/dev/null
version=$(python3 -c 'import tomllib; print(tomllib.load(open("Cargo.toml", "rb"))["package"]["version"])')
dist=$root/target/dist/$version/$arch
mkdir -p "$dist" "$root/target/appimage/cargo-home" "$root/target/checks"
rm -f "$dist/Filepad-$arch.AppImage" "$dist/Filepad-media-sources-$arch.tar.xz" "$dist/COMMIT"
commit=$(git rev-parse HEAD)
dirty=$(git status --porcelain)
"$root/scripts/build-mpv.sh" "$arch"
toolchain=$(sed -n 's/^channel = "\(.*\)"$/\1/p' "$root/rust-toolchain.toml")
image=filepad-checks:$toolchain
docker build --tag "$image" --build-arg "TOOLCHAIN=$toolchain" \
    --build-arg "TEST_UID=$(id -u)" --build-arg "TEST_GID=$(id -g)" \
    -f "$root/packaging/checks.Dockerfile" "$root/packaging"
docker run --rm -u "$(id -u):$(id -g)" -v "$root:/src" -w /src \
    -e HOME=/tmp -e CARGO_HOME=/src/target/appimage/cargo-home \
    -e CARGO_TARGET_DIR=/src/target/checks -e "RUSTUP_TOOLCHAIN=$toolchain" \
    "$image" bash -c 'set -euo pipefail
        cargo fmt --check
        uncomment --check --remove-doc .
        cargo deny --locked --all-features check
        cargo clippy --locked --all-targets -- -D warnings
        cargo clippy --locked --all-targets --all-features -- -D warnings
        cargo clippy --locked --target x86_64-pc-windows-gnu -- -D warnings
        cargo clippy --locked --target x86_64-pc-windows-gnu --all-features -- -D warnings
        cargo test --locked --all-features'
"$root/scripts/test-appimage.sh" "$arch"
"$root/scripts/build-appimage.sh" "$arch"
"$root/scripts/smoke-appimage.sh" "$arch"
if [[ -n $dirty ]]; then
    echo "Linux checks passed ($arch). The tree has uncommitted changes, so no release assets were written."
    exit 0
fi
cp -p "target/Filepad-$arch.AppImage" "target/Filepad-media-sources-$arch.tar.xz" "$dist/"
printf '%s\n' "$commit" > "$dist/COMMIT"
echo "Linux checks passed ($arch). Manual release assets for $commit: $dist"
