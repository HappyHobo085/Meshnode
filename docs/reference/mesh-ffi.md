# mesh-ffi: code reference

The source comments of this area, moved here when comments were removed from the code
(2026-12-13). Each entry names the declaration or line the comment was attached to.

## `crates/mesh-ffi/Cargo.toml`

**`crate-type = ["lib"]`** (note)

The cdylib is the Tauri app's crate (apps/android/src-tauri), which re-exports this
crate's scaffolding.

**`bindgen = ["uniffi/cli"]`** (note)

The `uniffi-bindgen` binary (Kotlin bindings from the built library).

**`test-hooks = []`** (note)

Test-only helpers: a panic inside `start`, a start counter, no global log subscriber.

## `crates/mesh-ffi/src/android.rs`

**Module**

The Android context for `ndk-context` (a raw JNI export: UniFFI cannot pass an Android
`Context`), and the logcat log layer. All code touching `ndk-context` is here.

This library shares one `ndk-context` static with Tauri's `tao`, which sets it with the
application context in its activity's `onCreate` (tao 0.37
`platform_impl/android/ndk_glue.rs`). The workspace uses a patched `ndk-context`
(`patches/ndk-context`) whose initialisation keeps an existing context instead of
asserting, so `initAndroid` and tao may run in either order: the first sets the
application context, the second keeps it.

**`const LOG_TAG: &str = "meshnode";`**

The logcat tag.

**`static INITIALISED: AtomicBool = AtomicBool::new(false);`**

`initAndroid` has run and a context is set: `start` may run.

**`static INIT: Mutex<()> = Mutex::new(());`**

Serialises `initAndroid` (so that at most one global reference is made).

**`pub(crate) fn initialised() -> bool`**

Whether `MeshNative.initAndroid` has run successfully.

**`pub(crate) fn log_layer() -> Option<ExtraLayer>`**

The logcat layer, added beside the log files.

**`pub extern "system" fn Java_net_meshnode_app_MeshNative_initAndroid(`**

`net.meshnode.app.MeshNative.initAndroid(context: Context)`: gives `ndk-context` (used by
the networking and file-system crates) the JVM and the **application** context
(`context.getApplicationContext()`; an Activity passed in is never kept).

Call it on the main thread, from the Service's or the Activity's `onCreate`, before
`start`. It is idempotent, and safe in any order relative to tao: if a context is
already set, it is kept. A failure shows in `status().last_error` (and `start` then
returns `NotInitialised`).

**`pub(crate) fn jni_symbols() -> [usize; 1]`**

The JNI export, referenced so that a `cdylib` linking this crate keeps it.

**`const _: fn() -> Option<ndk_context::AndroidContext> = ndk_context::try_android_context;`**

Compile-time check that the patched `ndk-context` is in use (the published 0.1.1 has
no `try_android_context`).

## `crates/mesh-ffi/src/bin/uniffi-bindgen.rs`

**Module**

UniFFI's bindings generator, e.g. Kotlin from the Android library:
`cargo run -p mesh-ffi --features bindgen --bin uniffi-bindgen -- generate --library
<libmesh_ffi.so> --language kotlin --out-dir <dir>`.

## `crates/mesh-ffi/src/host.rs`

**Module**

The process-global host and its UniFFI exports.

Every export runs its work on the host's own runtime (a UniFFI async call is polled by
the foreign executor, so the work is spawned there and its handle awaited) and catches
panics: a panic is logged, recorded as [`FfiStatus::last_error`], and leaves the host
in a defined state (stopped, if it happened during [`start`]).

**`const WORKER_THREADS: usize = 2;`**

The host runtime's worker threads.

**`const RELEASE_POLL: Duration = Duration::from_millis(20);`**

How often [`stop`] looks whether the last other user of the daemon (a wake) let go.

**`const RELEASE_WARN: Duration = Duration::from_secs(15);`**

When [`stop`] warns that it is still waiting for the daemon.

**`pub enum FfiError`**

Kotlin gets a flat exception (`FfiException.Start` etc.) whose `message` is this
error's text: a variant field named `message` would clash with `Throwable.message` in
the generated Kotlin.

`pub enum FfiError` › **`NotInitialised,`**

Android: `MeshNative.initAndroid(context)` has not run.

`pub enum FfiError` › **`AlreadyRunning { message: String },`**

Another host (in this process with another data directory, or another process)
runs.

`pub enum FfiError` › **`Incompatible { message: String },`**

The data (or `meshd.toml`) was written by an incompatible Meshnode version: the
app must not retry on its own (spec 8b §5.2).

**`pub enum FfiState`**

The host's state: `Stopped` when no daemon runs, otherwise the daemon's.

**`pub struct FfiStatus`**

[`mesh_host::HostStatus`], plus the last start error or panic.

`pub struct FfiStatus` › **`pub node_id: Option<String>,`**

Hex, while a node runs.

`pub struct FfiStatus` › **`pub mesh_name: Option<String>,`**

The mesh id in hex, while a node runs.

`pub struct FfiStatus` › **`pub gateway_ports: Vec<u16>,`**

The gateway's main port first, then the mapped ones.

`pub struct FfiStatus` › **`pub last_error: Option<String>,`**

Why the last start failed, why `initAndroid` failed, or the last panic; cleared
by a successful start.

`pub struct FfiStatus` › **`pub power_policy: Option<FfiPowerPolicy>,`**

The power policy in force (from `meshd.toml`, changed by [`set_power_policy`]); `None`
when stopped.

**`pub enum FfiWakeReason`**

Why [`wake`] is called. Informational: it is logged, and `Alarm` also takes the
`"alarm"` wake lock; the catch-up is the same for every reason. `Boot` and `Incoming`
are reserved: the app sends only `Alarm` and `Network` (a start after boot dials anyway,
and mesh-core catches up on incoming traffic by itself).

**`pub struct FfiFile`**

One file of a static site.

**`pub trait FfiWakeLockSink: Send + Sync`**

The platform's wake locks (Android `PowerManager.PARTIAL_WAKE_LOCK`, one per tag).
`acquire` on a held tag refreshes its timeout; `max_ms == u64::MAX` (Kotlin
`ULong.MAX_VALUE`) means no timeout. Both must return quickly and must not call back
into this library.

**`pub trait FfiServiceControl: Send + Sync`**

Starts and stops the Android foreground service (used by the Tauri commands).

**`pub trait FfiLineSink: Send + Sync`**

Receives the lines of [`admin_logs`]. `line` returns `false` to end the stream; `end`
is called once, last, with the postcard `AdminResponse` that ended it (`Ok` or
`Error`).

**`struct SinkSlot(Mutex<SinkSt>);`**

Hands the host's wake-lock events to the sink registered last. It remembers the locks
held, so a sink registered after a lock was taken is told about it.

`struct SinkSt` › **`held: BTreeMap<String, Option<Instant>>,`**

The locks held and when each times out (`None`: never).

**`fn remaining_ms(deadline: Option<Instant>, now: Instant) -> u64`**

The timeout left until `deadline`, as `acquire` takes it: `u64::MAX` for none, at
least 1 ms otherwise.

`impl SinkSlot` › **`fn set(&self, sink: Arc<dyn FfiWakeLockSink>)`**

Registers `sink`: the previous sink lets go of the locks held, the new one takes
them for the time they have left.

**`struct Running`**

The daemon started by [`start`].

`struct Host` › **`daemon: tokio::sync::Mutex<Option<Running>>,`**

Serialises [`start`] and [`stop`]; holds the daemon while it runs.

`struct Host` › **`live: Mutex<Option<Arc<Daemon>>>,`**

The running daemon, for the other calls (set once a start completed, cleared when
a stop begins). A wake holds a clone while it runs; [`stop`] waits for it.

`struct Host` › **`live_stops: AtomicU64,`**

The `stops` generation `live` was published under (read and written with the
`live` lock held): a different current generation means a stop has begun.

`struct Host` › **`stops: tokio::sync::watch::Sender<u64>,`**

Bumped by every [`stop`]: a start asked for before a stop does not start after it,
and `admin_logs` streams end.

`struct Host` › **`power: Mutex<Option<PlatformPower>>,`**

The platform's last charging and screen report (applied to every daemon started).
Also serialises [`set_power_state`] and [`set_power_policy`].

`struct Host` › **`log: Mutex<Option<LoggingGuard>>,`**

The global log subscriber's file writer, once installed (first start).

**`fn record_panic(what: &str, msg: &str) -> String`**

Logs a panic in `what` and records it as the last error. Returns the message.

**`async fn on_host<F, Fut, T>(make: F) -> Result<T, String>`**

Calls `make` with the host now (when the export is first polled), then runs the
future it returns on the host's runtime. `Err` is a panic (or the runtime going away).

**`fn guarded<T>(what: &str, f: impl FnOnce() -> T, fallback: impl FnOnce(String) -> T) -> T`**

Runs a synchronous export, turning a panic into `fallback(message)`.

`impl Host` › **`fn init_logging(&self, dir: &Path, level: &str)`**

Installs the global log subscriber (`<data>/logs`, plus logcat on Android) once.

**`async fn shutdown(mut daemon: Arc<Daemon>)`**

Shuts `daemon` down once no wake holds it any more.

**`fn start_error(e: DaemonError) -> FfiError`**

A failed daemon start as Kotlin sees it.

**`pub async fn start(data_dir: String) -> Result<FfiStatus, FfiError>`**

Starts the host on `data_dir`: reads `meshd.toml` and starts the daemon (no admin
socket; periodic work driven by the platform; wake locks through the registered sink).
Idempotent: while running (with the same directory) it returns the status; concurrent
calls start one daemon. A [`stop`] called after this start was called wins: then this
returns `Ok` with state `Stopped`. The power policy is the one in `meshd.toml`; the
charging and screen state last reported by [`set_power_state`] is applied to it.

**`pub async fn stop()`**

Shuts the daemon down and releases the data directory. No-op if stopped. It first
waits for in-flight [`wake`] calls to end (each returns within about 10 s), then runs
the daemon's shutdown (within 20 s): about 30 s in the worst case.

**`pub async fn wake(reason: FfiWakeReason)`**

Catches up now (redial and sync), for at most 10 s. No-op while stopped.

**`pub fn network_changed()`**

The device's network changed: rebind and redial. No-op while stopped.

**`struct PlatformPower`**

The platform's charging and screen state, as last reported.

**`pub fn set_power_state(charging: bool, screen_on: bool)`**

Reports charging and screen state. It is kept for later starts and, while running,
applied with the policy in force; it never changes the policy (nor `meshd.toml`).

**`pub fn set_power_policy(policy: FfiPowerPolicy) -> Result<(), FfiError>`**

Changes the power policy of the running node and saves it to `meshd.toml` (the user
picked a new one). `NotRunning` while stopped.

**`pub fn set_wake_lock_sink(sink: Arc<dyn FfiWakeLockSink>)`**

Registers the wake-lock sink (before or after [`start`]); it replaces the previous one,
which releases the locks held while the new one takes them.

**`pub fn set_service_control(ctl: Arc<dyn FfiServiceControl>)`**

Registers how to start and stop the foreground service (see [`service_control`]).

**`pub fn service_control() -> Option<Arc<dyn FfiServiceControl>>`**

The registered [`FfiServiceControl`], for the Tauri commands (not exported).

**`pub fn in_process_admin() -> Option<InProcessAdmin>`**

The running daemon's admin interface, for the Tauri commands (not exported): `Some` only
while the daemon is live and no stop has begun (the check of [`admin_logs`]). Use it on
[`host_runtime`]: the daemon's requests may spawn tasks that must live on the host's
runtime.

**`pub fn host_runtime() -> tokio::runtime::Handle`**

The host's runtime, which runs the daemon (not exported).

**`pub async fn admin(request: Vec<u8>) -> Result<Vec<u8>, FfiError>`**

One admin request: postcard `AdminRequest` in, postcard `AdminResponse` out (which may
be `AdminResponse::Error`). `DeployStatic`, `LogsTail` and `Probe` go through
[`admin_deploy_static`] and [`admin_logs`].

**`pub async fn admin_deploy_static(`**

Deploys a static site: `opts` is a postcard `DeployOpts`; returns a postcard
`AdminResponse`.

**`pub fn admin_logs(request: Vec<u8>, sink: Arc<dyn FfiLineSink>)`**

Streams a line-streaming request (postcard `AdminRequest::LogsTail` or `Probe`) to
`sink`, on the host's runtime; returns at once. `sink.end` gets the ending response,
also when the request cannot start (not running, invalid bytes).

**`pub fn starts_for_test() -> u64`**

Daemons started so far.

**`pub fn panic_in_next_start_for_test()`**

Makes the next start panic once its daemon is up.

**`pub fn pause_next_start_for_test()`**

Makes the next start wait, once its daemon is up (holding the data lock), until
[`resume_start_for_test`]; [`start_paused_for_test`] resolves when it waits.

**`pub(crate) fn record_error(msg: String)`**

Records why the platform setup failed (shown as [`FfiStatus::last_error`]).

## `crates/mesh-ffi/src/lib.rs`

**Module**

`mesh-ffi`: the UniFFI surface the Android app (Kotlin foreground service, Tauri
commands) uses to run a Meshnode host in-process (spec §3). One process-global host
runs one [`mesh_host::Daemon`] on its own tokio runtime; every export works on it.

On Android, `MeshNative.initAndroid(context)` (a raw JNI export, see `android.rs`) must
run before [`start`] (in any order relative to tao, which sets the same context).

**`pub fn jni_symbols_anchor() -> Vec<usize>`**

The addresses of the raw JNI exports (`initAndroid`; empty off Android). The app's
`cdylib` calls this once (e.g. in its `run`), next to
`mesh_ffi::uniffi_reexport_scaffolding!()`, so that the linker keeps those symbols.

## `crates/mesh-ffi/tests/host.rs`

**Module**

Host-side tests of the UniFFI surface (no JNI). The `Host` is process-global, so the
tests run one at a time (`SERIAL`) and each leaves it stopped.

**`async fn serial() -> tokio::sync::MutexGuard<'static, ()>`**

Takes the test lock and makes sure no earlier (failed) test left the host running.

**`async fn in_process_admin_none_when_stopped_some_when_running()`**

The Android shell's transport: an `InProcessAdmin` only while the daemon is live, used
on the host's runtime.

**`fn status_serializes_for_the_webview()`**

The Tauri `status` command hands `FfiStatus` to the placeholder page as JSON: snake_case
fields and the state as its variant name.

## `crates/mesh-ffi/uniffi.toml`

**`android = true`** (note)

Android mode: the cleaner is chosen by SDK_INT (android.system.SystemCleaner from API 34,
UPSIDE_DOWN_CAKE; JNA's below), which also keeps Android lint's NewApi check clean at
minSdk 29.
