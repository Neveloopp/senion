#!/usr/bin/env sh
# Senion installer.
#
# Order of preference:
#   1. SENION_BIN (explicit binary)
#   2. bin/sen shipped next to this script
#   3. release asset senion-<version>-<os>-<arch>.tar.gz
#   4. cargo build --release from the current source tree
#
# Environment:
#   SENION_INSTALL    destination directory (default: $HOME/.local/bin)
#   SENION_VERSION    release version (default: Cargo.toml or 1.0.0)
#   SENION_BIN        explicit binary to install
#   SENION_FORCE_BUILD=1  skip local/download and build with Cargo
#   SENION_NO_BUILD=1     fail instead of building
#   SENION_REPO       GitHub repository (default: senion-lang/senion)

set -eu

SCRIPT_DIR=$(CDPATH= cd -- "$(dirname -- "$0")" && pwd)
REPO=${SENION_REPO:-senion-lang/senion}
DEST=${SENION_INSTALL:-${HOME:-.}/.local/bin}

info() { printf '%s\n' "$*"; }
fail() { printf 'error: %s\n' "$*" >&2; exit 1; }

detect_version() {
    if [ -n "${SENION_VERSION:-}" ]; then
        printf '%s' "$SENION_VERSION"
        return
    fi
    if [ -f "$SCRIPT_DIR/Cargo.toml" ]; then
        version=$(sed -n 's/^version[[:space:]]*=[[:space:]]*"\([^"]*\)".*/\1/p' "$SCRIPT_DIR/Cargo.toml" | head -n 1)
        if [ -n "$version" ]; then
            printf '%s' "$version"
            return
        fi
    fi
    printf '1.0.0'
}

detect_platform() {
    os=$(uname -s 2>/dev/null | tr '[:upper:]' '[:lower:]')
    case "$os" in
        linux*) os=linux ;;
        darwin*) os=macos ;;
        mingw*|msys*|cygwin*) os=windows ;;
        *) fail "unsupported operating system: $os" ;;
    esac

    arch=$(uname -m 2>/dev/null)
    case "$arch" in
        x86_64|amd64) arch=x86_64 ;;
        arm64|aarch64) arch=aarch64 ;;
        *) fail "unsupported architecture: $arch" ;;
    esac

    printf '%s-%s' "$os" "$arch"
}

native_exe() {
    case "$1" in
        windows-*) printf 'sen.exe' ;;
        *) printf 'sen' ;;
    esac
}

works() {
    [ -f "$1" ] && [ -x "$1" ] && "$1" version >/dev/null 2>&1
}

VERSION=$(detect_version)
PLATFORM=$(detect_platform)
EXE=$(native_exe "$PLATFORM")
TMPDIR_SENION=""

cleanup() {
    if [ -n "$TMPDIR_SENION" ] && [ -d "$TMPDIR_SENION" ]; then
        rm -rf "$TMPDIR_SENION"
    fi
}
trap cleanup EXIT INT TERM

download_binary() {
    asset="senion-${VERSION}-${PLATFORM}.tar.gz"
    url="https://github.com/${REPO}/releases/download/v${VERSION}/${asset}"
    TMPDIR_SENION=$(mktemp -d 2>/dev/null || mktemp -d -t senion)
    archive="$TMPDIR_SENION/$asset"

    info "  download $url"
    if command -v curl >/dev/null 2>&1; then
        curl -fsSL --retry 2 --connect-timeout 15 "$url" -o "$archive" || return 1
    elif command -v wget >/dev/null 2>&1; then
        wget -q "$url" -O "$archive" || return 1
    else
        return 1
    fi

    tar -xzf "$archive" -C "$TMPDIR_SENION" 2>/dev/null || return 1
    found=$(find "$TMPDIR_SENION" -type f \( -name 'sen' -o -name 'sen.exe' \) -print 2>/dev/null | head -n 1)
    [ -n "$found" ] || return 1
    printf '%s' "$found"
}

build_binary() {
    command -v cargo >/dev/null 2>&1 || return 1
    [ -f "$SCRIPT_DIR/Cargo.toml" ] || return 1
    info "  build with cargo (release)"
    (cd "$SCRIPT_DIR" && cargo build --release) || return 1
    candidate="$SCRIPT_DIR/target/release/$EXE"
    works "$candidate" || return 1
    printf '%s' "$candidate"
}

BINARY=""

if [ -n "${SENION_BIN:-}" ]; then
    info "Using SENION_BIN=$SENION_BIN"
    works "$SENION_BIN" || fail "$SENION_BIN is not an executable Senion binary for this platform"
    BINARY=$SENION_BIN
elif [ "${SENION_FORCE_BUILD:-0}" != "1" ] && works "$SCRIPT_DIR/bin/$EXE"; then
    info "Using bundled binary bin/$EXE"
    BINARY="$SCRIPT_DIR/bin/$EXE"
elif [ "${SENION_FORCE_BUILD:-0}" != "1" ]; then
    if downloaded=$(download_binary); then
        works "$downloaded" || fail "the downloaded binary cannot run on this platform"
        BINARY=$downloaded
    fi
fi

if [ -z "$BINARY" ]; then
    if [ "${SENION_NO_BUILD:-0}" = "1" ]; then
        fail "no binary available and SENION_NO_BUILD=1"
    fi
    if built=$(build_binary); then
        BINARY=$built
    else
        fail "no prebuilt binary found and Cargo is not available; install Rust or set SENION_BIN"
    fi
fi

mkdir -p "$DEST" || fail "could not create $DEST"
cp "$BINARY" "$DEST/$EXE" || fail "could not install into $DEST"
chmod 755 "$DEST/$EXE" 2>/dev/null || true

info ""
info "Installed sen $(detect_version) to $DEST/$EXE"

case ":${PATH:-}:" in
    *":$DEST:"*) ;;
    *)
        info ""
        info "Add this directory to PATH:"
        info "  export PATH=\"$DEST:\$PATH\""
        ;;
esac

info ""
info "Verify with:"
info "  sen version"
info "  sen doctor"
