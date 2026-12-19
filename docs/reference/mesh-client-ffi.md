# mesh-client-ffi: code reference

The source comments of this area, moved here when comments were removed from the code
(2026-12-13). Each entry names the declaration or line the comment was attached to.

## `crates/mesh-client-ffi/Cargo.toml`

**`[lib]`** (note)

The Kotlin face of `mesh-client` (sub-spec 8a §5): UniFFI exports, built as
`libmesh_client_ffi.so` (Android, `scripts/build-client-aar.sh`) or the host library
(`scripts/gen-client-bindings.sh`, the JVM test in `jvm-test/`).

**`bindgen = ["uniffi/cli"]`** (note)

The `uniffi-bindgen` binary (Kotlin bindings from the built library).

**`test-hooks = ["mesh-client/test-hooks"]`** (note)

Test-only (Rust, not exported): loopback-only constructors with fast timings.

**`[dev-dependencies]`** (note)

In-process hosts for the tests, as in mesh-client's own tests.

## `crates/mesh-client-ffi/android/net/meshnode/client/MeshClientAndroid.kt`

**`object MeshClientAndroid`**

Android set-up for [MeshClient]: call [init] once (e.g. in `Application.onCreate`) before
the first `MeshClient.join` or `MeshClient.open`, which fail with
`MeshClientException.NotInitialised` otherwise. The networking code needs the
application context. Not needed on the desktop JVM.


`object MeshClientAndroid` › **`fun init(context: Any)`**

Gives the native library the application context of [context] (an `android.content.Context`). Idempotent.

## `crates/mesh-client-ffi/jvm-test/src/test/kotlin/MeshClientJvmTest.kt`

**`class MeshClientJvmTest`**

The bindings against the host library, without a mesh (sub-spec 8a §6.4): the library
loads through JNA, the suspend calls bridge to Rust's async exports, and the Rust errors
arrive as the sealed MeshClientException's variants.


## `crates/mesh-client-ffi/src/android.rs`

**Module**

The Android context for `ndk-context` (a raw JNI export: UniFFI cannot pass an Android
`Context`). iroh's network monitor (`netdev`) and DNS resolver read it, unguarded, from
worker threads, so it must be set before a node starts. As in `mesh-ffi`'s
`android.rs`; this library has its own `ndk-context` static.

**`static INITIALISED: AtomicBool = AtomicBool::new(false);`**

`initAndroid` has run and a context is set: `join`/`open` may run.

**`static INIT: Mutex<Option<String>> = Mutex::new(None);`**

Serialises `initAndroid` (so that at most one global reference is made), and holds why
the last `initAndroid` failed. This library installs no log subscriber, so the reason
reaches the app through `NotInitialised`'s message instead of logcat.

**`pub(crate) fn check_initialised() -> Result<(), String>`**

`Ok` once `initAndroid` has succeeded; otherwise what `NotInitialised` says.

**`pub extern "system" fn Java_net_meshnode_client_MeshClientAndroid_initAndroid(`**

`net.meshnode.client.MeshClientAndroid.initAndroid(context)`: gives `ndk-context` the
JVM and the **application** context of `context`. Idempotent; never throws: a JNI
failure's pending Java exception is cleared (as in `mesh-ffi`), and the failure is
kept for `join`/`open`, which then fail with `NotInitialised` saying why.

**`const _: fn() -> Option<ndk_context::AndroidContext> = ndk_context::try_android_context;`**

Compile-time check that the patched `ndk-context` is in use (the published 0.1.1 has
no `try_android_context`).

## `crates/mesh-client-ffi/src/bin/uniffi-bindgen.rs`

**Module**

UniFFI's bindings generator, e.g. Kotlin from the host library:
`cargo run -p mesh-client-ffi --features bindgen --bin uniffi-bindgen -- generate
--library <mesh_client_ffi.dll> --language kotlin --out-dir <dir>`
(`scripts/gen-client-bindings.sh` does this).

## `crates/mesh-client-ffi/src/client.rs`

**Module**

The exported `MeshClient` object and the runtime it runs on.

Every async export runs its work on this library's own Tokio runtime (a UniFFI async
call is polled by the foreign executor, so the work is spawned there and its handle
awaited), so the SDK's client, and its node, live on that runtime from start to
teardown. Panics are caught and returned as `Internal`.

**`const WORKER_THREADS: usize = 2;`**

The runtime's worker threads.

**`pub trait MeshClientListener: Send + Sync`**

Receives a client's events. `on_event` is called on a library thread, one event at a
time; it should return quickly and must not block on this client's calls.

**`async fn on_rt<T, F>(fut: F) -> Result<T, MeshClientError>`**

Runs `fut` on the library's runtime; a panic becomes `Internal`.

**`type Call<'a, T> = Pin<Box<dyn Future<Output = Result<T, ClientError>> + Send + 'a>>;`**

A call on the SDK client, borrowed for the call's duration.

**`pub struct MeshClient`**

A client-role member of a mesh (see the `mesh-client` crate). Create it with `join`
(first run) or `open` (later runs, same directory); call `shutdown` when done.

`shutdown` releases the directory before it returns, ends calls in flight with
`Closed`, and every later call fails with `Closed`. An object dropped (collected)
without `shutdown` is stopped in the background; reopening its directory meanwhile
fails with `AlreadyOpen`.

`pub struct MeshClient` › **`inner: RwLock<Option<sdk::MeshClient>>,`**

`None` once shut down. Calls hold a read guard while they run; `shutdown` takes it
for writing (after `closing` has ended the calls in flight).

`pub struct MeshClient` › **`closing: watch::Sender<bool>,`**

Set by `shutdown`: calls in flight end with `Closed`.

`pub struct MeshClient` › **`listener: Mutex<Option<JoinHandle<()>>>,`**

The task delivering events to the listener.

`impl MeshClient` › **`async fn start<F>(start: F) -> Result<Arc<MeshClient>, MeshClientError>`**

Starts a client on the library's runtime.

`impl MeshClient` › **`async fn call<T, F>(self: Arc<Self>, f: F) -> Result<T, MeshClientError>`**

Runs `f` on the SDK client, on the library's runtime; `Closed` once shut down or
when a shutdown begins while it runs.

`impl MeshClient` › **`fn sync<T>(&self, f: impl FnOnce(&sdk::MeshClient) -> T) -> Result<T, MeshClientError>`**

Runs a synchronous `f` on the SDK client; `Closed` once shut down (or shutting
down).

`impl MeshClient` › **`pub async fn join(`**

Joins the mesh of a client invite `ticket`, keeping the new identity in `dir`
(created if needed). See `mesh_client::MeshClient::join`.

`impl MeshClient` › **`pub async fn open(`**

Opens the client joined earlier in `dir`. See `mesh_client::MeshClient::open`.

`impl MeshClient` › **`pub async fn request(`**

Sends `req` to `service` on the nearest online host that runs it (trying the next
on failure). The host's response is returned as it is, `4xx`/`5xx` included; a
request that cannot be built (bad method, header or path) gets a local `400`.

`impl MeshClient` › **`pub async fn invite(`**

A single-use invite ticket for `role`, valid for `ttl_secs` seconds.

`impl MeshClient` › **`pub async fn remove(self: Arc<Self>, id: String) -> Result<(), MeshClientError>`**

Removes member `id` (hex, as `members()` lists it) from the mesh.

`impl MeshClient` › **`pub async fn shutdown(self: Arc<Self>)`**

Stops the client and releases its directory, which can be opened again once this
returns. Calls in flight end with `Closed`. Idempotent.

`impl MeshClient` › **`pub fn members(&self) -> Result<Vec<MeshMember>, MeshClientError>`**

Every member, this client included.

`impl MeshClient` › **`pub fn services(&self) -> Result<Vec<MeshService>, MeshClientError>`**

Every deployed service, with the hosts its placement selects.

`impl MeshClient` › **`pub fn set_listener(`**

Delivers this client's events to `listener` from now on, replacing any earlier
listener. Delivery ends at `shutdown` (an `on_event` already running then is not
interrupted and may outlast it).

**`impl MeshClient`**

Test-only constructors (Rust, not exported): loopback only, no relay or discovery,
fast timings, for in-process hosts.

**`async fn deliver(mut rx: broadcast::Receiver<ClientEvent>, listener: Box<dyn MeshClientListener>)`**

Hands the client's events to `listener` until the client stops. Events dropped for
lag are replaced by `MembersChanged` and `ServicesChanged` (read everything again).

## `crates/mesh-client-ffi/src/lib.rs`

**Module**

`mesh-client-ffi`: the Kotlin bindings of [`mesh_client`] (sub-spec 8a §5), through
UniFFI (package `net.meshnode.client`, library `mesh_client_ffi`).

Kotlin gets the `MeshClient` object (suspend `join`/`open`/`request`/`invite`/
`remove`/`shutdown`, and `status`/`members`/`services`), the `MeshRequest`/
`MeshResponse` records, the `MeshClientListener` callback interface and the sealed
`MeshClientException`. On Android, `MeshClientAndroid.init(context)` (a raw JNI export,
see `android.rs` and `android/` beside the crate) must run before the first `join` or
`open`: the networking crates read the Android context.

## `crates/mesh-client-ffi/src/types.rs`

**Module**

The records, enums and error the bindings expose, and their conversions from
`mesh-client`'s types.

**`pub enum MeshClientError`**

Why a [`crate::MeshClient`] call failed: `mesh_client::ClientError`, plus the
FFI's own `InvalidArgument`, `Closed` and `NotInitialised`. Kotlin gets the sealed
`MeshClientException` (`MeshClientException.InvalidTicket` etc.) whose `message` is
this error's text.

`pub enum MeshClientError` › **`InvalidTicket,`**

The ticket is not a valid client invite: unreadable, for another role, expired,
already used, or refused by the inviter.

`pub enum MeshClientError` › **`AlreadyJoined,`**

`join` into a directory that already holds a joined node.

`pub enum MeshClientError` › **`NotJoined,`**

`open` on a directory that holds no joined client.

`pub enum MeshClientError` › **`AlreadyOpen,`**

Another client has this directory open (or one dropped and still stopping).

`pub enum MeshClientError` › **`Removed,`**

This client has been removed from the mesh.

`pub enum MeshClientError` › **`NoHost,`**

No host could be reached (for `join`: the inviter).

`pub enum MeshClientError` › **`Timeout,`**

A host was reached but did not answer in time, or the request took longer than
the options' `requestTimeoutMs`.

`pub enum MeshClientError` › **`Internal { message: String },`**

Anything else, a panic in the library included.

`pub enum MeshClientError` › **`InvalidArgument { message: String },`**

An argument that cannot be used (a node id that is not 64 hex digits, a
`requestTimeoutMs` of 0).

`pub enum MeshClientError` › **`Closed,`**

The client has been shut down (or is shutting down).

`pub enum MeshClientError` › **`NotInitialised { message: String },`**

Android: `MeshClientAndroid.init(context)` has not run, or failed (the message says
why).

**`pub struct MeshClientOptions`**

How a client presents itself, and how long a request may take.

`pub struct MeshClientOptions` › **`pub name: String,`**

The member name others see.

`pub struct MeshClientOptions` › **`pub platform: String,`**

The platform others see; empty means this OS (`"android"` on Android).

`pub struct MeshClientOptions` › **`pub request_timeout_ms: u64,`**

Bound on a whole `request` call, every attempt included; 0 is refused
(`InvalidArgument`).

`impl MeshClientOptions` › **`pub(crate) fn check(&self) -> Result<(), MeshClientError>`**

`InvalidArgument` for options no client can use: a `requestTimeoutMs` of 0 would
time every request out at once.

**`pub struct MeshHeader`**

One HTTP header. A response header value that is not UTF-8 is converted lossily.

**`pub struct MeshRequest`**

An HTTP request for a service. `path` is the path and query (`/a/b?c=d`).

**`pub struct MeshResponse`**

A host's HTTP response (or one answered locally: `400`, `413`, `414`, `431`).

**`pub struct MeshStatus`**

A snapshot of the client's state.

`pub struct MeshStatus` › **`pub mesh: String,`**

The mesh id, in hex.

`pub struct MeshStatus` › **`pub id: String,`**

This client's node id, in hex.

`pub struct MeshStatus` › **`pub online_hosts: u32,`**

Hosts this client has a live session with.

`pub struct MeshStatus` › **`pub first_sync_done: bool,`**

A sync round has completed since this client started.

`pub struct MeshStatus` › **`pub removed: bool,`**

This client has been removed from the mesh.

**`pub struct MeshMember`**

A mesh member, as this client sees it.

`pub struct MeshMember` › **`pub id: String,`**

The node id, in hex (what `remove` takes).

`pub struct MeshMember` › **`pub name: String,`**

Empty until the member's info has replicated.

`pub struct MeshMember` › **`pub platform: String,`**

Empty until the member's info has replicated.

`pub struct MeshMember` › **`pub online: bool,`**

A session runs with it (always true for this client itself).

**`pub struct MeshService`**

A deployed service.

`pub struct MeshService` › **`pub kind: String,`**

`"wasm"` or `"static"`.

`pub struct MeshService` › **`pub hosts: Vec<String>,`**

Node ids (hex) of the hosts its placement selects, online or not.

**`pub enum MeshEvent`**

What a `MeshClientListener` is told.

`pub enum MeshEvent` › **`MembersChanged,`**

Read `members()` again.

`pub enum MeshEvent` › **`ServicesChanged,`**

Read `services()` again.

`pub enum MeshEvent` › **`Removed,`**

This client was removed from the mesh; every call fails with `Removed` from now on.

`pub enum MeshEvent` › **`Online,`**

At least one host is online again.

`pub enum MeshEvent` › **`Offline,`**

No host is online any more.

**`pub(crate) fn to_http(r: MeshRequest) -> Option<Request<Bytes>>`**

The request as `mesh-client` takes it; `None` if it cannot be built (a bad method,
header name or value, or path).

**`pub(crate) fn bad_request() -> MeshResponse`**

The local `400` for a request that cannot be built (as `mesh-client` answers a bad
path).

## `crates/mesh-client-ffi/tests/ffi.rs`

**Module**

The UniFFI surface against an in-process host (no JVM): the same calls the Kotlin
bindings make, through the FFI types. The client side uses the exported API only (its
loopback-only test constructors aside).

**`const T: Duration = Duration::from_secs(30);`**

Limit for any single wait.

**`async fn wait_until<F: FnMut() -> bool>(what: &str, mut cond: F)`** (note)

------------------------------------------------------------------------ harness

**`struct Hang;`**

Reads each request and never answers.

**`struct Host`**

A founder host running `Services` and serving `httpfwd` (with its services, or `Hang`).

`impl Host` › **`async fn start(hang: bool) -> Host`**

Starts the host with the one-page static site [`SITE`] deployed and ready.

**`async fn wait_site(c: &MeshClient)`**

Waits until the client lists [`SITE`] on an online host.

**`struct Watch`**

Records each event, with whether the client listed the service `two` then (read in
the callback, so the event is known to follow the refresh that listed it).

**`struct FailFirst`**

Fails (panics) on its first event, then collects.

`struct FailFirst` › **`calls: Arc<AtomicUsize>,`**

Calls so far.

**`struct Collect(Arc<Mutex<Vec<MeshEvent>>>);`**

Collects the events it is given.

**`async fn ffi_join_invalid_ticket_maps_error()`** (note)

-------------------------------------------------------------------------- tests

## `crates/mesh-client-ffi/uniffi.toml`

**`disable_java_cleaner = true`** (note)

One set of bindings for the JVM and Android: always JNA's cleaner (java.lang.ref.Cleaner
needs Android API 33, and the Android-mode cleaner needs android.jar to compile).
