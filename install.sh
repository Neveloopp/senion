#!/usr/bin/env sh
# Senion installer for Linux, macOS and Termux.
#
#   curl -fsSL https://github.com/Neveloopp/senion/releases/latest/download/install.sh | sh
#
# It detects the platform, downloads the matching binary, verifies its
# SHA-256 against SHA256SUMS, installs it in a writable directory that is
# already in PATH (or in ~/.local/bin) and runs a smoke test.
#
# Environment:
#   SENION_VERSION       install a specific version instead of the latest
#   SENION_INSTALL_DIR   destination directory
#   SENION_REPO          GitHub repository (default: Neveloopp/senion)
#   SENION_BIN           install this binary instead of downloading one
#   SENION_BASE_URL      override the download base URL (mirrors and tests)
#   SENION_FORCE_BUILD=1 compile from the current source tree with Cargo

set -eu

REPO=${SENION_REPO:-Neveloopp/senion}
VERSION=${SENION_VERSION:-}
BEGIN="# >>> senion >>>"
END="# <<< senion <<<"
# Release signing key (Ed25519). The paired public key also lives in
# keys/release-ed25519.pem and is embedded in the `sen` binary.
RELEASE_PUBLIC_KEY='-----BEGIN PUBLIC KEY-----
MCowBQYDK2VwAyEAChupuledHuUx5NWShKD8kGV42yBAJlMePlL0j3PwojY=
-----END PUBLIC KEY-----'

info() { printf '%s\n' "$*"; }
fail() { printf 'error: %s\n' "$*" >&2; exit 1; }

detect_platform() {
    case "$REPO" in
        *[!A-Za-z0-9._/-]*) fail "SENION_REPO must look like owner/repository" ;;
    esac
    [ "${REPO#*/}" != "$REPO" ] || fail "SENION_REPO must look like owner/repository"

    system=$(uname -s 2>/dev/null | tr '[:upper:]' '[:lower:]')
    arch=$(uname -m 2>/dev/null)
    case "$system" in
        linux*)
            if [ -n "${TERMUX_VERSION:-}" ] || [ "$(uname -o 2>/dev/null || true)" = "Android" ]; then
                OS=android
            else
                OS=linux
            fi
            ;;
        darwin*) OS=macos ;;
        mingw*|msys*|cygwin*)
            fail "use install.ps1 in PowerShell on Windows"
            ;;
        *) fail "unsupported operating system: $system" ;;
    esac
    case "$arch" in
        x86_64|amd64) ARCH=x86_64 ;;
        arm64|aarch64) ARCH=aarch64 ;;
        *) fail "unsupported architecture: $arch" ;;
    esac
    case "$OS-$ARCH" in
        linux-x86_64|linux-aarch64|macos-x86_64|macos-aarch64|android-aarch64) ;;
        *) fail "no prebuilt binary for $OS-$ARCH" ;;
    esac
    EXE=sen
    ASSET="senion-$OS-$ARCH.tar.gz"
}

path_has() {
    case ":${PATH:-}:" in
        *":$1:"*) return 0 ;;
    esac
    return 1
}

writable_dir() {
    mkdir -p "$1" 2>/dev/null && [ -w "$1" ]
}

choose_dest() {
    if [ -n "${SENION_INSTALL_DIR:-}" ]; then
        DEST=$SENION_INSTALL_DIR
        writable_dir "$DEST" || fail "cannot write to $DEST"
        return
    fi
    for candidate in "${PREFIX:-}/bin" /usr/local/bin "${HOME:-}/.local/bin"; do
        [ "$candidate" = "/bin" ] && continue
        if path_has "$candidate" && writable_dir "$candidate"; then
            DEST=$candidate
            return
        fi
    done
    [ -n "${HOME:-}" ] || fail "HOME is not set; use SENION_INSTALL_DIR"
    DEST="$HOME/.local/bin"
    writable_dir "$DEST" || fail "cannot write to $DEST"
}

profile_path() {
    case "${SHELL:-}" in
        *fish) printf '%s/.config/fish/config.fish' "$HOME" ;;
        *zsh) printf '%s/.zshrc' "$HOME" ;;
        *bash) printf '%s/.bashrc' "$HOME" ;;
        *) printf '%s/.profile' "$HOME" ;;
    esac
}

add_to_profile() {
    profile=$(profile_path)
    mkdir -p "$(dirname "$profile")"
    if [ -f "$profile" ]; then
        sed -e "/^$BEGIN\$/,/^$END\$/d" "$profile" > "$profile.senion.tmp"
        mv "$profile.senion.tmp" "$profile"
    fi
    {
        printf '\n%s\n' "$BEGIN"
        case "$profile" in
            *fish) printf 'fish_add_path "%s"\n' "$DEST" ;;
            *) printf 'export PATH="%s:$PATH"\n' "$DEST" ;;
        esac
        printf '%s\n' "$END"
    } >> "$profile"
}

fetch() {
    if command -v curl >/dev/null 2>&1; then
        curl -fsSL --retry 3 --connect-timeout 15 "$1" -o "$2"
    elif command -v wget >/dev/null 2>&1; then
        wget -q "$1" -O "$2"
    else
        fail "curl or wget is required to download Senion"
    fi
}

sha256_of() {
    if command -v sha256sum >/dev/null 2>&1; then
        sha256sum "$1" | awk '{print $1}'
    elif command -v shasum >/dev/null 2>&1; then
        shasum -a 256 "$1" | awk '{print $1}'
    elif command -v openssl >/dev/null 2>&1; then
        openssl dgst -sha256 "$1" | sed 's/^.*= //'
    else
        fail "sha256sum, shasum or openssl is required to verify the download"
    fi
}

download_binary() {
    if [ -n "$VERSION" ]; then
        base="https://github.com/$REPO/releases/download/v$VERSION"
    else
        base="https://github.com/$REPO/releases/latest/download"
    fi
    [ -n "${SENION_BASE_URL:-}" ] && base=$SENION_BASE_URL
    TMP=$(mktemp -d 2>/dev/null || mktemp -d -t senion)
    trap 'rm -rf "$TMP"' EXIT INT TERM

    info "  downloading $base/$ASSET"
    fetch "$base/$ASSET" "$TMP/$ASSET"
    fetch "$base/SHA256SUMS" "$TMP/SHA256SUMS"
    verify_release "$base" || fail "could not verify the release signature"

    expected=$(awk -v name="$ASSET" '$2 == name || $2 == "*" name { print $1; exit }' "$TMP/SHA256SUMS")
    [ -n "$expected" ] || fail "SHA256SUMS has no entry for $ASSET"
    actual=$(sha256_of "$TMP/$ASSET")
    [ "$actual" = "$expected" ] || fail "SHA-256 mismatch for $ASSET"

    mkdir -p "$TMP/unpack"
    tar -xzf "$TMP/$ASSET" -C "$TMP/unpack" || fail "could not extract $ASSET"
    found=$(find "$TMP/unpack" -type f -name "$EXE" | head -n 1)
    [ -n "$found" ] || fail "$ASSET does not contain $EXE"
    cp "$found" "$DEST/$EXE" || fail "could not install into $DEST"
}

# Verify SHA256SUMS.ed25519 with the embedded key. Uses, in order: the
# installed `sen` (upgrade path), openssl (Ed25519 support), or nothing.
# In the last case it warns unless SENION_REQUIRE_SIGNATURE=1.
verify_release() {
    base=$1
    if ! fetch "$base/SHA256SUMS.ed25519" "$TMP/SHA256SUMS.ed25519" 2>/dev/null; then
        if [ "${SENION_REQUIRE_SIGNATURE:-0}" = "1" ]; then
            fail "the release does not publish a SHA256SUMS.ed25519 signature"
        fi
        info "  warning: release signature not available; only SHA-256 was checked"
        return 0
    fi
    if command -v sen >/dev/null 2>&1; then
        if output=$(sen verify-release "$TMP/SHA256SUMS" "$TMP/SHA256SUMS.ed25519" 2>&1); then
            info "  release signature verified"
            return 0
        fi
        case "$output" in
            # sen older than 1.0.0-beta.6 has no verify-release; fall back.
            *"usage: sen verify-release"*) ;;
            *) fail "release signature verification failed" ;;
        esac
    fi
    if command -v openssl >/dev/null 2>&1; then
        printf '%s\n' "$RELEASE_PUBLIC_KEY" > "$TMP/release-ed25519.pem"
        if output=$(openssl pkeyutl -verify -pubin -inkey "$TMP/release-ed25519.pem" \
            -rawin -in "$TMP/SHA256SUMS" -sigfile "$TMP/SHA256SUMS.ed25519" 2>&1); then
            info "  release signature verified"
            return 0
        fi
        case "$output" in
            *"Verification Failure"*|*"verification failure"*)
                fail "release signature is not valid"
                ;;
        esac
    fi
    if [ "${SENION_REQUIRE_SIGNATURE:-0}" = "1" ]; then
        fail "no Ed25519 verifier available (install openssl or use sen verify-release)"
    fi
    info "  warning: release signature not verified; only SHA-256 was checked"
}

build_binary() {
    command -v cargo >/dev/null 2>&1 || return 1
    [ -f ./Cargo.toml ] || return 1
    info "  building with cargo (release)"
    cargo build --release || return 1
    cp "target/release/$EXE" "$DEST/$EXE"
}

main() {
    detect_platform
    choose_dest
    info "Senion for $OS-$ARCH"

    if [ -n "${SENION_BIN:-}" ]; then
        cp "$SENION_BIN" "$DEST/$EXE" || fail "could not copy $SENION_BIN"
    elif [ "${SENION_FORCE_BUILD:-0}" = "1" ]; then
        build_binary || fail "cargo build failed"
    else
        download_binary
    fi
    chmod 755 "$DEST/$EXE" 2>/dev/null || true

    NEED_PROFILE=0
    if ! path_has "$DEST"; then
        add_to_profile
        NEED_PROFILE=1
    fi

    PATH="$DEST:$PATH"
    export PATH
    info ""
    info "Installed $("$DEST/$EXE" version) in $DEST/$EXE"
    "$DEST/$EXE" doctor || fail "the installed binary failed sen doctor"
    hello=$("$DEST/$EXE" -e 'echo("hola")') || fail "the installed binary cannot run a program"
    [ "$hello" = "hola" ] || fail "unexpected hello output: $hello"

    info ""
    if [ "$NEED_PROFILE" = "1" ]; then
        info "Abre una terminal nueva para actualizar PATH."
    fi
    info "Listo: usa sen run archivo.sen"
}

main
