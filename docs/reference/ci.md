# ci: code reference

The source comments of this area, moved here when comments were removed from the code
(2026-12-13). Each entry names the declaration or line the comment was attached to.

## `.github/workflows/ci.yml`

**`CARGO_PROFILE_DEV_DEBUG: "0"`** (note)

No debuginfo: the debug target dirs otherwise fill the runner's disk (and the rust-cache
upload pushes desktop-ui past its timeout). Panic messages keep their file:line.

**`permissions:`** (note)

Read-only token: CI only builds and tests, and pull requests from forks run this too.

**`- name: Free runner disk`** (note)

The hosted image's preinstalled .NET, GHC, Android SDK and CodeQL are unused here and
leave too little disk for the Rust target dirs.

**`targets: wasm32-wasip2`** (note)

mesh-runtime's test fixtures are wasm32-wasip2 components.

**`- run: cargo clippy -p mesh-runtime -p mesh-services -p mesh-gateway -p mesh-host --lib -- -D warnings`** (note)

The library crates must also build warning-free without their test hooks (mesh-host
builds mesh-gateway without them, so an import only a test-hooks item uses shows here).

**`version:`** (note)

The one product version in the six files that carry it (spec §3), and the check's own test.

**`mesh-client:`** (note)

Sub-spec 8a: the client SDK (mesh-client), the forwarding crate it shares with the
gateway (mesh-forward) and the Kotlin wrapper's Rust tests (mesh-client-ffi). The tests
start in-process hosts, which run the wasm32-wasip2 fixtures. What apps link must not
contain the WASM runtime or the host stack: `-e normal`, because the dev-dependencies
(the in-process hosts) do pull wasmtime in, and they are not linked by apps.

**`mesh-client-ffi-android:`** (note)

Sub-spec 8a: the Kotlin bindings of mesh-client. The committed bindings must match the
exported interface; the Android libraries build for both ABIs and are packaged as the
AAR; the JVM test loads the host library built here through JNA.

**`NDK_VERSION: "27.2.12479018"`** (note)

The NDK the android-apk job and apps/android/build-apk.sh use.

**On** `packages: platform-tools`

the default also asks for "tools", which the SDK repository no longer has

**`- name: Build the AAR`** (note)

Release libmesh_client_ffi.so for arm64-v8a and x86_64, classes.jar, proguard.txt.

**`- name: Build the UI`** (note)

tauri::generate_context!() needs frontendDist (apps/ui/dist), which is not checked in.

**`- run: rustup component add clippy`** (note)

The Tauri project's crate is its own workspace; lint it for the Android target.

**`- name: Free runner disk`** (note)

The hosted image's preinstalled .NET, GHC, Android SDK and CodeQL are unused here and
leave too little disk for the Rust target dirs.

**`- run: npm ci`** (note)

The Tauri build script embeds apps/ui/dist.

**`- run: cargo fmt --manifest-path crates/mesh-ui-tauri/Cargo.toml --check`** (note)

crates/mesh-ui-tauri and apps/desktop/src-tauri are outside the root workspace.

**`- run: cargo build -p meshd`** (note)

The "run without installing" test spawns a real `meshd run` (temp data dir, loopback
only); without MESHD_BIN it fails under CI rather than skipping.

**`linux-packages:`** (note)

Sub-spec 8b: the desktop deb and rpm. Built as the current version and as 0.0.1 (a scratch
worktree, never committed), inspected without installing, then the install -> upgrade ->
remove -> reinstall -> purge lifecycle runs in rootless podman containers with systemd
(debian:13 and fedora:41, the script's defaults). The packages need glibc >= 2.39, which
ubuntu-latest (24.04) has. The first run builds the test images (slow, network).

**`CARGO_TARGET_DIR: ${{ github.workspace }}/target`** (note)

One target dir for both builds: dependencies are compiled once.

**On** `shell: bash`

-eo pipefail: a failed build must fail the step, not only the grep after tee

**`- name: Build the 0.0.1 packages`** (note)

The upgrade test needs an older build: 0.0.1 from this commit in a scratch worktree.

**On** `shell: bash`

-eo pipefail: a failed build must fail the step, not only the grep after tee

**`windows-msi:`** (note)

Sub-spec 8b: the Windows MSI, the same way: the current version and 0.0.1 (a scratch
worktree, never committed), its tables inspected (scripts/inspect-msi.ps1), then the
install -> upgrade -> downgrade refused -> uninstall -> reinstall lifecycle
(scripts/test-msi.ps1) on the runner itself: it is disposable and elevated. Git Bash runs
the build script; Tauri downloads WiX on the first build.

**`- run: echo "CARGO_TARGET_DIR=$(cygpath -m "$GITHUB_WORKSPACE")/target" >> "$GITHUB_ENV"`** (note)

One target dir for both builds (dependencies compiled once), as a C:/... path that
Git Bash globs and cargo reads alike.

**`TAURI_CLI_VERSION: "2.12.4"`** (note)

Versions recorded in apps/android/build-apk.sh; bump them together.

**`- name: Free runner disk`** (note)

The release build fills the disk; .NET, GHC and CodeQL are unused (the Android SDK stays).

**On** `packages: platform-tools`

the default also asks for "tools", which the SDK repository no longer has

**`- name: Build the UI`** (note)

The APK embeds apps/ui/dist (frontendDist); build it first.

**`- name: Bindings are up to date`** (note)

The committed UniFFI Kotlin bindings must match mesh-ffi's interface.

**`- name: Build the release APK`** (note)

Release (stripped, thin LTO) arm64 APK, unsigned: CI has no signing key (the owner's
release is signed locally, see build-apk.sh).

**`- name: R8 keeps JNA and the bindings`** (note)

JNA and the UniFFI bindings are looked up by name: R8 must not rename them
(keep rules in app/proguard-rules.pro).
