#!/usr/bin/env bash
set -euo pipefail

root=$(cd "$(dirname "$0")/.." && pwd)
if [[ -z ${BIN:-} ]]; then
    cargo build --quiet --locked --features dev-tools --manifest-path "$root/Cargo.toml"
fi
bin=${BIN:-$root/target/debug/filepad}
work=$(mktemp -d)
trap 'rm -rf "$work"' EXIT
printf 'pcm.!default { type null }\n' >"$work/asound.conf"
export ALSA_CONFIG_PATH=$work/asound.conf
export PULSE_SERVER=unix:$work/no-pulse
wait_steps=$(printf 'wait %.0s' $(seq 25))
failed=0
traced=$work/traced
printf '#!/bin/sh\nexec strace --seccomp-bpf -ff -qq -e trace=socket,connect -o "$FILEPAD_TRACE" "$FILEPAD_TRACED" "$@"\n' >"$traced"
chmod +x "$traced"
github=192.0.2.1

internet_sockets() {
    cat "$1".* 2>/dev/null | awk -v allowed="inet_addr(\"$github\")" '
        /socket\(AF_INET6?,/ { open[$NF] = $0; next }
        /connect\(/ && /sa_family=AF_INET6?/ {
            fd = $0
            sub(/^[^(]*\(/, "", fd)
            sub(/,.*/, "", fd)
            if (index($0, allowed)) { delete open[fd]; next }
            print
            next
        }
        END { for (fd in open) print open[fd] }
    '
}

scenario() {
    local name=$1 script=$2 check=$3 setup=${4:-}
    local home=$work/$name shot=$work/$1.ppm trace=$work/$1.strace
    mkdir -p "$home/a" "$home/b"
    printf 'hello\n' >"$home/a/note.txt"
    (cd "$home" && eval "$setup")
    if ! HOME=$home SHELL=/bin/bash XDG_CACHE_HOME=$work/cache XDG_CONFIG_HOME=$home/.config \
        BIN=$traced FILEPAD_TRACED=$bin FILEPAD_TRACE=$trace FILEPAD_SCREENSHOT_DELAY_MS=${DELAY_MS:-1000} \
        FILEPAD_SCRIPT=$script timeout --kill-after=10 120 "$root/scripts/headless-shot.sh" "$work/$name.ppm" \
        >"$work/$name.log" 2>&1; then
        echo "FAIL $name: Filepad didn't run to the end"
        failed=1
    elif grep -q panicked "$work/$name.log"; then
        echo "FAIL $name: panicked"
        failed=1
    elif internet_sockets "$trace" >"$work/$name.net" && [[ -s $work/$name.net ]]; then
        echo "FAIL $name: opened an internet socket"
        cat "$work/$name.net"
        failed=1
    elif [[ ! -s $work/$name.ppm ]]; then
        echo "FAIL $name: no screenshot"
        failed=1
    elif ! (cd "$home" && eval "$check"); then
        echo "FAIL $name: $check"
        failed=1
    else
        echo "ok   $name"
        return
    fi
    sed 's/^/    /' "$work/$name.log"
    if [[ -n ${E2E_ARTIFACTS:-} ]]; then
        mkdir -p "$E2E_ARTIFACTS"
        cp "$work/$name.log" "$E2E_ARTIFACTS/" 2>/dev/null || true
        cp "$work/$name.ppm" "$E2E_ARTIFACTS/" 2>/dev/null || true
        cp "$trace".* "$E2E_ARTIFACTS/" 2>/dev/null || true
    fi
}

W=$wait_steps
scenario starts "$W" 'grep -q "Filepad screenshot maximized: true" "$work/$name.log" && grep -q "Filepad screenshot fullscreen: false" "$work/$name.log" && cat "$work/$name.strace".* | grep -q "inet_addr(\"$github\")"'
for dimensions in 1920x1080 3840x2160; do
    WIDTH=${dimensions%x*} HEIGHT=${dimensions#*x} scenario "maximized_$dimensions" "$W" \
        'grep -q "Filepad screenshot maximized: true" "$work/$name.log" && grep -q "Filepad screenshot fullscreen: false" "$work/$name.log" && read -r image_width image_height < <(head -n2 "$shot" | tail -n1) && [[ $image_width -eq $WIDTH && $image_height -le $HEIGHT && $image_height -ge $((HEIGHT - 100)) ]]'
done
scenario paste "a $W start $W right a $W b $W right a $W right right right a $W a $W $W" \
    '[[ $(cat b/note.txt) == hello ]]'
scenario new_folder "up right right a $W up up up up up a $W" '[[ -d "New folder" ]]'
scenario keyboard_name "up right right a $W a right a right right right right right right a $W" '[[ -d gh ]]'
scenario terminal "up right right right a $W type:touch\$IFS'made-by-shell' enter $W $W" \
    '[[ -f made-by-shell ]]'
scenario terminal_keyboard "up right right right a $W down left left left left left a right right right right right right right right right a left left left left left left left left left a right right a up right right right right right right right right right right a $W $W" \
    '[[ -f x ]]'
LD_PRELOAD="$work/ubuntu12_64/gameoverlayrenderer.so:libm.so.6" scenario terminal_env \
    "up right right right a $W type:env>child-env enter $W $W" \
    '[[ -f child-env ]] && ! grep -q "^LD_LIBRARY_PATH=" child-env && grep -qx "LD_PRELOAD=libm.so.6" child-env && ! grep -q gameoverlayrenderer child-env'
for scale in 1280x800:1.000 1920x1080:1.350 3840x2160:2.700; do
    dimensions=${scale%:*}
    KIOSK=1 WINIT_X11_SCALE_FACTOR=2.25 WIDTH=${dimensions%x*} HEIGHT=${dimensions#*x} \
        scenario "kiosk_$dimensions" "$W" \
        'grep -q "Filepad screenshot pixels per point: ${scale#*:}" "$work/$name.log" && read -r image_width image_height < <(head -n2 "$shot" | tail -n1) && [[ $image_width -eq $WIDTH && $image_height -eq $HEIGHT ]]'
done
scenario hidden_files "left left left left left left left a right right right a $W" \
    'grep -q "show_hidden = false" .config/filepad/settings.toml'
scenario zoom "left left left left left left left a a a a a a a a a a a $W" \
    'grep -q "= 200" .config/filepad/settings.toml && ! grep -q "Unknown display" .config/filepad/settings.toml && cmp <(head -n2 "$shot") <(head -n2 "$work/starts.ppm")'
scenario editor "a $W start $W down a $W type:edited $W up up up up up a $W" \
    '[[ $(cat a/note.txt) == editedhello ]]'

video_shown() {
    awk -v least="$1" '/^Filepad screenshot vivid:/ && $4 > least { shown = 1 } END { exit !shown }' "$work/$name.log"
}

bars=$root/tests/data/bars.png
scenario viewer "right right start $W a $W $W $W" 'video_shown 0.3' "cp '$bars' ."

clip=$root/tests/data/clip.mp4
scenario player "right right start $W a $W $W $W" 'video_shown 0.15' "cp '$clip' ."
FILEPAD_MPV_DIAGNOSTICS=1 scenario player_controls "right right start $W a $W a $W right $W" \
    'video_shown 0.15 && grep -q "Filepad player command: TogglePause" "$work/$name.log"' \
    "cp '$clip' ."
scenario player_again "right right start $W a $W b b $W start $W a $W $W" 'video_shown 0.15' \
    "cp '$clip' ."

FILEPAD_MPV_DIAGNOSTICS=1 scenario player_volume \
    "right right a $W a $W right a down a a b b $W a $W a $W right a down b $W" \
    'video_shown 0.15 && grep -q "Filepad player command: Volume(95.0)" "$work/$name.log" && grep -q "Filepad player command: Volume(90.0)" "$work/$name.log" && grep -q "Filepad player command: Mute(true)" "$work/$name.log" && grep -q "Filepad player command: Mute(false)" "$work/$name.log" && grep -q "player_volume = 90.0" .config/filepad/settings.toml' \
    "cp '$clip' ."

FILEPAD_MPV_DIAGNOSTICS=1 scenario player_saved_volume \
    "right right a $W a $W right a down b $W" \
    'video_shown 0.15 && grep -q "Filepad player command: Volume(30.0)" "$work/$name.log" && grep -q "player_volume = 30.0" .config/filepad/settings.toml' \
    "cp '$clip' .; mkdir -p .config/filepad; printf 'show_hidden = false\\nplayer_volume = 35.0\\n' > .config/filepad/settings.toml"

tracks=$root/tests/data/tracks.mkv
FILEPAD_MPV_DIAGNOSTICS=1 scenario player_tracks \
    "right right start $W a $W a right right a right a down right a left left a $W" \
    'video_shown 0.15 && grep -q "Filepad player command: Audio(2)" "$work/$name.log" && grep -q "Filepad player command: Subtitle(Some(2))" "$work/$name.log" && grep -q "Filepad player command: Subtitle(None)" "$work/$name.log"' \
    "cp '$tracks' ."
scenario player_fullscreen \
    "right right start $W a $W right right right a $W" \
    'video_shown 0.15 && grep -q "Filepad screenshot fullscreen: true" "$work/$name.log"' \
    "cp '$clip' ."
scenario player_fullscreen_hide \
    "right right start $W a $W right right right a $W b $W" \
    'video_shown 0.15 && grep -q "Filepad screenshot fullscreen: true" "$work/$name.log"' \
    "cp '$clip' ."
scenario player_fullscreen_back \
    "right right start $W a $W right right right a $W b b $W" \
    '! video_shown 0.15 && grep -q "Filepad screenshot fullscreen: false" "$work/$name.log" && [[ -f clip.mp4 ]]' \
    "cp '$clip' ."

FILEPAD_MPV_DIAGNOSTICS=1 scenario subtitle_sync \
    "right right start $W a $W a right right a down right right right a $W left left $W" \
    'grep -q "Filepad player command: SubtitleDelay(-0.2)" "$work/$name.log" && grep -q "Filepad player command: SubtitleDelay(-0.1)" "$work/$name.log"' \
    "cp '$tracks' ."

lures='printf "# mpv EDL v0\nhttp://192.0.2.1/a.mp4,0,1\n" >edl.mp4
printf "#EXTM3U\n#EXT-X-TARGETDURATION:2\n#EXTINF:2,\nhttp://example.com/a.ts\n#EXT-X-ENDLIST\n" >hls.mp4
printf "#EXTM3U\nhttp://example.com/b.mp4\n" >playlist.mp4'
scenario offline "right right start $W a $W $W" '[[ -f edl.mp4 ]]' "$lures"

audio=$root/tests/data/tone.flac
FILEPAD_MPV_DIAGNOSTICS=1 scenario player_audio \
    "right right start $W a $W a up right $W b b $W start $W a $W right a down a a b $W" \
    'grep -q "Filepad media loaded: audio-only" "$work/$name.log" && grep -q "Filepad player command: TogglePause" "$work/$name.log" && grep -q "Filepad player command: Seek(10.0)" "$work/$name.log" && grep -q "Filepad player command: Volume(95.0)" "$work/$name.log" && [[ $(grep -c "Filepad media loaded: audio-only" "$work/$name.log") -eq 2 ]]' \
    "cp '$audio' ."

exit "$failed"
