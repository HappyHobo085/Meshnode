# workspace: code reference

The source comments of this area, moved here when comments were removed from the code
(2026-12-13). Each entry names the declaration or line the comment was attached to.

## `Cargo.toml`

**`"crates/mesh-ui-tauri",`** (note)

The Tauri wrappers: built only by the app workspaces, so this one stays webview-free.

**`[patch.crates-io]`** (note)

Patched copy: initialisation is idempotent and race-free, so tao and mesh-ffi can both set
the Android context (see patches/ndk-context/README.md). apps/android/src-tauri, its own
workspace, repeats this.
