#!/usr/bin/env bash
# C compiler wrapper for building mimalloc against musl with Zig.
#
# cc-rs passes --target=<Rust triple>; Zig expects its own triples such as
# x86_64-linux-musl. Set ZIG to the zig executable and MUSL_TRIPLE to the Zig
# target triple, then point CC_<rust_target> at this script.
set -euo pipefail
: "${ZIG:?set ZIG to the zig executable}"
: "${MUSL_TRIPLE:?set MUSL_TRIPLE to x86_64-linux-musl or aarch64-linux-musl}"

args=()
for arg in "$@"; do
  case "$arg" in
    --target=*) ;;
    *) args+=("$arg") ;;
  esac
done
exec "$ZIG" cc -target "$MUSL_TRIPLE" "${args[@]}"
