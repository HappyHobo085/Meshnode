# mesh-runtime: code reference

The source comments of this area, moved here when comments were removed from the code
(2026-12-13). Each entry names the declaration or line the comment was attached to.

## `crates/mesh-runtime/Cargo.toml`

**`test-hooks = []`** (note)

Test-only helpers (`MemKv`), also used by later crates' tests.

## `crates/mesh-runtime/src/cache.rs`

**Module**

The compiled-code cache: `<dir>/<key>.cwasm` files holding serialized components, keyed
by the module hash and the engine's compatibility hash.

**`pub(crate) enum Strategy`**

How a cache hit is turned back into a component.

`pub(…)` › **`Mmap,`**

`Component::deserialize_file`: the file is memory-mapped.

`pub(…)` › **`Read,`**

Read the bytes, then `Component::deserialize`: never memory-mapped (Android).

`pub(…)` › **`store: Option<Store>,`**

`None` when caching is off.

`struct Store` › **`engine_key: String,`**

Hex of the engine's compatibility hash: the second half of every key.

**`struct Blake3Hasher(blake3::Hasher);`**

Adapts `Hash` output to blake3: a fixed algorithm instead of `DefaultHasher`, whose
output is not guaranteed stable across Rust releases.

`impl Cache` › **`pub(crate) fn load(`**

The component for `wasm`, from the cache when possible. Blocking: call from
`spawn_blocking`. `hash` must identify `wasm`; it is trusted, not checked.
Cache problems never fail the call: a bad entry is deleted and recompiled, and a
failed write is logged.

**`fn write_atomic(path: &Path, bytes: &[u8]) -> std::io::Result<()>`**

Writes `bytes` to `path` via a temp file in the same directory: fsync, then rename
(which replaces an existing file on Windows too).

## `crates/mesh-runtime/src/engine.rs`

**Module**

The wasmtime engine configuration and the epoch ticker that drives request deadlines.

**`pub(crate) const EPOCH_TICK: Duration = Duration::from_millis(10);`**

How often the engine's epoch advances: a running guest yields and checks its request
deadline once per tick.

**`const COMPACT_GUARD: u64 = 64 << 10;`**

Guard region after (and before) each linear memory with compact memories.

**`const COMPACT_GROWTH: u64 = 16 << 20;`**

Address space reserved for growth when a compact memory is relocated.

**`pub(crate) fn new_engine(compact: bool) -> Result<Engine, RuntimeError>`**

One engine per node: Cranelift, epoch interruption for deadlines. Async host calls and
async instantiation come with wasmtime's `async` feature (`Config::async_support` is a
deprecated no-op in wasmtime 50).

`compact` trades bounds-check elision for address space. By default (64-bit hosts)
every linear memory reserves 4 GiB plus a 32 MiB guard on each side, and 2 GiB more
when it moves; Android limits a process's address space far below what many such
memories need. Compact: `memory_reservation(0)` allocates only the memory's current
size, `memory_may_move(true)` lets it be relocated on growth (copying its contents),
`memory_reservation_for_growth(16 MiB)` bounds the slack after each move, and
`memory_guard_size(64 KiB)` keeps a small guard (compiled code bounds-checks every
access then). The per-service `memory_mb` cap is enforced by the store's limiter
either way.

**`pub(crate) struct EpochTicker`**

Advances the engine's epoch every [`EPOCH_TICK`] on a dedicated thread while at least
one request is in flight, and parks it otherwise; stops when dropped. A plain thread,
not a tokio task, so `Runtime::new` needs no async context. Deadlines are compared
against the wall clock in the epoch callback, so ticks only need to keep coming, not
to be counted exactly.

`struct Ctl` › **`ticks: AtomicU64,`**

Epoch increments so far (a test hook reads it).

`struct TickState` › **`busy: usize,`**

Requests in flight.

`impl EpochTicker` › **`pub(crate) fn handle(&self) -> TickerHandle`**

A handle requests use to keep the ticker running.

`impl TickerHandle` › **`pub(crate) fn busy(&self) -> Busy`**

Keeps the epoch ticking until the returned guard is dropped.

`impl TickerHandle` › **`pub(crate) fn ticks(&self) -> u64`**

Epoch increments so far.

**`pub(crate) struct Busy(Arc<Ctl>);`**

One request in flight; see [`TickerHandle::busy`].

## `crates/mesh-runtime/src/error.rs`

**Module**

Errors from creating the runtime and loading components.

**`pub enum RuntimeError`**

Why a runtime could not be created or a component could not be loaded.

`pub enum RuntimeError` › **`Invalid(String),`**

The component does not fit the `meshnode:service/service` world: it imports
something outside the world or does not export `wasi:http/incoming-handler`.

`pub enum RuntimeError` › **`Compile(String),`**

The bytes could not be compiled (not a component, malformed, unsupported features).

`pub enum RuntimeError` › **`Cache(#[from] std::io::Error),`**

Reading or writing the compiled-code cache failed.

## `crates/mesh-runtime/src/handle.rs`

**Module**

Serving one HTTP request with a fresh instance of a loaded component, within the
service's limits (sub-spec 3 §3.3).

**`pub(crate) struct Shared`**

Node-wide state shared by every request a `Runtime` serves.

`pub(…)` › **`pub(crate) in_flight: Arc<Semaphore>,`**

One permit per request allowed to run at once.

`pub(…)` › **`pub(crate) max_memory_mb: u32,`**

The memory budget in MiB: the permits of `memory` when none is reserved.

`pub(…)` › **`pub(crate) memory: Arc<Semaphore>,`**

One permit per MiB of the budget; a request reserves its `limits.memory_mb`.

`pub(…)` › **`pub(crate) instantiations: Arc<AtomicU64>,`**

Instances created so far (a test hook reads it).

`pub(…)` › **`pub(crate) ticker: TickerHandle,`**

Keeps the epoch ticking while a guest runs.

`pub(…)` › **`pub(crate) fixed_wall_ms: Arc<AtomicI64>,`**

The `wasi:clocks/wall-clock` time every guest sees, in ms since the UNIX epoch, or
[`REAL_WALL_CLOCK`] for the host's real clock. Only a test hook changes it
(`Runtime::set_wall_clock_ms`).

**`pub(crate) const REAL_WALL_CLOCK: i64 = i64::MIN;`**

[`Shared::fixed_wall_ms`] when guests see the real wall clock.

**`const MEMORY_EXHAUSTED: &str = "Memory budget exhausted";`**

The body of the `503` for a request the memory budget cannot take.

**`pub(crate) async fn serve(`**

Serves `req` within `ctx.limits`: an oversized request body is refused before
anything is instantiated (`413`), and so is a `memory_mb` larger than the whole
memory budget (`503`); everything after that, including the waits for an in-flight
slot and for the memory reservation, and host calls, runs under `request_timeout_ms`
(`504`, or `503` if it ran out while waiting for memory).

**`async fn run(`**

Waits for an in-flight slot, then reserves `limits.memory_mb` of the memory budget
(`waiting_for_memory` is true during that wait), instantiates `pre` in a new store
that yields every epoch tick and traps once `deadline` has passed, calls
`wasi:http/incoming-handler.handle` and collects the response. Every failure becomes
an error status.

**`async fn collect_capped(mut body: HyperOutgoingBody, limits: Limits) -> Result<Bytes, BodyError>`**

Reads `body` frame by frame, failing as soon as it would exceed `max_body_bytes`, so
at most the limit plus one frame is ever buffered. Trailers are ignored.

**`fn with_authority(mut req: Request<Bytes>, service: &str) -> Request<Bytes>`**

`wasi:http` needs an authority; a path-only request without `Host` gets the service name.

**`fn trapped(service: &str, kv_status: &KvStatus, err: &wasmtime::Error) -> Response<Bytes>`**

A guest trap: `504` for an expired epoch deadline, else the status of the KV error
that caused it, else `500` (out-of-memory included).

**`struct AbortOnDrop<T>(tokio::task::JoinHandle<T>);`**

Stops the guest task if the request future is dropped.

## `crates/mesh-runtime/src/host.rs`

**Module**

Per-request host state and the linker that defines the `meshnode:service/service` world.

The linker holds exactly the world's imports, so a component importing anything else
(filesystem, sockets, unknown interfaces) fails `instantiate_pre` and is rejected at load.

**`pub(crate) struct State`**

The store data of one request's instance.

**`pub(crate) struct KvStatus(Arc<AtomicU16>);`**

The HTTP status of a backend error that trapped the guest; 0 while there was none.
Shared so `serve` can read it after the store has moved into the guest task.

`impl State` › **`pub(crate) fn new(`**

No preopens, no environment, no arguments, stdin closed, stdout and stderr to
the node log; outbound HTTP limited to `outbound`; resources capped by a [`Limiter`].

`impl State` › **`pub(crate) fn limiter(&mut self) -> &mut dyn ResourceLimiter`**

For [`wasmtime::Store::limiter`].

**`struct FixedWallClock(i64);`**

A wall clock stopped at `.0` ms since the UNIX epoch (a test hook; see
`Runtime::set_wall_clock_ms`). A negative time reads as the epoch.

**`const MAX_RESOURCES: usize = 10_000;`**

Host resources (streams, pollables, fields, requests...) one request may hold at once.
A guest that leaks handles in a loop gets an error instead of growing host memory.

**`const MAX_INSTANCES: usize = 32;`**

Core instances one request may create. A component's instance count is fixed by its
binary (wstd guests use a handful), so this only bounds what a hostile binary declares.

**`const MAX_TABLES: usize = 16;`**

Tables, and elements per table: at most 16 x 100k funcref slots (about 13 MiB of host
memory), which wasmtime does not count against `memory_mb`.

**`const MAX_MEMORIES: usize = 16;`**

Linear memories one request may create; their combined size is capped by `memory_mb`.

**`pub(crate) struct Limiter`**

A request's resource limits: the combined size of all its linear memories is capped
at `memory_mb` MiB (a refused growth makes `memory.grow` return -1, so the guest's
allocator fails and it traps), and instances, tables and table elements are bounded.

Wasmtime's own `StoreLimits::memory_size` applies to each memory separately, so the
memory total is tracked here; everything else is delegated to a `StoreLimits`.

`pub(…)` › **`memory_total: usize,`**

Bytes of linear memory granted so far, across all memories of the store.

`pub(…)` › **`memory_pending: usize,`**

The growth last granted, taken back if wasmtime then fails to perform it.

**`struct HasIo;`**

`wasi:io` is implemented directly on the resource table.

**`pub(crate) fn world_linker(engine: &Engine) -> Result<Linker<State>, RuntimeError>`**

A linker providing exactly the imports of world `meshnode:service/service`
(`wit/world.wit`), plus the `wasi:io` and `wasi:http/types` interfaces they depend on.

**`const MAX_LIST: u32 = 1000;`**

The most list entries one `list-keys` / `set-members` call returns.

**`fn kv_trap(status: &KvStatus, err: KvError) -> wasmtime::Error`**

Records the HTTP status for a backend error and turns it into a guest trap.

**`fn kv_trap_in(interface: &str, status: &KvStatus, err: KvError) -> wasmtime::Error`**

[`kv_trap`] for a call of interface `meshnode:kv/<interface>`.

**`impl local::Host for State`**

`meshnode:kv/local`. A cap breach is the guest's `err`; a backend failure traps.

`mod tests` › **`const PAGES_PER_MIB: u32 = 16;`**

64 KiB wasm pages per MiB.

## `crates/mesh-runtime/src/kv.rs`

**Module**

The storage behind `meshnode:kv/store` and `meshnode:kv/local`, supplied per request by
the embedder.

**`pub trait KvBackend: Send + Sync`**

A service's key-value data. `mesh-services` implements it over the replicated store
(`store`) and the node-local `svc_local` table (`local`).

`pub trait KvBackend: Send + Sync` › **`async fn local_get(&self, key: &str) -> Result<Option<Vec<u8>>, KvError>;`**

The live node-local value of `key` (`meshnode:kv/local`; never replicated).

`pub trait KvBackend: Send + Sync` › **`async fn local_set(`**

Sets a node-local value expiring `ttl_ms` from now (0 = never). The inner `Err` is
a cap breach, returned to the guest; the outer one traps it like any backend error.

**`pub enum KvError`**

Why a KV call failed. The guest sees a trap; the request gets the mapped HTTP status.

`mod mem` › **`pub struct MemKv`**

An in-memory [`KvBackend`] for tests: one node, no replication.

`mod mem` › **`const LOCAL_MAX_VALUE: usize = 64 * 1024;`**

The largest `local` value and key, as the node's store allows. (The 100 000-key cap
is not modelled.)

`mod mem` › `struct Inner` › **`local: BTreeMap<String, (u64, Vec<u8>)>,`**

`local` entries: key -> (expiry ms, 0 = none; value).

`mod mem` › `struct Inner` › **`now_ms: u64,`**

The clock `local` expiries are measured with; set by [`MemKv::set_now_ms`].

`mod mem` › **`struct Register`**

`value: None` is a deletion; `order` is set by ordered writes only.

`mod mem` › `impl MemKv` › **`pub fn fail_with(&self, err: Option<KvError>)`**

Makes every following call return `err` (`None` restores normal service).

`mod mem` › `impl MemKv` › **`pub fn set_max_value_len(&self, len: Option<usize>)`**

Makes writes of values longer than `len` bytes return [`KvError::Other`].

`mod mem` › `impl MemKv` › **`pub fn set_now_ms(&self, now_ms: u64)`**

Sets the "now" that `local` TTLs are measured with (starts at 0).

`mod mem` › `impl MemKv` › **`fn check(&self) -> Result<(), KvError>`**

The injected failure, if any.

`mod mem` › `impl MemKv` › **`fn check_write(&self, value: Option<&[u8]>) -> Result<(), KvError>`**

The injected failure or an oversized `value`.

## `crates/mesh-runtime/src/lib.rs`

**Module**

Meshnode's WASM service host: runs `wasi:http` components targeting world
`meshnode:service/service` (`wit/world.wit`) on wasmtime, one fresh instance per request.

**`pub struct RuntimeConfig`**

Runtime settings.

`pub struct RuntimeConfig` › **`pub max_in_flight: usize,`**

Requests served at once by this node (at least 1); further requests wait, and the
wait counts against their timeout.

`pub struct RuntimeConfig` › **`pub max_memory_mb: u32,`**

The node-wide memory budget in MiB (at least 1): every WASM request reserves its
`limits.memory_mb` from it before instantiation. Default:
[`default_memory_budget_mb`].

`pub struct RuntimeConfig` › **`pub compact_memory: bool,`**

Small, movable linear memories instead of a 4 GiB address-space reservation each
(see `engine::new_engine`). Default: on Android only.

**`pub struct SlotGuard`**

One of the runtime's in-flight slots, held by work served outside WASM (static sites);
released when dropped.

**`pub enum CodeCache`**

Where compiled components are cached between runs.

`pub enum CodeCache` › **`Mmap(PathBuf),`**

Desktop: cache files are memory-mapped.

`pub enum CodeCache` › **`Read(PathBuf),`**

Android: cache files are read into memory and deserialized, never memory-mapped.

**`pub struct RequestCtx`**

Everything a request needs from the embedder.

`pub struct RequestCtx` › **`pub outbound: Vec<String>,`**

`host:port` destinations the service may call.

**`pub struct Runtime`**

One engine and linker per node; owns the epoch ticker.

**`pub struct Loaded`**

A validated, compiled component ready to serve requests. Cheap to clone.

`impl Runtime` › **`pub async fn load(&self, hash: [u8; 32], wasm: &[u8]) -> Result<Loaded, RuntimeError>`**

Compiles `wasm` (or takes it from the code cache) and validates it against the
world: it must export `wasi:http/incoming-handler` and import nothing outside the
world. `hash` is trusted to identify `wasm` (callers pass the blob hash); it keys
the cache and is not checked against the bytes.

`impl Runtime` › **`pub async fn handle(`**

Serves one request in a fresh instance. Never fails: errors become HTTP statuses.

`impl Runtime` › **`pub async fn acquire_slot(&self, deadline: Instant) -> Option<SlotGuard>`**

Takes an in-flight slot, waiting at most until `deadline`; `None` if none freed up
by then. For requests served without WASM, which count against `max_in_flight`
like WASM requests do.

`impl Runtime` › **`pub fn cache_stats(&self) -> (u64, u64)`**

Code cache `(hits, misses)` since this runtime was created.

`impl Runtime` › **`pub fn epoch_ticks(&self) -> u64`**

How many times the epoch ticker has advanced the engine's epoch (it only ticks
while a request is in flight).

`impl Runtime` › **`pub fn set_wall_clock_ms(&self, ms: Option<i64>)`**

Makes every guest's `wasi:clocks/wall-clock` read `ms` (milliseconds since the UNIX
epoch) from the next request on; `None` restores the real clock. For contract tests
that sign tokens at a fixed instant.

`impl Runtime` › **`pub fn instantiations(&self) -> u64`**

How many component instances this runtime has created.

## `crates/mesh-runtime/src/outbound.rs`

**Module**

The outbound HTTP allowlist (sub-spec 3 §3.3): a service may only call the `host:port`
destinations in its manifest.

**`const LOGGED_DENIALS: u32 = 10;`**

Denied requests logged one by one per request; the rest get one summary line.

**`pub(crate) struct Outbound`**

The `wasi:http` hooks of one request.

`pub(…)` › **`denied: u32,`**

Requests denied so far in this request.

`impl Outbound` › **`fn note_denied(&mut self) -> bool`**

Counts a denial; true while it should be logged on its own.

`impl Outbound` › **`fn allows(&self, uri: &Uri) -> bool`**

Whether `uri`'s `host:port` equals an allowlist entry, ignoring case. The port
defaults to 443 for `https` and 80 for `http`; a URI without a host, or with userinfo
in its authority, is never allowed.

## `crates/mesh-runtime/src/ram.rs`

**Module**

The node-wide memory budget's default: half of the machine's physical RAM, capped.

**`const MAX_DEFAULT_MB: u32 = 4096;`**

The budget when the machine's RAM cannot be read, and the cap otherwise.

**`const MIN_DEFAULT_MB: u32 = 64;`**

The smallest default budget: one service at the default `memory_mb`.

**`pub fn default_memory_budget_mb() -> u32`**

The default for `RuntimeConfig::max_memory_mb`: half of physical RAM in MiB, at most
4096 and at least 64; 4096 when the RAM cannot be read.

**`fn parse_meminfo(meminfo: &str) -> Option<u64>`**

`MemTotal` from `/proc/meminfo` (given in kB), in bytes.

## `crates/mesh-runtime/src/stdio.rs`

**Module**

Guest stdout and stderr, line-buffered into `tracing` (sub-spec 3 §2.2).

**`const MAX_LINE: usize = 4096;`**

The longest line logged; the rest of a longer line is dropped.

**`const MAX_LINES: usize = 1000;`**

Lines logged per stream and request; a guest printing in a loop cannot flood the log.

**`const WRITE_CHUNK: usize = 64 * 1024;`**

Bytes one write may carry, as reported by `check-write`.

**`pub(crate) struct GuestOutput`**

A guest's stdout or stderr: every call to `async_stream` / `p2_stream` yields a stream
with its own line buffer, logging under `service`.

`pub(…)` › **`lines: Arc<AtomicUsize>,`**

Lines seen so far, shared by every sink of this stream.

**`struct LineSink`**

Splits written bytes into lines and logs each. A partial last line is logged when the
sink is dropped, which happens when the instance's resource table is.

`struct LineSink` › **`line: Vec<u8>,`**

The current line, at most [`MAX_LINE`] bytes; the rest of a longer line is dropped.

## `crates/mesh-runtime/src/test_fixtures.rs`

**Module**

Test-only (`test-hooks`): builds the guest fixtures in `tests/fixtures` (a separate cargo workspace) for
`wasm32-wasip2` and hands out their bytes.

The build runs once per test process into its own target dir under the workspace
target (`fixtures`), so it never waits on the outer cargo's target-dir lock.
An exclusive file lock serializes concurrent test binaries; whoever comes second finds
the build up to date.

**`pub fn fixture(name: &str) -> Vec<u8>`**

The bytes of fixture `<name>.wasm`.

**`fn build_wasm(manifest: &Path, subdir: &str) -> PathBuf`**

Builds the workspace at `manifest` for `wasm32-wasip2` (release) into
`<workspace target>/<subdir>`; returns the directory holding
the `.wasm` files.

**`fn workspace_target_dir() -> PathBuf`**

`<target>` from the test binary's path `<target>/<profile>/deps/<binary>`.

## `crates/mesh-runtime/tests/common/mod.rs`

**Module**

The guest fixtures are built by `mesh_runtime::test_fixtures` (shared with later crates).

## `crates/mesh-runtime/tests/fixtures/Cargo.toml`

**`[workspace]`** (note)

Guest components used by mesh-runtime's tests. A separate workspace (excluded from the
main one), built for wasm32-wasip2 by `tests/common/mod.rs` into `<target>/fixtures`.

## `crates/mesh-runtime/tests/fixtures/bad/src/lib.rs`

**Module**

Lists the guest's working directory. Rust std reaches the filesystem through
`wasi:filesystem/preopens` and `wasi:filesystem/types`, which are outside the
`meshnode:service/service` world, so the host must refuse to load this component.

## `crates/mesh-runtime/tests/fixtures/counter/src/lib.rs`

**Module**

Exercises every `meshnode:kv/store` call through HTTP routes. Values come from the
query string (`v`, `m`, ...) or, for `/set`, from the request body when it is not empty.

## `crates/mesh-runtime/tests/fixtures/echo/src/lib.rs`

**Module**

Returns the request body; `?size=N` returns N bytes of `a` instead.
Prints one line to stdout and one to stderr per request. `?lines=N` also prints N more
stdout lines; `?partial` ends by writing the marker PARTIAL-MARK-7f3a to stdout without a newline.

## `crates/mesh-runtime/tests/fixtures/hog/src/lib.rs`

**Module**

Allocates 1 MiB blocks and keeps them until allocation fails (which aborts, a trap).
After each block it records the number of MiB held so far under KV key `mib`.

## `crates/mesh-runtime/tests/fixtures/local/src/lib.rs`

**Module**

Exercises `meshnode:kv/local` through HTTP routes, next to `meshnode:kv/store` so a test
can tell the two apart. Values come from the query string (`v`) or, for `/lset`, from
the request body when it is not empty.

## `crates/mesh-runtime/tests/fixtures/outbound/src/lib.rs`

**Module**

Fetches `?url=<uri>` with an outgoing GET. Answers (always 200) with `<status> <body>`,
or `error: <code>` when the request is refused or fails.

Uses the raw `wasi:http` calls rather than `wstd`'s client: that one sends the request
body concurrently and reports its I/O error instead of the host's refusal.

## `crates/mesh-runtime/tests/fixtures/spin/src/lib.rs`

**Module**

Loops forever without yielding: the request can only end by being interrupted.

## `crates/mesh-runtime/tests/limits.rs`

**Module**

Per-request limits: CPU and wall time, memory, request and response bodies, and the
in-flight cap. Timing assertions are generous upper bounds, never exact durations.

**`async fn serve_within(`**

Serves one request, failing the test (instead of hanging it) if no response arrives
within `bound`. Returns the status and how long it took.

**`fn epoch_deadline_interrupts_spin_on_one_thread()`**

Epoch interruption alone stops a spinning guest: on a single-threaded runtime the
spinning guest holds the only thread, so the outer `tokio::time::timeout` cannot fire.

**`async fn spinning_guests_do_not_starve_other_tasks()`**

Spinning guests yield to the executor: with more spinning requests than worker
threads, other tasks on the runtime keep running long before the spins time out.

**`struct StalledKv;`**

A backend whose every call never completes: the guest waits in a host call, where
epoch interruption cannot reach it, so only the outer timeout ends the request.

**`async fn memory_cap_gives_500_compact()`**

The same cap and out-of-memory status with compact memories (small reservation and
guard, movable on growth).

**`async fn queued_spin_frees_slot_within_one_timeout()`**

The epoch deadline counts the time spent waiting for a slot: a spinning guest that
got its slot late is stopped when its request times out, not a full timeout later.

**`async fn epoch_ticker_parks_when_idle()`**

The epoch ticker only runs while a request is in flight.

**`fn memory_defaults()`**

The defaults: a budget of half the machine's RAM, capped at 4 GiB; compact memories
only on Android.

**`async fn wait_instantiated(rt: &Runtime, before: u64, n: u64)`**

Waits until `rt` has created `n` more instances than `before`.

**`async fn memory_budget_waits_then_503()`**

Two 48 MiB requests under a 64 MiB budget: the second waits for the first's
reservation. It gets `503 Memory budget exhausted` when the first holds it past the
second's timeout, and is served when the first finishes in time.

**`async fn request_larger_than_budget_503()`**

A request reserving more than the whole budget is refused at once.

**`async fn compact_memory_engine_serves()`**

An engine with compact memories builds and serves.

**`async fn acquire_slot_shares_in_flight_cap()`**

[`Runtime::acquire_slot`] takes a slot from the same in-flight semaphore as WASM
requests, waiting at most until its deadline.

## `crates/mesh-runtime/tests/outbound.rs`

**`async fn responder() -> u16`**

A minimal HTTP/1.1 responder: every request gets `200` with body `pong`.

## `crates/mesh-runtime/tests/stdio.rs`

**`fn log() -> &'static Capture`**

The guest runs on another thread than the test, so the subscriber is global. Tests tell
their lines apart by content.

**`async fn run_echo(uri: &str) -> String`**

Runs `echo` on `uri`; returns everything logged so far.

## `crates/mesh-runtime/wit/world.wit`

**`world service`**

A Meshnode service: a `wasi:http` handler that stores its data in `meshnode:kv`
(`store`, replicated; `local`, this node only).
No filesystem, no sockets, no environment variables, no arguments, no preopened
directories. `wasi:io` and `wasi:http/types` come in as dependencies of the imports.
