root=$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)
FFMPEG=ffmpeg-7.1.6 PLACEBO=libplacebo-7.349.0 DISPLAY_INFO=libdisplay-info-0.2.0 MPV=mpv-0.41.0

toolchain() {
    sed -n 's/^channel = "\(.*\)"$/\1/p' "$root/rust-toolchain.toml"
}

version() {
    sed -n '/^\[package\]/,/^\[/s/^version = "\(.*\)"$/\1/p' "$root/Cargo.toml"
}

check_arch() {
    case $1 in
        x86_64|aarch64) ;;
        *) echo "usage: $0 [x86_64|aarch64]" >&2; exit 2 ;;
    esac
}

test_image() {
    docker build --quiet --build-arg "TEST_UID=$(id -u)" --build-arg "TEST_GID=$(id -g)" \
        -t filepad-appimage-test -f "$root/packaging/mpv/test.Dockerfile" "$root/packaging/mpv" >/dev/null
}

start_weston() {
    local socket=$1 log=$2 backend=headless args=()
    shift 2
    if [[ $(weston --version | grep -oE '[0-9]+' | head -n1) -lt 10 ]]; then
        backend=headless-backend.so
        for arg; do
            case $arg in
                --renderer=*) args+=("--use-${arg#--renderer=}") ;;
                *) args+=("$arg") ;;
            esac
        done
        set -- "${args[@]}"
    fi
    weston -B "$backend" -S "$socket" --idle-time=0 "$@" >"$log" 2>&1 &
    weston_pid=$!
    for _ in $(seq 100); do
        [[ -S $XDG_RUNTIME_DIR/$socket ]] && return
        sleep 0.05
    done
    cat "$log" >&2
    return 1
}

xwayland_display() {
    local log=$1 display
    for _ in $(seq 100); do
        display=$(sed -nE 's/.*xserver listening on display (:[0-9]+).*/\1/p' "$log" | tail -1)
        [[ -n $display ]] && { echo "$display"; return; }
        sleep 0.05
    done
    cat "$log" >&2
    return 1
}
