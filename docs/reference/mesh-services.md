# mesh-services: code reference

The source comments of this area, moved here when comments were removed from the code
(2026-12-13). Each entry names the declaration or line the comment was attached to.

## `crates/mesh-services/Cargo.toml`

**`test-hooks = ["mesh-core/test-hooks", "mesh-runtime/test-hooks"]`** (note)

Test-only helpers: injectable deployer timings, pausing the deployer, code cache stats.

## `crates/mesh-services/examples/meshdev.rs`

**Module**

Demo and manual-check driver for the node core and its services. Replaced by `meshd` in
sub-spec 4.

`meshdev <data-dir> init | join <ticket-text> | run`, then a REPL on stdin.

**`const BODY_PRINT_LIMIT: usize = 4096;`**

Largest response body printed in full by `call`.

**`fn deploy_opts(node: &Node, flags: &[&str], allow_outbound: bool) -> Result<DeployOpts, String>`**

Parses the flags after `deploy wasm|static <name> <src>`. `--outbound` is wasm only.

**`fn parse_call(line: &str) -> Option<(&str, &str, &str, &str)>`**

Splits `call <name> <METHOD> <path> [body...]`; the body is the rest of the line.

**`fn render_body(body: &[u8]) -> String`**

The body as lossy UTF-8, cut after [`BODY_PRINT_LIMIT`] bytes.

**`fn parse_put(line: &str) -> Option<(&str, &str, &str)>`**

Splits `put <ns> <key> <value...>`: ns and key are the first two words after `put`; the
value is the rest of the line after the key, minus its leading whitespace.

**`fn next_word(s: &str) -> Option<(&str, &str)>`**

The first whitespace-delimited word of `s` and the text after it.

## `crates/mesh-services/src/deployer.rs`

**Module**

The deployer (spec §5.2): one supervised task per node that keeps the active table in
line with the manifests in `_mesh` and this node's placement.

Store change events and node events are only wake-up signals: every wake-up runs a
full scan of the manifests, so a lost event costs nothing. A scan also runs every
`rescan_every` and when either event stream lags. Placement depends on the membership
snapshot, which the node updates after the `_mesh` change that caused it, so membership
and tag changes are picked up from `NodeEvent::MembersChanged`.

While the node re-bootstraps its store is emptied and refilled, so a scan then leaves
every known and active service as it is (it may only add services); the scan after
`RebootstrapDone` brings everything up to date.

**`const FETCH_TIMEOUT: Duration = Duration::from_secs(300);`**

A fetch that takes longer is abandoned and retried.

**`const STOP_TIMEOUT: Duration = Duration::from_secs(5);`**

How long `stop` waits for the deployer before aborting it.

**`pub struct DeployerTimings`**

The deployer's intervals. `Default` is the spec's values.

`pub struct DeployerTimings` › **`pub rescan_every: Duration,`**

A full scan runs at least this often (events are lossy).

`pub struct DeployerTimings` › **`pub retry_min: Duration,`**

The first retry after a failed fetch or load; doubled on each further failure.

**`pub(crate) struct Active`**

A service this node serves. Requests clone the `Arc`, so an in-flight request finishes
on the version it started with.

`pub(…)` › **`Static(Arc<StaticSite>),`**

The collection is fetched and its index loaded.

**`pub(crate) struct Known`**

A deployed service as the last scan saw it.

**`pub(crate) struct Shared`**

State shared by `Services` and the deployer.

`pub(…)` › **`pub paused: watch::Sender<bool>,`**

While true the deployer does not scan (a test hook; always present so the loop
has one shape).

`pub(…)` › **`pub scanning: tokio::sync::Mutex<()>,`**

Held by the deployer for each scan (checking `paused` under it), so a pause can wait
until no scan runs.

`pub(…)` › **`pub gc_lock: tokio::sync::RwLock<()>,`**

Blob GC holds the write side while it decides and removes; deploys hold the read
side from storing a blob until its manifest is written, so GC never removes a blob
a deploy is about to reference (this also serializes GC passes).

`pub(…)` › **`pub owned_file: Mutex<()>,`**

Serializes read-modify-write cycles of `owned.json` (see `gc`).

`pub(…)` › **`pub gc_hold: watch::Sender<bool>,`**

Test hook: while true, a GC pass that has chosen blobs to remove waits (holding the
lock) before re-checking and removing them.

`pub(…)` › **`pub gc_reached: tokio::sync::Notify,`**

Test hook: notified when a pass reaches that wait.

`pub(…)` › **`pub scans: AtomicU64,`**

Scans the deployer has finished (a test hook reads it).

`impl Shared` › **`pub fn active_kinds(&self) -> Vec<ServiceKind>`**

What every active service was loaded from.

**`pub(crate) struct DeployerTask`**

The running deployer; [`DeployerTask::stop`] ends it.

`impl DeployerTask` › **`pub async fn stop(self)`**

Stops the deployer and waits until it, and every fetch it started, has ended, so
none of them holds the node any more.

**`struct AbortOnDrop(JoinHandle<()>);`**

Aborts the task when dropped.

**`async fn supervise(shared: Arc<Shared>, timings: DeployerTimings, mut stop: watch::Receiver<bool>)`**

Runs the deployer and restarts it with backoff if it panics.

**`struct Track`**

A service whose wanted payload is not the active one.

`struct Track` › **`failed: Option<LocalStatus>,`**

The last failure, shown until the next attempt starts.

`struct Deployer` › **`sizes: BTreeMap<String, u64>,`**

Bytes per namespace as of the last periodic rescan: computing them reads the whole
store, so the other wake-ups reuse these.

**`fn relevant(ch: &Change) -> bool`**

A manifest or a data generation changed.

**`fn wakes(ev: &NodeEvent) -> bool`**

The membership snapshot (roles, removals, tags) changed, or the store was replaced.

`impl Deployer` › **`async fn scan(&mut self, periodic: bool)`**

A full scan; `periodic` (the rescan tick) also recomputes the namespace sizes.

`impl Deployer` › **`fn forget(&mut self, name: &str)`**

Undeployed: stop serving and forget it.

`impl Deployer` › **`fn want(&mut self, name: &str, kind: &ServiceKind) -> LocalStatus`**

Makes sure `kind` is being fetched (unless waiting to retry); the previous version,
if any, keeps serving. Returns the local status.

`impl Deployer` › **`fn swap_in(&mut self, name: &str, kind: &ServiceKind, payload: Payload)`**

The fetched payload replaces the active one, under the latest manifest.

`impl Deployer` › **`fn release_due(&mut self)`**

Lets the next scan retry every track whose backoff has elapsed. (Clearing the
deadline here, not in the scan, keeps a failing or paused scan from spinning.)

`impl Deployer` › **`fn next_retry(&self) -> Option<Instant>`**

The earliest pending retry.

**`async fn load(shared: &Shared, kind: &ServiceKind) -> Result<Payload, String>`**

Fetches the payload (a no-op when it is already here) and loads it.

**`fn owned(shared: &Shared, hash: BlobHash)`**

Records a fetched module or root as service-owned (blob GC may then remove it once it
is unreferenced). A failure only means the blob is never collected.

## `crates/mesh-services/src/dispatch.rs`

**Module**

Request dispatch: [`Services::handle`] (spec §5.3) and [`Services::local_state`], both
answered from [`Services::route`] so they always agree.

**`pub enum LocalState`**

Whether this node serves a service itself right now, and if not, why not.

`pub enum LocalState` › **`Active,`**

Served here.

`pub enum LocalState` › **`NotPlaced,`**

Deployed, but its placement does not select this node
(`503 Service not placed on this node`).

`pub enum LocalState` › **`NotReady,`**

Placed here, but not fetched and loaded yet (`503 Service not yet replicated`).
Also reported when this node cannot read the service's manifest.

`pub enum LocalState` › **`Frozen,`**

This node is re-bootstrapping, or its store is not a full replica (yet): its store is
incomplete (`503 Node re-bootstrapping`).

`pub enum LocalState` › **`NotDeployed,`**

No manifest (`404 Service not deployed`).

**`enum Route`**

What this node does with a request for a service.

`enum Route` › **`Refuse(Refusal),`**

Refused with the status of this state (never `Active`).

`enum Route` › **`Unreadable,`**

The manifest cannot be read here (`500`).

`impl Services` › **`pub async fn handle(&self, name: &str, req: http::Request<Bytes>) -> Response<Bytes>`**

Serves one request for service `name` on this node. Never fails: every outcome is
an HTTP response.

`impl Services` › **`pub async fn local_state(&self, name: &str) -> LocalState`**

What [`Services::handle`] would do with a request for `name` now: serve it
(`Active`), or answer the `503` or `404` of the other states. A manifest this node
cannot read (`handle` answers `500`) is reported as `NotReady`: another host may
still serve the service.

`impl Services` › **`async fn serve(`**

Serves a request for an active service. WASM requests are bounded by the runtime;
a static-site request takes an in-flight slot too, and slot wait and serving run
under the manifest's `request_timeout_ms` (`504`).

## `crates/mesh-services/src/error.rs`

**Module**

The error type of `mesh-services` (spec §7).

`pub enum ServicesError` › **`"{0} must run on a host: this device does not hold the services' data (run it on a host device)"`**

The operation needs a full replica of the mesh's data, which this node (a client, or
a client re-invited as a host before its rebuild) does not hold.

## `crates/mesh-services/src/gc.rs`

**Module**

Blob GC (spec §5.5): a service blob that no manifest and no active service references
is removed once it has been unreferenced for 24 hours.

The first-unreferenced times live in `<data>/services/gc.json` and are measured with the
node's wall clock. A pass never removes anything unless the node is `Running`: while it
re-bootstraps or is removed, the manifests in `_mesh` may be incomplete.

The GC only considers blobs services own: the modules and static roots this node
deployed or fetched for a service, recorded in `<data>/services/owned.json` (a static
root's children are covered by its collection). Anything else pinned on the node, such
as a blob the app added itself, is never collected here. An owned hash is dropped from
the set once it is removed.

A pass holds the write side of `Shared::gc_lock`, which deploys hold (read side) from
storing a blob until its manifest is written. Just before removing, it recomputes the
referenced set, so a manifest that arrived from another node meanwhile also saves a blob.

Each pass first sweeps the node-local service entries (`svc_local`): expired ones and
those of purged data generations.

**`const GRACE_MS: u64 = 24 * 60 * 60 * 1000;`**

How long a blob must stay unreferenced before it is removed.

**`pub(crate) const GC_EVERY: Duration = Duration::from_secs(60 * 60);`**

The GC runs this often.

**`const STOP_TIMEOUT: Duration = Duration::from_secs(10);`**

How long `stop` waits for a pass before aborting it.

**`struct GcState`**

`gc.json`: lower-case hex hash -> wall-clock ms when it was first seen unreferenced.

**`struct Owned`**

`owned.json`: the lower-case hex hashes of the blobs services own.

**`fn update_owned(`**

Loads `owned.json`, lets `f` change it and saves it if `f` returns true, all under
`Shared::owned_file`.

**`pub(crate) fn mark_owned(shared: &Shared, hash: BlobHash) -> Result<(), ServicesError>`**

Records `hash` (a module or a static root, pinned on this node) as service-owned, so
the GC may remove it once nothing references it.

**`fn owned(shared: &Shared) -> BTreeSet<String>`**

The hashes services own, as lower-case hex.

**`async fn referenced(shared: &Shared) -> Result<Option<BTreeSet<BlobHash>>, ServicesError>`**

Every hash that must stay: manifests' modules and roots, static roots' children, and
the active table. `None` if the node is not `Running` (before or after reading).

**`async fn hold_point(shared: &Shared)`**

Where the test hook pauses a pass that has chosen blobs to remove.

**`async fn sweep_local(shared: &Shared) -> Result<(), ServicesError>`**

Node-local service entries (`meshnode:kv/local`): deletes the expired ones, and every
entry of a purged data generation (a namespace whose generation is below the service's
current one). Generations only grow, so a stale view of them (e.g. mid re-bootstrap)
can only spare entries, never delete reachable ones; this runs whatever the status.

**`pub(crate) async fn run_once(shared: &Shared) -> Result<(), ServicesError>`**

One GC pass: node-local entries, then blobs.

**`pub(crate) struct GcTask`**

The running hourly GC; [`GcTask::stop`] ends it.

`impl GcTask` › **`pub async fn stop(self)`**

Stops the task and waits until it has dropped its node handle.

## `crates/mesh-services/src/kv.rs`

**Module**

A service's key-value data over the gated store.

**`pub struct ServiceKv`**

[`KvBackend`] over one namespace of the replicated store. The namespace is fixed at
construction, so a service cannot reach another one. Writes go through the store's
write gate, which refuses them on a removed or re-bootstrapping node.

`local_*` use the node-local `svc_local` entries of the same namespace. The namespace
is generation-qualified, so after a purge the old generation's local entries are
unreachable (and the GC pass deletes them). Local writes create no op and are not
gated.

## `crates/mesh-services/src/lib.rs`

**Module**

Meshnode services: manifests in `_mesh`, deploy/undeploy/purge, and the KV adapter that
gives each service its namespace of the replicated store; placement, the deployer that
fetches and loads what this node runs, request dispatch and status.

## `crates/mesh-services/src/manifest.rs`

**Module**

Where manifests and data generations live in `_mesh`, and how they are read.

**`pub(crate) const MAX_MODULE_BYTES: u64 = 64 << 20;`**

The largest WASM module a service may have (64 MiB): bigger ones are refused at deploy
and never read into memory by the deployer.

**`pub(crate) fn module_too_large(len: u64) -> Option<String>`**

Why a module of `len` bytes is refused, if it is.

**`pub fn gen_key(name: &str) -> String`**

`_mesh` grow-only set of `name`'s data generations (`u64`, 8 bytes big-endian).

**`pub fn data_ns(name: &str, gen_no: u64) -> String`**

The namespace holding `name`'s data in generation `gen`.

**`pub(crate) fn split_data_ns(ns: &str) -> Option<(&str, u64)>`**

The inverse of [`data_ns`]: `(name, generation)`, or `None` if `ns` is not a service's
data namespace (unambiguous: service names hold no `.`).

**`pub async fn current_generation(store: &StoreHandle, name: &str) -> Result<u64, NodeError>`**

The current data generation of `name`: the largest set member, 0 if there is none.

**`pub(crate) async fn read_manifest(`**

The live manifest of `name`, `None` if undeployed (or never deployed).

## `crates/mesh-services/src/ops.rs`

**Module**

Deploy, undeploy, purge and the `set_*` operations (spec §4.2, §7).

**`pub struct ServicesConfig`**

Settings for [`Services::start`].

`pub struct ServicesConfig` › **`pub cache: Option<CodeCache>,`**

Where compiled components are cached. `None` (the default) is
`<data>/services/cache`, memory-mapped on desktop and read into memory on Android;
`Some(CodeCache::None)` turns the cache off.

`pub struct ServicesConfig` › **`pub max_in_flight: usize,`**

WASM and static-site requests served at once.

`pub struct ServicesConfig` › **`pub max_memory_mb: Option<u32>,`**

The node-wide memory budget for WASM requests, in MiB. `None` (the default) is
[`mesh_runtime::default_memory_budget_mb`].

**`fn default_cache(data_dir: &Path) -> CodeCache`**

The code cache [`ServicesConfig::cache`]`: None` stands for.

**`pub struct DeployOpts`**

What a deploy sets on a new manifest. `Default` is the spec defaults.

**`pub struct Services`**

A node's services: deploy operations, the deployer, dispatch and status.

`pub struct Services` › **`write: Mutex<()>,`**

Serializes this node's manifest read-modify-write cycles.

`impl Services` › **`pub async fn start(node: &Node, cfg: ServicesConfig) -> Result<Services, ServicesError>`**

Starts the runtime and the deployer, which stops with the node (or with
[`Services::shutdown`]).

`impl Services` › **`pub async fn start_with_timings(`**

[`Services::start`] with other deployer intervals.

`impl Services` › **`pub async fn shutdown(self)`**

Stops the deployer and its fetches, then drops this node's handle, so the node's
store file is released once the node shuts down too.

`impl Services` › **`pub async fn pause_deployer(&self, on: bool)`**

While `on`, the deployer leaves the active table as it is (it scans again once
resumed). Fetches already running still complete. Pausing returns once no scan is
running, so none started before the pause can still change the table.

`impl Services` › **`pub fn deployer_scans(&self) -> u64`**

How many scans the deployer has finished.

`impl Services` › **`pub async fn start_with_gc_interval(`**

[`Services::start`] with another GC interval.

`impl Services` › **`pub async fn gc_now(&self) -> Result<(), ServicesError>`**

Runs one blob GC pass now.

`impl Services` › **`pub fn hold_gc(&self, on: bool)`**

While `on`, a GC pass that has chosen blobs to remove waits before removing them.

`impl Services` › **`pub async fn gc_held(&self)`**

Resolves once a GC pass has reached the wait of [`Services::hold_gc`].

`impl Services` › **`pub fn cache_stats(&self) -> (u64, u64)`**

The code cache's `(hits, misses)` since start.

`impl Services` › **`pub fn instantiations(&self) -> u64`**

How many WASM instances the runtime has created.

`impl Services` › **`pub async fn undeploy(&self, name: &str) -> Result<(), ServicesError>`**

Deletes the manifest; the service's data stays. Undeploying a service that is not
deployed is not an error.

`impl Services` › **`pub async fn purge(&self, name: &str) -> Result<(), ServicesError>`**

Starts a new data generation, then tombstones the old namespace on this node.
Allowed whether or not the service is deployed.

Refused with [`ServicesError::NotFullReplica`], before anything is written, on a node
whose store is not Full (sub-spec 8a): it may not write the old namespace's
tombstones (`OutOfScope`), and a generation bump without them would leave the old
data on every host for good.

`impl Services` › **`async fn update(`**

Rewrites the manifest with `version + 1` after `f`.

`impl Services` › **`async fn write_new(`**

Writes a manifest for `kind` at the next version.

`impl Services` › **`async fn put(&self, m: ServiceManifest) -> Result<ServiceManifest, ServicesError>`**

Validates, then writes `m`.

## `crates/mesh-services/src/placement.rs`

**Module**

Which hosts run a service (spec §5.1): the rules live in `mesh-forward`, which a thin
client shares; the deployer and dispatch use them here.

## `crates/mesh-services/src/static_site.rs`

**Module**

The native static-site handler (spec §6): a collection's path → hash map, loaded once
when the site is swapped in, and a `GET`/`HEAD` server over it.

**`const MAX_FILE: u64 = 64 << 20;`**

A file larger than this is not served.

**`pub struct StaticSite`**

A loaded static site.

`impl StaticSite` › **`pub async fn load(blobs: &Blobs, root: [u8; 32]) -> Result<StaticSite, ServicesError>`**

Reads the index of the collection rooted at `root`; it must be stored here.

`impl StaticSite` › **`pub async fn serve(&self, blobs: &Blobs, req: &Request<Bytes>) -> Response<Bytes>`**

Serves one request. Never fails: every outcome is an HTTP response.

`impl StaticSite` › **`fn is_dir(&self, key: &str) -> bool`**

Whether some file lies below `key/`.

**`fn normalise(path: &str) -> Option<Vec<String>>`**

Percent-decodes each segment once and returns the non-empty ones. `None` for anything
that is not a plain relative path: `.` or `..` segments, backslashes, NUL, an encoded
`/` (which would change the segmentation), a bad escape or non-UTF-8 bytes.

**`fn redirect(key: &str, query: Option<&str>) -> Response<Bytes>`**

`301` to the slashed path, keeping the query. The target is built from the normalised
(decoded) `key`, each segment re-encoded, so it is always a single-slash absolute path
(a request path of `//docs` must not become the protocol-relative `//docs/`).

**`fn matches(req: &Request<Bytes>, etag: &str) -> bool`**

Whether `If-None-Match` names `etag` (or is `*`). Weak validators compare as equal.

## `crates/mesh-services/src/status.rs`

**Module**

What [`Services::services`] reports (spec §5.4).

**`pub struct ServiceStatus`**

One deployed service as this node sees it.

`pub struct ServiceStatus` › **`pub generation: u64,`**

The current data generation (its namespace is `data_ns(name, generation)`).

`pub struct ServiceStatus` › **`pub placed_hosts: Vec<NodeId>,`**

Effective hosts the placement selects; empty is a warning for the UI.

`pub struct ServiceStatus` › **`pub data_bytes: u64,`**

Bytes in the current data namespace, as of the deployer's last periodic rescan.

**`pub enum LocalStatus`**

The service on this node.

`pub enum LocalStatus` › **`Fetching,`**

Placed here; the wanted module or root is being fetched and loaded. A previous
version, if any, serves meanwhile.

`pub enum LocalStatus` › **`Ready`**

Serving the manifest at `version`.

`pub enum LocalStatus` › **`Failed`**

The last fetch or load failed; it is retried at `retry_at`. A previous version, if
any, still serves.

`impl Services` › **`pub fn services(&self) -> Vec<ServiceStatus>`**

Every deployed service, sorted by name, as of the deployer's last scan (placed hosts
are computed now).

## `crates/mesh-services/tests/common/mod.rs`

**Module**

Harness for the in-process node tests: loopback only, relay and discovery off, fast timings.

**`pub const T: Duration = Duration::from_secs(30);`**

Default timeout for a single await in the tests.

**`pub async fn wait_until<F: FnMut() -> bool>(what: &str, limit: Duration, mut cond: F)`**

Polls `cond` until it holds. Panics after `limit`.

## `crates/mesh-services/tests/deployer.rs`

**Module**

Placement, the deployer loop, dispatch and status on small meshes (spec §5.1–§5.4).

**`async fn warm_cache() -> CodeCache`**

A code cache shared by every test in this process, filled once with the fixtures used
here. Compiling a component in a debug build takes seconds; a dozen tests compiling the
same fixtures at once on every node would make the ready waits time out.

**`struct Net`**

A founder host plus one node per `(role, tags)`; every node runs `Services`.

**`async fn net_on(`**

[`net`] with every node on `clock` when given.

**`async fn wait_kv(node: &Node, ns: &str, key: &str, want: &str)`**

Waits until `node` holds `want` at `ns/key`.

**`async fn split(n: &Net)`**

Cuts A (index 0) off from B (index 1) both ways.

**`async fn full_sync_since(node: &Node, ms: u64)`**

Waits until `node` completed a full sync at or after wall time `ms`.

**`async fn make_a_stale(n: &Net, clock: &ManualClock)`**

In a net of founder X, A (index 1) and C (index 2) on `clock`: cuts A off and moves the
clock past A's 80-day staleness while X and C keep syncing, so A re-bootstraps on its
next contact. A stays cut off.

**`async fn rebootstrap_freezes_services()`**

While its node re-bootstraps (store emptied, `_mesh` refilling), a node's services
answer 503 and the deployer keeps every active service; afterwards they serve again.

**`async fn state_and_answer(svc: &Services, name: &str) -> (LocalState, u16, String)`**

`local_state` and what `handle` answers, for one service on one node.

**`async fn local_state_reports_each_state()`**

`local_state` reports every state, each matching what `handle` answers.

**`async fn hold_slot(svc: &std::sync::Arc<Services>) -> tokio::task::JoinHandle<u16>`**

Starts a `spin` request that holds `svc`'s only slot for its 1.5 s timeout; returns
once it runs.

**`async fn static_counts_in_flight()`**

Static-site requests take an in-flight slot: with one slot, held by a spinning WASM
request, a static request waits; it times out per its own deadline, or is served once
the slot is released.

## `crates/mesh-services/tests/gc.rs`

**Module**

Blob GC (spec §5.5): service blobs unreferenced for 24 h are removed.

**`async fn one_with(gc_every: Option<Duration>, blob_gc_tick: Option<Duration>) -> One`**

[`one`] with another iroh-blobs GC tick (one blob removal takes about three ticks).

`async fn corrupt_gc_file_starts_fresh(…)` › **`async fn held_at_boundary(t: &One) -> BlobHash`**

Records v1 as unreferenced, moves to +24 h, and returns with a GC pass held between
deciding to remove v1 and removing it.

`async fn corrupt_gc_file_starts_fresh(…)` › **`async fn gc_removes_many_blobs_in_one_sweep()`**

A pass removes all its doomed blobs with one sweep: three blobs take about as long as
one removal (two to three blob-GC ticks), not three removals in a row (six or more).

`async fn corrupt_gc_file_starts_fresh(…)` › **`async fn gc_leaves_blobs_services_do_not_own()`**

Only service blobs are collected: a blob the app added to the node's blob store itself
survives, while an unreferenced service module is removed.

`async fn corrupt_gc_file_starts_fresh(…)` › **`async fn local_rows(t: &One, ns: &str) -> usize`**

The node's `svc_local` entries of namespace `ns` (live and expired).

## `crates/mesh-services/tests/ops.rs`

**Module**

Manifest operations and the KV adapter (spec §4, §7).

## `crates/mesh-services/tests/static_site.rs`

**Module**

The native static-site handler (spec §6), end to end through `Services::handle`.
