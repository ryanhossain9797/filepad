#!/usr/bin/env bash
set -euo pipefail

assets=$1
tag=$2
root=$(cd "$(dirname "$0")/.." && pwd)
public=$root/packaging/minisign.pub
archive=minisign-0.12-linux.tar.gz

if [[ -z ${MINISIGN_SECRET_KEY:-} ]]; then
    echo "MINISIGN_SECRET_KEY is empty, so the release can't be signed" >&2
    exit 1
fi

tools=$(mktemp -d)
trap 'rm -rf "$tools"' EXIT
curl -fsSL -o "$tools/$archive" "https://github.com/jedisct1/minisign/releases/download/0.12/$archive"
(cd "$tools" && grep "  $archive\$" "$root/packaging/minisign.sha256" | sha256sum -c --quiet)
tar xzf "$tools/$archive" -C "$tools" "minisign-linux/$(uname -m)/minisign"
minisign=$tools/minisign-linux/$(uname -m)/minisign
(umask 077 && printf '%s\n' "$MINISIGN_SECRET_KEY" >"$tools/key")

cd "$assets"
rm -f SHA256SUMS SHA256SUMS.minisig
find . -maxdepth 1 -type f -printf '%f\n' | LC_ALL=C sort | xargs -d '\n' sha256sum -- >"$tools/sums"
mv "$tools/sums" SHA256SUMS
"$minisign" -S -s "$tools/key" -m SHA256SUMS -t "Filepad $tag"
rm "$tools/key"
[[ $("$minisign" -V -p "$public" -m SHA256SUMS -Q) == "Filepad $tag" ]]
