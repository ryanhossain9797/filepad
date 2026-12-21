root=$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)
FFMPEG=ffmpeg-7.1.6 PLACEBO=libplacebo-7.349.0 DISPLAY_INFO=libdisplay-info-0.2.0 MPV=mpv-0.41.0
PLACEBO_COMMIT=1fd3c7bde7b943fe8985c893310b5269a09b46c5 MPV_COMMIT=41f6a645068483470267271e1d09966ca3b9f413
BUILD_IMAGE=rust:1.99.1-bookworm@sha256:e6f2cff35d0f309acf8433b4f05878ed77092602c5065cc81801177da0bb3a9c
TEST_IMAGE=debian:trixie-slim@sha256:8aa5a7bf5a1955bddbe7d74fcdd0b91ab30e74362a8b73af672b0481b35b44a0
DEBIAN_SNAPSHOT=20261221T000000Z

toolchain() {
    local channel minimum
    channel=$(sed -n 's/^channel = "\(.*\)"$/\1/p' "$root/rust-toolchain.toml")
    minimum=$(sed -n '/^\[package\]/,/^\[/s/^rust-version = "\(.*\)"$/\1/p' "$root/Cargo.toml")
    if [[ $minimum != "$channel" ]]; then
        echo "rust-version in Cargo.toml is ${minimum:-missing} but rust-toolchain.toml pins $channel; set rust-version = \"$channel\"" >&2
        return 1
    fi
    echo "$channel"
}

build_image() {
    if [[ $BUILD_IMAGE != "rust:$(toolchain)-bookworm@sha256:"* ]]; then
        echo "BUILD_IMAGE in scripts/lib.sh isn't rust:$(toolchain)-bookworm; pin its digest" >&2
        return 1
    fi
    echo "$BUILD_IMAGE"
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
    docker build --quiet --build-arg "BASE=$TEST_IMAGE" --build-arg "TEST_UID=$(id -u)" --build-arg "TEST_GID=$(id -g)" \
        -t filepad-appimage-test -f "$root/packaging/mpv/test.Dockerfile" "$root/packaging/mpv" >/dev/null
}

start_weston() {
    local socket=$1 log=$2 backend=headless args=()
    shift 2
    local help
    help=$(weston --help 2>&1 || true)
    if [[ $help != *--renderer* ]]; then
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
