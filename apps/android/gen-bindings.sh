#!/usr/bin/env bash
set -euo pipefail

here="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
root="$(cd "$here/../.." && pwd)"
manifest="$here/src-tauri/Cargo.toml"
out="$here/src-tauri/gen/android/app/src/main/java"

target_dir="${CARGO_TARGET_DIR:-}"
if [ -z "$target_dir" ]; then
    target_dir="$(cargo metadata --manifest-path "$manifest" --format-version 1 --no-deps |
        sed -n 's/.*"target_directory":"\([^"]*\)".*/\1/p' | tr '\\\\' '/' | tr -s '/')"
fi

lib="${1:-$target_dir/aarch64-linux-android/debug/libmeshnode_app.so}"
if [ ! -f "$lib" ]; then
    echo "building $lib with cargo-ndk" >&2
    cargo ndk -t arm64-v8a build --manifest-path "$manifest" --lib
fi

format=(--no-format)
if [ "${UNIFFI_NO_FORMAT:-}" != 1 ] && command -v ktlint >/dev/null 2>&1; then
    format=()
fi

rm -rf "$out/net/meshnode/ffi"
cd "$root"
cargo run -p mesh-ffi --features bindgen --bin uniffi-bindgen -- \
    generate --library "$lib" --language kotlin --out-dir "$out" "${format[@]}"

echo "wrote $(find "$out/net/meshnode/ffi" -name '*.kt' | tr '\n' ' ')" >&2
