#!/usr/bin/env bash
set -euo pipefail

here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
for tool in resvg usvg; do
    if [[ $("$tool" --version 2>/dev/null) != 0.50.0 ]]; then
        echo "$tool 0.50.0 is needed: cargo install $tool --version 0.50.0 --locked" >&2
        exit 1
    fi
done
if ! fc-list : family | grep -qx Ubuntu; then
    echo "the Ubuntu font is needed for the wordmark" >&2
    exit 1
fi
work=$(mktemp -d)
trap 'rm -rf "$work"' EXIT

defs() {
    cat <<'EOF'
<defs>
  <symbol id="text" viewBox="0 0 78 100"><rect width="78" height="100" rx="5" fill="#d8d8d8"/><path d="M56 0L78 22H56z" fill="#9a9a9a" opacity=".45"/><path d="M12 42h54M12 54h54M12 66h54M12 78h32" stroke="#9a9a9a" stroke-width="4.5"/></symbol>
  <symbol id="code" viewBox="0 0 78 100"><rect width="78" height="100" rx="5" fill="#7fb2f0"/><path d="M56 0L78 22H56z" fill="#1f3a5c" opacity=".45"/><path d="M28 48L16 60l12 12M50 48l12 12-12 12M43 44l-8 32" stroke="#1f3a5c" stroke-width="5.5" fill="none" stroke-linejoin="round" stroke-linecap="round"/></symbol>
  <symbol id="image" viewBox="0 0 78 100"><rect width="78" height="100" rx="5" fill="#7bc67b"/><path d="M56 0L78 22H56z" fill="#1e4d24" opacity=".45"/><circle cx="52" cy="42" r="7" fill="#1e4d24"/><path d="M12 86l20-30 12 16 8-10 14 24z" fill="#1e4d24"/></symbol>
  <symbol id="video" viewBox="0 0 78 100"><rect width="78" height="100" rx="5" fill="#e57373"/><path d="M56 0L78 22H56z" fill="#5a1e1e" opacity=".45"/><path d="M28 42v36l28-18z" fill="#5a1e1e"/></symbol>
  <symbol id="audio" viewBox="0 0 78 100"><rect width="78" height="100" rx="5" fill="#b48ee0"/><path d="M56 0L78 22H56z" fill="#3e2a5c" opacity=".45"/><circle cx="31" cy="76" r="9" fill="#3e2a5c"/><path d="M36 76V40l20 6v10l-15-4" fill="none" stroke="#3e2a5c" stroke-width="5.5" stroke-linejoin="round"/></symbol>
  <symbol id="archive" viewBox="0 0 78 100"><rect width="78" height="100" rx="5" fill="#c9a27a"/><path d="M56 0L78 22H56z" fill="#5a4027" opacity=".45"/><path d="M33 26h7v8h-7zM40 34h7v8h-7zM33 42h7v8h-7zM40 50h7v8h-7zM33 58h7v8h-7z" fill="#5a4027"/><rect x="31" y="68" width="18" height="18" rx="3" fill="#5a4027"/></symbol>
  <symbol id="exe" viewBox="0 0 78 100"><rect width="78" height="100" rx="5" fill="#4fc1d1"/><path d="M56 0L78 22H56z" fill="#14474f" opacity=".45"/><path d="M16 46l14 13-14 13M36 74h24" stroke="#14474f" stroke-width="6" fill="none" stroke-linejoin="round" stroke-linecap="round"/></symbol>
  <symbol id="doc" viewBox="0 0 78 100"><rect width="78" height="100" rx="5" fill="#f0a060"/><path d="M56 0L78 22H56z" fill="#5c3518" opacity=".45"/><rect x="12" y="34" width="54" height="12" rx="2" fill="#5c3518"/><path d="M12 58h54M12 70h54M12 82h36" stroke="#5c3518" stroke-width="4.5"/></symbol>
  <symbol id="folder" viewBox="0 0 100 78"><rect width="42" height="24" rx="5" fill="#e8b34b"/><rect y="12" width="100" height="66" rx="6" fill="#e8b34b"/></symbol>
  <symbol id="brand" viewBox="0 0 256 256">
    <path d="M40 76a12 12 0 0 1 12-12h52l20 20h80a12 12 0 0 1 12 12v92a12 12 0 0 1-12 12H52a12 12 0 0 1-12-12z" fill="#e8b34b"/>
    <circle cx="160" cy="150" r="10" fill="#1b1b1b"/><circle cx="184" cy="150" r="10" fill="#1b1b1b"/>
    <path d="M66 144h12v-12h12v12h12v12h-12v12H78v-12H66z" fill="#1b1b1b"/>
  </symbol>
</defs>
EOF
}

kinds=(folder text video folder image audio code folder archive doc exe folder image video text folder audio code)
widths=(70 54 82 62 46 76 58 66 50 72 60 80 48 68 56 74 52 64)

tile() {
    local x=$1 y=$2 cw=$3 ch=$4 i=$5 selected=$6
    local kind=${kinds[i % ${#kinds[@]}]} width=${widths[i % ${#widths[@]}]}
    local size=$((ch * 42 / 100)) cx=$((x + cw / 2)) top=$((y + ch * 18 / 100))
    local label="#4a4a4a"
    if ((selected)); then
        label="#d6eefa"
        echo "<rect x=\"$((x + 6))\" y=\"$((y + 6))\" width=\"$((cw - 12))\" height=\"$((ch - 12))\" rx=\"8\" fill=\"#00587f\" stroke=\"#a9dcf5\" stroke-width=\"2.5\"/>"
    fi
    if [[ $kind == folder ]]; then
        echo "<use href=\"#folder\" x=\"$((cx - size / 2))\" y=\"$((top + size / 10))\" width=\"$size\" height=\"$((size * 78 / 100))\"/>"
    else
        local page=$((size * 78 / 100))
        echo "<use href=\"#$kind\" x=\"$((cx - page / 2))\" y=\"$top\" width=\"$page\" height=\"$size\"/>"
    fi
    local line=$((cw * width / 100 * 6 / 10))
    echo "<rect x=\"$((cx - line / 2))\" y=\"$((top + size + ch * 8 / 100))\" width=\"$line\" height=\"$((ch * 5 / 100))\" rx=\"$((ch * 25 / 1000))\" fill=\"$label\"/>"
}

grid() {
    local x0=$1 y0=$2 cols=$3 rows=$4 cw=$5 ch=$6 offset=$7 selected=${8:--1}
    local r c i
    for ((r = 0; r < rows; r++)); do
        for ((c = 0; c < cols; c++)); do
            i=$((r * cols + c))
            tile $((x0 + c * cw)) $((y0 + r * ch)) "$cw" "$ch" $((i + offset)) $((i == selected))
        done
    done
}

wordmark() {
    local x=$1 y=$2 size=$3 anchor=$4
    echo "<text x=\"$x\" y=\"$y\" font-family=\"Ubuntu\" font-weight=\"500\" font-size=\"$size\" fill=\"#f2f2f2\" text-anchor=\"$anchor\" letter-spacing=\"$((size / 40))\">Filepad</text>"
}

{
    echo '<svg xmlns="http://www.w3.org/2000/svg" width="1920" height="620" viewBox="0 0 1920 620">'
    defs
    cat <<'EOF'
<linearGradient id="fadeL" x1="0" x2="1" y1="0" y2="0"><stop offset="0" stop-color="#151515" stop-opacity=".97"/><stop offset=".42" stop-color="#151515" stop-opacity=".55"/><stop offset=".7" stop-color="#151515" stop-opacity="0"/></linearGradient>
<linearGradient id="fadeB" x1="0" x2="0" y1="0" y2="1"><stop offset=".55" stop-color="#151515" stop-opacity="0"/><stop offset="1" stop-color="#151515" stop-opacity=".85"/></linearGradient>
<rect width="1920" height="620" fill="#151515"/>
<rect x="-40" y="24" width="2000" height="640" rx="22" fill="#232323"/>
EOF
    grid 0 40 12 4 160 150 0 21
    echo '<rect width="1920" height="620" fill="url(#fadeL)"/><rect width="1920" height="620" fill="url(#fadeB)"/></svg>'
} >"$work/hero.svg"

{
    echo '<svg xmlns="http://www.w3.org/2000/svg" width="600" height="900" viewBox="0 0 600 900">'
    defs
    cat <<'EOF'
<linearGradient id="fade" x1="0" x2="0" y1="0" y2="1"><stop offset="0" stop-color="#151515" stop-opacity=".1"/><stop offset=".42" stop-color="#151515" stop-opacity=".75"/><stop offset=".56" stop-color="#151515" stop-opacity="1"/></linearGradient>
<rect width="600" height="900" fill="#151515"/>
<rect x="24" y="24" width="552" height="852" rx="22" fill="#232323"/>
EOF
    grid 30 40 3 5 180 150 3 4
    echo '<rect width="600" height="900" fill="url(#fade)"/>'
    echo '<use href="#brand" x="150" y="420" width="300" height="300"/>'
    wordmark 300 790 104 middle
    echo '</svg>'
} >"$work/cover.svg"

{
    echo '<svg xmlns="http://www.w3.org/2000/svg" width="920" height="430" viewBox="0 0 920 430">'
    defs
    cat <<'EOF'
<linearGradient id="fade" x1="0" x2="1" y1="0" y2="0"><stop offset="0" stop-color="#151515" stop-opacity="1"/><stop offset=".45" stop-color="#151515" stop-opacity=".95"/><stop offset=".8" stop-color="#151515" stop-opacity=".55"/><stop offset="1" stop-color="#151515" stop-opacity=".3"/></linearGradient>
<rect width="920" height="430" fill="#151515"/>
<rect x="20" y="20" width="880" height="390" rx="20" fill="#232323"/>
EOF
    grid 20 26 7 3 130 128 7
    echo '<rect width="920" height="430" fill="url(#fade)"/>'
    echo '<use href="#brand" x="40" y="75" width="280" height="280"/>'
    wordmark 318 258 128 start
    echo '</svg>'
} >"$work/wide.svg"

{
    echo '<svg xmlns="http://www.w3.org/2000/svg" width="1013" height="213" viewBox="42 100 1013 213">'
    defs
    echo '<use href="#brand" x="-20" y="0" width="400" height="400"/>'
    echo '<text x="370" y="262" font-family="Ubuntu" font-weight="500" font-size="200" fill="#f2f2f2" letter-spacing="5">Filepad</text>'
    echo '</svg>'
} >"$work/logo.svg"

for name in cover wide hero logo; do
    usvg "$work/$name.svg" "$here/$name.svg"
    resvg "$here/$name.svg" "$here/$name.png"
done
resvg -w 512 -h 512 "$here/../filepad.svg" "$here/icon.png"
ls -l "$here"/*.png
