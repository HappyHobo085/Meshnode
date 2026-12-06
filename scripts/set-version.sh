#!/usr/bin/env bash
set -euo pipefail

REPO="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
CARGO_FILES=(apps/meshd/Cargo.toml crates/mesh-ffi/Cargo.toml apps/desktop/src-tauri/Cargo.toml apps/android/src-tauri/Cargo.toml)
JSON_FILES=(apps/desktop/src-tauri/tauri.conf.json apps/android/src-tauri/tauri.conf.json)

ver="${1:-}"
root="${2:-$REPO}"
if ! [[ "$ver" =~ ^(0|[1-9][0-9]*)\.(0|[1-9][0-9]*)\.(0|[1-9][0-9]*)$ ]]; then
  echo "usage: set-version.sh <x.y.z> [root]  (got '${ver}')" >&2
  exit 2
fi
IFS=. read -r major minor patch <<<"$ver"
if [ "$major" -gt 2100 ] || [ "$minor" -gt 999 ] || [ "$patch" -gt 999 ] || [ "$ver" = "0.0.0" ]; then
  echo "version $ver out of range for the derived Android versionCode (see header)" >&2
  exit 2
fi

for f in "${CARGO_FILES[@]}"; do
  sed -i "/^\[package\]/,/^\[/ s/^version = \".*\"/version = \"$ver\"/" "$root/$f"
done
for f in "${JSON_FILES[@]}"; do
  sed -i "0,/^  \"version\": \".*\"/ s//  \"version\": \"$ver\"/" "$root/$f"
done
echo "set version $ver"
