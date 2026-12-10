#!/usr/bin/env bash
set -euo pipefail
source "$(dirname "$0")/lib.sh"

findings=$(mktemp -d)
trap 'rm -rf "$findings"' EXIT
summary=${GITHUB_STEP_SUMMARY:-/dev/stdout}
count=0

finding() {
    count=$((count + 1))
    printf 'Security check: %s\n%s\n' "$1" "$2" >"$findings/$count"
    echo "found: $1"
}

newest() {
    git ls-remote --tags --refs "$1" | sed 's|.*refs/tags/||' | grep -E "^$2\$" | sort -V | tail -n1
}

ffmpeg=${FFMPEG#*-}
branch=$(cut -d. -f1,2 <<<"$ffmpeg")
point=$(newest https://git.ffmpeg.org/ffmpeg.git "n${branch//./\\.}(\.[0-9]+)?")
point=${point#n}
if [[ -n $point && $point != "$ffmpeg" ]]; then
    finding "FFmpeg $point" "FFmpeg $point is the newest point release of the $branch branch, and Filepad ships $ffmpeg. Point releases carry the branch's security fixes.

Update \`FFMPEG\` in \`scripts/lib.sh\` and its hash in \`packaging/mpv/sources.sha256\` after checking the tarball's signature (https://ffmpeg.org/releases/ffmpeg-$point.tar.xz.asc), then release."
fi

{
    echo "## Upstream media libraries"
    echo
    echo "| Library | Shipped | Newest release |"
    echo "|---|---|---|"
    echo "| FFmpeg | $ffmpeg | $(newest https://git.ffmpeg.org/ffmpeg.git 'n[0-9]+\.[0-9]+(\.[0-9]+)?' | sed 's/^n//') |"
    echo "| mpv | ${MPV#*-} | $(newest https://github.com/mpv-player/mpv.git 'v[0-9]+\.[0-9]+\.[0-9]+' | sed 's/^v//') |"
    echo "| libplacebo | ${PLACEBO#*-} | $(newest https://github.com/haasn/libplacebo.git 'v[0-9]+\.[0-9]+\.[0-9]+' | sed 's/^v//') |"
    echo "| libdisplay-info | ${DISPLAY_INFO##*-} | $(newest https://gitlab.freedesktop.org/emersion/libdisplay-info.git '[0-9]+\.[0-9]+\.[0-9]+') |"
    echo
} >>"$summary"

docker pull --quiet debian:bookworm-slim >/dev/null
updates=$(docker run --rm -v "$root/packaging/mpv/debian-sources.lock:/lock:ro" debian:bookworm-slim bash -c 'set -euo pipefail
    sed -i "s/^Types: deb$/Types: deb deb-src/" /etc/apt/sources.list.d/debian.sources
    apt-get update -qq >/dev/null
    while IFS="=" read -r source locked; do
        newest=$locked
        for version in $(apt-cache showsrc --only-source "$source" | sed -n "s/^Version: //p"); do
            if dpkg --compare-versions "$version" gt "$newest"; then
                newest=$version
            fi
        done
        if [[ $newest != "$locked" ]]; then
            printf "%s %s %s\n" "$source" "$locked" "$newest"
        fi
    done </lock')
while read -r source locked available; do
    [[ -n $source ]] || continue
    finding "Debian $source $available" "Debian 12 has $source $available, and Filepad bundles $locked. Review the changes (https://tracker.debian.org/pkg/$source), then move \`DEBIAN_SNAPSHOT\` in \`scripts/lib.sh\` to today and update \`packaging/mpv/debian-sources.lock\` and \`debian-sources.sha256\` (\`docs/media-runtime.md\`), then release."
done <<<"$updates"

toolchain=$(toolchain)
image=$(build_image)
docker pull --quiet "$image" >/dev/null
if ! advisories=$(docker run --rm -u "$(id -u):$(id -g)" -v "$root:/src:ro" -w /src \
    -e HOME=/tmp -e CARGO_HOME=/tmp/cargo -e CARGO_TARGET_DIR=/tmp/target -e "RUSTUP_TOOLCHAIN=$toolchain" \
    "$image" bash -c 'set -euo pipefail
        cargo install --quiet cargo-deny --version 0.20.2 --locked --root /tmp/tools
        /tmp/tools/bin/cargo-deny --locked --all-features --color never check advisories 2>&1' 2>&1); then
    if grep -qE '^(error|warning)\[' <<<"$advisories"; then
        finding "Rust advisories" "\`cargo deny check advisories\` fails on main with today's advisory database:

\`\`\`
${advisories:0:60000}
\`\`\`

Update the affected crates, or add a reasoned ignore to \`deny.toml\` if Filepad isn't affected, then release."
    else
        echo "$advisories" >&2
        exit 1
    fi
fi

{
    echo "## Findings"
    echo
    if ((count == 0)); then
        echo "None."
    else
        for file in "$findings"/*; do echo "- $(head -n1 "$file")"; done
    fi
} >>"$summary"

report() {
    if ((count > 0)); then
        echo "::error::The security check found $count problem(s); see the security-check issues"
        exit 1
    fi
}

[[ -n ${SECURITY_ISSUES:-} ]] || {
    report
    exit 0
}
: "${SECURITY_ASSIGNEE:?SECURITY_ISSUES needs SECURITY_ASSIGNEE, the account to assign the issues to}"
gh label create security-check --color B60205 --description "Opened by the weekly security check" --force >/dev/null
open=$(gh issue list --label security-check --state open --limit 200 --json number,title --jq '.[] | "\(.number)\t\(.title)"')
reported=()
for file in "$findings"/*; do
    [[ -e $file ]] || continue
    title=$(head -n1 "$file")
    reported+=("$title")
    number=$(awk -F'\t' -v title="$title" '$2 == title { print $1 }' <<<"$open")
    if [[ -n $number ]]; then
        gh issue edit "$number" --add-assignee "$SECURITY_ASSIGNEE" --body-file <(tail -n +2 "$file") >/dev/null
    else
        gh issue create --title "$title" --label security-check --assignee "$SECURITY_ASSIGNEE" --body-file <(tail -n +2 "$file")
    fi
done
while IFS=$'\t' read -r number title; do
    [[ -n $number ]] || continue
    if ! printf '%s\n' "${reported[@]}" | grep -qxF "$title"; then
        gh issue close "$number" --comment "The weekly security check no longer reports this: it was fixed, or a newer finding replaced it."
    fi
done <<<"$open"
report
