#!/usr/bin/env bash
# Usage: apps/android/build-apk.sh [--release [--unsigned]]
# (`cargo install tauri-cli --version "^2" --locked`).
set -euo pipefail

profile=debug
cli_flags=(--debug)
unsigned=false
for arg in "$@"; do
    case "$arg" in
        --release) profile=release; cli_flags=() ;;
        --unsigned) unsigned=true ;;
        *) echo "build-apk: unknown argument: $arg (usage: build-apk.sh [--release [--unsigned]])" >&2; exit 2 ;;
    esac
done
if [ "$unsigned" = true ] && [ "$profile" != release ]; then
    echo "build-apk: --unsigned needs --release" >&2
    exit 2
fi
Profile="${profile^}"
if [ "$unsigned" = true ]; then
    export ORG_GRADLE_PROJECT_meshnodeUnsignedRelease=true
else
    unset ORG_GRADLE_PROJECT_meshnodeUnsignedRelease
fi
if [ -n "${MESHNODE_KEYSTORE_PROPERTIES:-}" ]; then
    MESHNODE_KEYSTORE_PROPERTIES="$(realpath -m -- "$MESHNODE_KEYSTORE_PROPERTIES")"
    export MESHNODE_KEYSTORE_PROPERTIES
fi

here="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
tauri_dir="$here/src-tauri"
android_dir="$tauri_dir/gen/android"
log="$(mktemp)"
trap 'rm -f "$log"' EXIT

echo "build-apk: $(cargo tauri --version)" >&2
if [ ! -d "$here/../ui/node_modules" ]; then
    echo "build-apk: installing apps/ui's npm packages" >&2
    npm --prefix "$here/../ui" ci
fi
verify_release() {
    if [ "$profile" != release ] || [ "$unsigned" = true ]; then
        return 0
    fi
    local apk="$android_dir/app/build/outputs/apk/universal/release/app-universal-release.apk"
    local apksigner
    apksigner="$(command -v apksigner || echo "${ANDROID_HOME:-}/build-tools/36.0.0/apksigner")"
    local certs
    if ! certs="$("$apksigner" verify --print-certs "$apk")"; then
        echo "build-apk: $apk does not verify" >&2
        exit 1
    fi
    echo "build-apk: signed $apk"
    grep "certificate SHA-256 digest" <<<"$certs"
}

cd "$tauri_dir"
if cargo tauri android build "${cli_flags[@]}" --target aarch64 --apk --ci 2>&1 | tee "$log"; then
    verify_release
    exit 0
fi
if ! grep -q "Failed to create a symbolic link" "$log"; then
    exit 1
fi
echo "build-apk: symbolic links unavailable; copying the library into jniLibs instead" >&2

target_dir="${CARGO_TARGET_DIR:-}"
if [ -z "$target_dir" ]; then
    target_dir="$(cargo metadata --manifest-path "$tauri_dir/Cargo.toml" --format-version 1 --no-deps |
        sed -n 's/.*"target_directory":"\([^"]*\)".*/\1/p' | tr '\\\\' '/' | tr -s '/')"
fi
jni="$android_dir/app/src/main/jniLibs/arm64-v8a"
mkdir -p "$jni"
rm -f "$jni/libmeshnode_app.so"
cp "$target_dir/aarch64-linux-android/$profile/libmeshnode_app.so" "$jni/"

cd "$android_dir"
./gradlew "assembleUniversal$Profile" \
    -PabiList=arm64-v8a -ParchList=arm64 -PtargetList=aarch64 \
    -x "rustBuildArm64$Profile" -x "rustBuildUniversal$Profile" --warn
verify_release
