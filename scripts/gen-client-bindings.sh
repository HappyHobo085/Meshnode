#!/usr/bin/env bash
# Usage: scripts/gen-client-bindings.sh [--check]
#            (CI: the committed bindings must be current).
set -euo pipefail

root="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
out="$root/crates/mesh-client-ffi/kotlin"
pkg="net/meshnode/client"

check=0
case "${1:-}" in
    "") ;;
    --check) check=1 ;;
    *) echo "usage: $0 [--check]" >&2; exit 2 ;;
esac

cd "$root"
target_dir="${CARGO_TARGET_DIR:-}"
if [ -z "$target_dir" ]; then
    target_dir="$(cargo metadata --format-version 1 --no-deps |
        sed -n 's/.*"target_directory":"\([^"]*\)".*/\1/p' | tr '\\' '/' | tr -s '/')"
fi
case "$(uname -s)" in
    MINGW* | MSYS* | CYGWIN* | Windows_NT) lib="$target_dir/debug/mesh_client_ffi.dll" ;;
    Darwin) lib="$target_dir/debug/libmesh_client_ffi.dylib" ;;
    *) lib="$target_dir/debug/libmesh_client_ffi.so" ;;
esac

cargo build -p mesh-client-ffi --lib

gen() {
    cargo run -p mesh-client-ffi --features bindgen --bin uniffi-bindgen -- \
        generate --library "$lib" --language kotlin --out-dir "$1" --no-format
}

if [ "$check" = 1 ]; then
    tmp="$(mktemp -d)"
    trap 'rm -rf "$tmp"' EXIT
    gen "$tmp"
    if ! diff -r --strip-trailing-cr "$tmp/$pkg" "$out/$pkg"; then
        echo "the committed Kotlin bindings are out of date: run scripts/gen-client-bindings.sh" >&2
        exit 1
    fi
    echo "Kotlin bindings are current" >&2
else
    rm -rf "${out:?}/$pkg"
    gen "$out"
    echo "wrote $(find "$out/$pkg" -name '*.kt' | tr '\n' ' ')" >&2
fi
