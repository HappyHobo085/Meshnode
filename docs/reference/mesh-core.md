# mesh-core: code reference

The source comments of this area, moved here when comments were removed from the code
(2026-12-13). Each entry names the declaration or line the comment was attached to.

## `crates/mesh-core/Cargo.toml`

**`test-hooks = ["mesh-store/test-hooks"]`** (note)

Test-only helpers; the crate's own tests enable it through the dev-dependency below.

## `crates/mesh-core/src/blobs.rs`

**Module**

Minimal content-addressed blobs (spec §8): an iroh-blobs `FsStore` at `<data>/blobs/`,
served behind the membership gate, fetched from online members in RTT order and
protected from GC by a named pin tag. iroh-blobs' GC loop is on but gated: its protect
callback aborts every run unless `Blobs::remove` armed one, so nothing is ever collected
on its own. Fetches hold a temp tag so an armed sweep cannot take their data.

**`pub type BlobHash = Hash;`**

The hash type of a blob or collection.

**`const MAX_COLLECTION_ROOT: u64 = 16 << 20;`**

A collection root (32 bytes per entry) larger than this is not loaded.

**`const LOOP_GRACE: Duration = Duration::from_secs(5);`**

Slack added to three GC ticks before the GC loop counts as dead (a long mark phase on a
big store delays a tick).

**`pub enum BlobKind`**

What a pin protects.

`pub enum BlobKind` › **`Raw,`**

A plain blob.

`pub enum BlobKind` › **`Collection,`**

A collection root and its children.

**`struct Sweep`**

Coordinates `remove` with iroh-blobs' GC loop, which is the only public way to delete
data. The loop wakes every `tick`; its protect callback (run after the mark phase,
before the sweep) aborts the run unless a `remove` armed it, so nothing untagged is
ever deleted otherwise. A `remove` takes about three ticks.

`struct Sweep` › **`lock: tokio::sync::Mutex<()>,`**

Serialises `remove` calls.

`struct Sweep` › **`reported_dead: AtomicBool,`**

Set once the dead loop has been logged.

`struct SweepState` › **`phase: u8,`**

0 idle; 1 armed, but a run already past its mark phase may still call back (it may
have read the tags before the pin was deleted); 2 the next run's mark began after
arming, so that run sweeps.

`struct SweepState` › **`ticks: u64,`**

Callback invocations so far.

`struct SweepState` › **`swept_at: u64,`**

The tick that let a sweep proceed.

`struct SweepState` › **`last_tick: Instant,`**

When the loop last called back (or was started).

`impl Sweep` › **`fn dead_after(&self) -> Duration`**

No callback for this long means iroh's GC loop ended (it stops for good on a GC error).

`impl Sweep` › **`fn on_run(&self) -> ProtectOutcome`**

The GC loop's protect callback.

`impl Sweep` › **`async fn wait(`**

Waits until `done` holds, failing if the loop goes quiet for `dead_after`.

`impl Sweep` › **`async fn run_sweep(&self) -> Result<(), NodeError>`**

Waits until a full GC run that started after this call has swept.

**`struct Disarm<'a>(&'a Sweep);`**

Leaves the GC loop unarmed when dropped.

**`pub(crate) struct PeerSource`**

Where `fetch` learns its peers from.

`impl PeerSource` › **`fn ranked(&self) -> Vec<NodeId>`**

Online effective members other than this node, lowest RTT first (unknown last).

**`pub struct Blobs`**

Handle to the node's blob store. Cheap to clone.

`impl Blobs` › **`pub(crate) fn protocol(&self) -> iroh_blobs::BlobsProtocol`**

The protocol handler to mount (behind the gate) on `iroh_blobs::ALPN`.

`impl Blobs` › **`pub(crate) async fn shutdown(&self)`**

Flushes and closes the store so the directory can be reopened.

`impl Blobs` › **`pub async fn is_pinned(&self, hash: Hash) -> Result<bool, NodeError>`**

Whether the pin tag `meshnode/pin/<hash>` exists.

`impl Blobs` › **`pub async fn pins(&self) -> Result<Vec<(Hash, BlobKind)>, NodeError>`**

Every pin tag as (hash, kind).

`impl Blobs` › **`pub async fn remove(&self, hash: Hash) -> Result<(), NodeError>`**

Drops the pin on `hash` and deletes its data; for a collection also the children no
other pin references. Ok if there is nothing to remove.

iroh-blobs 0.104 has no public delete: blobs are deleted only by its GC, which
deletes everything untagged. So this deletes the pin tag, then lets one GC run
(started after the tag is gone) sweep; anything still tagged survives, including a
collection's children shared with another pin, and data an in-flight fetch holds a
temp tag on. It takes about three `Timings::blob_gc_tick`s. Fails fast if the GC loop
has stopped.

`impl Blobs` › **`pub async fn remove_many(&self, hashes: &[Hash]) -> Result<(), NodeError>`**

[`Blobs::remove`] for several hashes at once: drops every pin first, then lets a
single GC run sweep them all, so it takes about as long as one `remove`.

`impl Blobs` › **`pub async fn add_path(&self, path: &Path) -> Result<Hash, NodeError>`**

A file becomes a blob; a directory becomes a collection of its files (relative
paths with `/` separators), and the collection's hash is returned.

`impl Blobs` › **`pub async fn has(&self, hash: Hash) -> Result<bool, NodeError>`**

Whether the blob is stored completely. For a collection use [`Blobs::has_collection`].

`impl Blobs` › **`pub async fn has_collection(&self, hash: Hash) -> Result<bool, NodeError>`**

Whether the collection rooted at `hash` is stored: the root and every child.

`impl Blobs` › **`pub async fn collection_entries(`**

The (name, hash) entries of the collection rooted at `hash`, or `None` if it is not
stored (or its metadata is missing). Names are `/`-separated and come from peers.

`impl Blobs` › **`pub async fn size(&self, hash: Hash) -> Result<Option<u64>, NodeError>`**

The size of a completely stored blob, or `None` if it is not stored.

`impl Blobs` › **`async fn pinned_format(&self, hash: Hash) -> Result<Option<BlobFormat>, NodeError>`**

The format `hash` is pinned with, if pinned.

`impl Blobs` › **`async fn load_collection(&self, hash: Hash) -> Result<Option<Collection>, NodeError>`**

Loads the collection rooted at `hash` if its root is stored, within the size cap, and
its metadata is present. The caller says it is a collection; nothing is sniffed.

`impl Blobs` › **`pub async fn fetch(&self, hash: Hash) -> Result<(), NodeError>`**

Fetches a plain blob from online members, nearest first, moving on after a failure.
A no-op if it is already here. A call has no deadline of its own; wrap it in a
timeout. For a collection use [`Blobs::fetch_collection`].

`impl Blobs` › **`pub async fn fetch_collection(&self, hash: Hash) -> Result<(), NodeError>`**

Like [`Blobs::fetch`] for a collection: the root and all its children.

`impl Blobs` › **`pub async fn export(&self, hash: Hash, dest: &Path) -> Result<(), NodeError>`**

A blob is written to the file `dest`; a collection (one pinned as such, by `add_path`
or `fetch_collection`) to the directory `dest`. Nothing is written if a name is unsafe.

`impl Blobs` › **`pub async fn add_named_for_test(`**

Test hook: stores a collection with arbitrary entry names, pinned as a collection.

**`fn safe_rel(name: &str) -> Result<PathBuf, NodeError>`**

Collection names come from peers: only plain relative `/`-separated names are written.

**`fn list_files(root: &Path) -> std::io::Result<Vec<(String, PathBuf)>>`**

Every regular file below `root` as (`/`-separated relative name, path), sorted.

## `crates/mesh-core/src/config.rs`

**Module**

Node configuration and timings.

**`pub type CatchUpHook = Arc<dyn Fn() -> Box<dyn Any + Send> + Send + Sync>;`**

Called when the incoming-traffic catch-up starts its rounds (see
[`NodeConfig::on_catch_up`]); the value it returns is held until they end.

**`pub struct DynClock(pub Arc<dyn WallClock>);`**

Wrapper that lets a shared `dyn WallClock` be used as the store's clock type.

`pub struct Timings` › **`pub blob_gc_tick: Duration,`**

How often the blob store's GC loop wakes (it only marks, unless a `Blobs::remove`
armed it). `remove` can take about 3 ticks.

`impl Timings` › **`pub fn fast_for_tests() -> Timings`**

Short intervals for tests; maintenance jobs are set to 1 h so tests trigger them explicitly.

`pub struct NodeConfig` › **`pub extra_protocols: Vec<(Vec<u8>, Arc<dyn DynProtocolHandler>)>,`**

Further protocols (ALPN, handler), served behind the membership gate like `sync/1`.

`pub struct NodeConfig` › **`pub catch_up_on_incoming_after: Option<Duration>,`**

Incoming peer traffic (an accepted `sync/1` connection or message) after at least
this much silence, measured on `wall`, starts a round with every connected peer: a
phone that slept catches up. `None` (the default) turns it off; see
`Node::set_catch_up_on_incoming`.

`pub struct NodeConfig` › **`pub on_catch_up: Option<CatchUpHook>,`**

Called each time the incoming-traffic catch-up starts a round with every connected
peer; the value returned (a host's wake-lock guard) is dropped once each of those
peers completed a round or disconnected, after at most 60 s, or at shutdown.
`None` (the default): nothing is called.

`pub struct NodeConfig` › **`pub product_version: String,`**

The product version this node reports to peers over `meshnode/version` (set by the
host from the product version; empty by default).

`pub struct NodeConfig` › **`pub sync_alpn_override: Option<Vec<u8>>,`**

Test hook: serve and dial this ALPN for sync instead of `meshnode/sync/1`.

`pub struct NodeConfig` › **`pub protocols_override: Option<BTreeMap<String, u32>>,`**

Test hook: the protocol versions reported to peers instead of the ALPN constants'.

## `crates/mesh-core/src/db.rs`

**Module**

Async facade over the blocking `mesh-store`.

Every local write of the public API goes through the write gate ([`StoreHandle::set`]
and the other write methods): it is refused once this node is removed and while a
re-bootstrap runs. [`StoreHandle::call`] only gets a read-only [`StoreReader`], so it
cannot bypass the gate. Node-local entries (`local_*`) write no op and are not gated.

**`pub struct StoreHandle(Arc<CoreStore>, Arc<Refuse>);`**

Cloneable handle; every call runs on the blocking pool so the async runtime is never stalled.

**`struct Refuse`**

Why local writes are refused; shared by every clone of a handle.

`struct Refuse` › **`gate: Arc<RwLock<()>>,`**

Every local write holds a read guard from its refusal check until its store call
has returned; [`StoreHandle::drain_writes`] takes the write side to wait them out.

`impl StoreHandle` › **`pub(crate) fn raw(&self) -> &Arc<CoreStore>`**

Direct access for the node's own tasks (sync, removal, maintenance), which are not
local writes. Do not call blocking methods from async code.

`impl StoreHandle` › **`pub fn inner(&self) -> &Arc<CoreStore>`**

Direct access, bypassing the write gate (tests only).

`impl StoreHandle` › **`pub fn subscribe(&self) -> broadcast::Receiver<Change>`**

Store change events (wake-up signals; see `mesh_store::Change`).

`impl StoreHandle` › **`pub(crate) fn refuse_writes_removed(&self)`**

From now on `set`, `delete` and `set_add` fail with `NodeError::Removed` (spec §3.3
step 6). Shared by every clone of this handle.

`impl StoreHandle` › **`pub(crate) fn refuse_writes_rebootstrapping(&self, on: bool)`**

While `on`, `set`, `delete` and `set_add` fail with `NodeError::Rebootstrapping`
(spec §7: from the export until the re-bootstrap is done, so no own op is written
after the export was taken).

`impl StoreHandle` › **`pub(crate) async fn drain_writes(&self)`**

Waits until every local write that passed its refusal check has finished in the
store. After `refuse_writes_rebootstrapping(true)` and this, no own op can be
written until the refusal is lifted.

`impl StoreHandle` › **`async fn write<T: Send + 'static>(`**

A local write: refused as above, and the store's own refusal after a reset is
reported as `NodeError::Rebootstrapping`.

`impl StoreHandle` › **`pub async fn call<T: Send + 'static>(`**

Runs `f` against a read-only view of the store in one `spawn_blocking` (several
reads at once; writes go through the write methods).

`impl StoreHandle` › **`pub(crate) async fn call_raw<T: Send + 'static>(`**

Runs `f` against the whole store in one `spawn_blocking`, for the node's own tasks
(sync, removal, maintenance); its local writes go through `write` instead.

`impl StoreHandle` › **`pub async fn call_unchecked<T: Send + 'static>(`**

[`StoreHandle::call`] with the whole store, bypassing the write gate (tests only).

`impl StoreHandle` › **`pub async fn set_ordered(`**

Writes `ns/key` with an explicit `order` (compared before the HLC); `None` writes a
tombstone.

`impl StoreHandle` › **`pub async fn purge_namespace(&self, ns: &str) -> Result<Vec<SignedOp>, NodeError>`**

Writes a local tombstone for every live key of `ns` and returns the ops written
(see `mesh_store::Store::purge_namespace`).

`impl StoreHandle` › **`pub async fn local_set(`**

The inner `Err` is a cap breach (nothing written).

`impl StoreHandle` › **`pub async fn local_sweep(&self, now_ms: u64) -> Result<usize, NodeError>`**

Deletes every local entry expired at `now_ms`; returns how many.

`impl StoreHandle` › **`pub async fn local_drop_namespace(&self, ns: &str) -> Result<usize, NodeError>`**

Deletes every local entry of `ns`; returns how many.

`impl StoreHandle` › **`pub async fn local_namespaces(&self) -> Result<Vec<String>, NodeError>`**

The namespaces holding local entries.

**`pub struct StoreReader<'a>(&'a CoreStore);`**

A read-only view of the store, as [`StoreHandle::call`] hands it out. Blocking: it is
only reachable inside `call`'s `spawn_blocking`.

`mod tests` › **`async fn local_writes_bypass_the_write_gate()`**

Local entries are node-local bookkeeping (e.g. replay nonces): they write no op,
so the write gate, which guards own ops, does not refuse them.

## `crates/mesh-core/src/error.rs`

**Module**

The node-level error type (spec §10).

`pub enum NodeError` › **`Incompatible { file: String, detail: String },`**

A state file or the store was written by an incompatible Meshnode version (or is
unreadable as one this build knows).

## `crates/mesh-core/src/events.rs`

**Module**

Events a node publishes to its subscribers (spec §3.2).

`pub enum NodeEvent` › **`RoundComplete(NodeId),`**

A `sync/1` round with this peer completed on this side (spec §6.3).

`pub enum NodeEvent` › **`FirstSyncComplete,`**

The first round since start completed, with any peer. If that peer is a client
(sub-spec 8a), this node has the membership (`_mesh`) but not necessarily any
service data: it does not mean "holds the mesh's data".

`pub enum NodeEvent` › **`RetractionUnrestorable`**

Diagnostics only; over-reports and must not be shown to users as data loss.

## `crates/mesh-core/src/frame.rs`

**Module**

Length-prefixed frames: a `u32` big-endian length followed by `mesh_proto::encode` bytes.

**`pub const SYNC_MAX_FRAME: usize = 1_049_600;`**

Largest frame on `sync/1`: 1 MiB of ops plus 1 KiB of envelope.

**`pub const JOIN_MAX_FRAME: usize = 262_144;`**

Largest frame on `join/1`.

**`const INITIAL_BODY: usize = 64 * 1024;`**

The body buffer starts at most this large and grows only as bytes arrive, so a length
prefix alone never reserves the claimed size.

**`pub async fn read_frame<R: AsyncRead + Unpin, T: DeserializeOwned>(`**

`Ok(None)` on a clean EOF before the first byte of a length prefix.

**`async fn read_body<R: AsyncRead + Unpin>(`**

Reads exactly `len` bytes into `body`, growing it as they arrive. A stream that ends
first is `UnexpectedEof`.

## `crates/mesh-core/src/join.rs`

**Module**

Invites and the `join/1` protocol (spec §5): the inviter's handler and the joiner's flow.

**`const DIAL_TIMEOUT: Duration = Duration::from_secs(10);`**

How long the joiner waits to reach the inviter.

**`const EXCHANGE_TIMEOUT: Duration = Duration::from_secs(10);`**

How long either side waits for the other's message once connected.

**`const MAX_REPLY_PEERS: usize = 64;`**

The most peers a reply may list (`mesh-proto` refuses more on decode).

**`pub(crate) struct JoinInner`**

The inviter's side: the state shared by `Node::invite` and the `join/1` handler.

`pub(…)` › **`serial: tokio::sync::Mutex<()>,`**

Join requests are handled one at a time.

`impl JoinInner` › **`pub fn drop_next_reply(&self)`**

Test hook: the next accepted join is applied but its reply is never sent.

`impl JoinInner` › **`pub async fn invite(&self, role: Role, ttl: Duration) -> Result<InviteTicket, NodeError>`**

Spec §5.2: issues a ticket and records its hash in `invites.json`.

`impl JoinInner` › **`async fn decide(&self, joiner: NodeId, req: &JoinRequest) -> Result<JoinResponse, NodeError>`**

Spec §5.3 steps 3 and 4: the checks in order, then the writes.

`impl JoinInner` › **`fn peers_for(`**

Every effective member except the joiner, with its published address (this node's
own current address for itself).

**`pub(crate) struct JoinHandler(pub Arc<JoinInner>);`**

The ungated `join/1` handler (a joiner is not a member yet).

**`async fn exchange(`**

Sends the request and reads the reply. Nothing has been written locally at this point.

**`pub(crate) async fn join(cfg: NodeConfig, ticket: InviteTicket) -> Result<Node, NodeError>`**

Spec §5.3 steps 1, 2 and 5: nothing but `node.key` is written until the reply's genesis
is verified, so a failed join leaves the directory reusable with the same ticket.

**`pub(crate) async fn publish_own(`**

After the first completed round (spec §5.3 step 6) writes `info/<me>` and `addr/<me>`.
The member record arriving also counts, in case the round finished before this task
subscribed.

## `crates/mesh-core/src/lib.rs`

**Module**

Meshnode node core: configuration, node-local files, errors, the async store handle,
the `sync/1` session, the peer manager and the `Node` that runs them.

**`pub use iroh::endpoint::Connection;`**

Types that appear in the extra-protocol and `NodeHandle::connect` API.

**`pub use mesh_proto::PeerVersion;`**

A member's versions (see [`NodeHandle::members`]).

**`pub use mesh_store::{Change, ChangeKind, StoreError};`**

Store types that appear in this crate's API (store errors and change events).

## `crates/mesh-core/src/local.rs`

**Module**

Node-local files in the data directory: `node.key`, `mesh.json`, `role.json`,
`invites.json`, `rebootstrap.bin` and `expired-edits.bin`.

`node.key` is the raw 32-byte signing seed, readable by its owner only (spec §3.1): on Unix
it is created with mode 0600; on Windows it gets a protected DACL (nothing inherited from
the data directory) whose only ACE grants the current user full access. The permissions
are set on the temp file before the seed is written, and the file is moved into place
atomically.

**`fn durable_rename(from: &Path, to: &Path, replace: bool) -> std::io::Result<()>`**

Renames `from` over `to` (or, without `replace`, only if `to` does not exist: then it
fails with `AlreadyExists`) so that the rename survives a power loss once this returns.

**`fn rename_noreplace(from: &Path, to: &Path) -> std::io::Result<()>`**

Renames `from` to `to`, failing with `AlreadyExists` if `to` exists.

**`fn rename_noreplace(from: &Path, to: &Path) -> std::io::Result<()>`**

Renames `from` to `to`, failing with `AlreadyExists` if `to` exists. Android's SELinux
policy refuses hard links in an app's data directory (EACCES), so this is
`renameat2(RENAME_NOREPLACE)`, as a raw syscall: bionic's wrapper needs API 30.

**`fn temp_path(path: &Path) -> PathBuf`**

The temp file next to `path` that `write_durably` writes first.

**`fn write_durably(`**

Writes `bytes` to a fresh temp file next to `path` (opened with `opts`; on Windows with
`owner_only` its DACL is restricted to the current user before anything is written),
fsyncs it and renames it to `path` durably; the temp file is removed on failure.

**`pub fn grant_read_to_authenticated_users(path: &Path) -> std::io::Result<()>`**

Windows: lets every signed-in user read `path` (Authenticated Users, read only), on top
of what it inherits from its directory. For non-secret status files such as
`start-error.txt` in the service's private data directory.

**`pub fn atomic_write(path: &Path, bytes: &[u8]) -> Result<(), NodeError>`**

Write `bytes` to `path` via a temp file in the same directory, fsync, then a durable
rename over `path` (the directory entry is synced too: on Unix by fsyncing the
directory, on Windows by `MoveFileExW` with `MOVEFILE_WRITE_THROUGH`).

**`pub fn load_or_create_key(dir: &Path) -> Result<SigningKey, NodeError>`**

Load `node.key`, creating a fresh random key if the file does not exist.

**`fn create_private(path: &Path, bytes: &[u8]) -> std::io::Result<()>`**

Creates `path` holding `bytes`, readable by the owner only, atomically (temp file and a
durable rename that never replaces): a crash leaves either no file or the whole one.

**`pub fn read_genesis(dir: &Path) -> Result<Option<MeshGenesis>, NodeError>`**

`Ok(None)` when `mesh.json` does not exist.

**`pub fn remove_genesis(dir: &Path) -> Result<(), NodeError>`**

Deletes `mesh.json` (no error if it is already gone): a join whose node failed to start
leaves the directory reusable with the same ticket.

`struct RoleFile` › **`joined_as: String,`**

`"host"` or `"client"`.

**`pub fn write_own_role(dir: &Path, role: Role) -> Result<(), NodeError>`**

Records the role this node entered the mesh with (`role.json`): the founder a host, a
joiner its ticket's role. Written before `mesh.json`, so a node always knows whether its
store is partial (sub-spec 8a §3), even before its own `members` record has arrived.
A role upgrade (client to host) rewrites it as `host` once its Full rebuild is done.

**`pub fn read_own_role(dir: &Path) -> Result<Option<Role>, NodeError>`**

`Ok(None)` when `role.json` does not exist.

**`pub fn remove_own_role(dir: &Path) -> Result<(), NodeError>`**

Deletes `role.json` (no error if it is already gone).

**`pub struct Invites`**

Issued invites keyed by `blake3(token)`, persisted as `invites.json` after every change.

`impl Invites` › **`pub fn set_redeemed(&mut self, hash: [u8; 32], by: NodeId) -> Result<(), NodeError>`**

Mark the invite redeemed; a no-op if the hash is unknown.

`impl Invites` › **`pub fn prune(&mut self, now_ms: u64) -> Result<(), NodeError>`**

Drop expired entries that were never redeemed.

**`pub struct RebootstrapFile`**

The in-progress re-bootstrap export (spec §7 step 2), persisted before the store is reset.

Beyond spec §7's `{ s, items, expired }` it carries `last_seq` (to check that no own op
slipped in between the export and the reset, and to cover a trailing hole) and `peers`
(so a node resumed after a crash can reach a peer although its emptied store holds no
addresses). Not a stable format: a file from an older build fails to decode.

`pub struct RebootstrapFile` › **`pub s: u64,`**

`synced_self_seq` read before the reset.

`pub struct RebootstrapFile` › **`pub last_seq: u64,`**

The last own seq used before the reset (`next_seq - 1`).

`pub struct RebootstrapFile` › **`pub items: Vec<SyncItem>,`**

`Export::items`, re-applied once the catch-up reached `s`.

`pub struct RebootstrapFile` › **`pub expired: Vec<SignedOp>,`**

`Export::expired`, own edits too old to re-apply.

`pub struct RebootstrapFile` › **`pub peers: Vec<(NodeId, NodeAddrBytes)>,`**

Effective members (but this node) with their last known address.

`pub struct RebootstrapFile` › **`pub full: bool,`**

A role upgrade (sub-spec 8a §3): the store was Partial and is rebuilt as Full. The
rebuild announces `Full`, and on completion the scope flips to Full and `role.json`
says `host`.

**`pub fn write_rebootstrap(dir: &Path, f: &RebootstrapFile) -> Result<(), NodeError>`**

Writes `rebootstrap.bin` atomically (temp file, fsync, rename).

**`pub fn read_rebootstrap(dir: &Path) -> Result<Option<RebootstrapFile>, NodeError>`**

`Ok(None)` when no re-bootstrap is in progress. A file that does not decode is an error:
the export is never recomputed from a half-reset store.

**`pub fn rebootstrap_pending(dir: &Path) -> Result<bool, NodeError>`**

Whether `rebootstrap.bin` exists (a re-bootstrap must resume).

**`pub fn remove_rebootstrap(dir: &Path) -> Result<(), NodeError>`**

Deletes `rebootstrap.bin` (no error if it is already gone).

**`pub fn read_expired_edits(dir: &Path) -> Result<Vec<SignedOp>, NodeError>`**

Own edits left out of a re-bootstrap (spec §7 step 6), oldest run first; empty if none.

**`pub fn append_expired_edits(dir: &Path, ops: &[SignedOp]) -> Result<(), NodeError>`**

Adds `ops` to `expired-edits.bin` (atomically), skipping ops already listed, so a
re-bootstrap repeated after a crash lists each edit once.

## `crates/mesh-core/src/maint.rs`

**Module**

Scheduled maintenance (spec §9): one job runner shared by `Node::maint_now` and the
periodic scheduler.

**`pub enum MaintJob`**

Scheduled maintenance jobs (spec §9). `Node::maint_now` runs one at once.

**`pub(crate) async fn run_job(inner: &Inner, job: MaintJob) -> Result<(), NodeError>`**

Runs one job to completion.

**`fn rebootstrapping(inner: &Inner) -> bool`**

Whether the store is being re-bootstrapped (status, or serving paused before the
status flips at startup).

**`pub(crate) async fn run(inner: std::sync::Arc<Inner>)`**

The periodic scheduler: one timer per job, the first run one full interval after start.
`compact` and `gc` are skipped while the store is being re-bootstrapped. A late timer
(deep sleep) simply fires late, and missed ticks are not replayed.

## `crates/mesh-core/src/membership.rs`

**Module**

The `_mesh` membership schema (spec §4), the acceptor that judges ops by it, and a
point-in-time snapshot of the derived values.

**`pub const MEMBERS: &str = "members";`**

Grow-only set of `node_id[32] ‖ role[1]` (`0` = host, `1` = client).

**`pub const REMOVED: &str = "removed";`**

Grow-only set of `postcard(RemovalRecord)`; exempt from cutoff retraction.

**`pub const CONSUMED: &str = "consumed_invites";`**

Grow-only set of `blake3(token)`.

**`pub fn info_key(id: &NodeId) -> String`**

Register key of a member's `MemberInfo`.

**`pub fn addr_key(id: &NodeId) -> String`**

Register key of a member's endpoint address.

**`pub fn member_bytes(id: &NodeId, role: Role) -> [u8; MEMBER_LEN]`**

The `members` set element for `id` with `role`.

**`pub fn encode_info(info: &MemberInfo) -> Vec<u8>`**

`_mesh` register value of `info/<hex>`: raw postcard, no version byte.

**`pub fn encode_addr(addr: &NodeAddrBytes) -> Vec<u8>`**

`_mesh` register value of `addr/<hex>`: the address bytes as they are.

**`pub fn encode_removal(rec: &RemovalRecord) -> Vec<u8>`**

`_mesh` set `removed` element: raw postcard, no version byte.

**`pub struct MeshAcceptor`**

Judges membership only; the removal cutoff is enforced inside the store.

`impl MeshAcceptor` › **`pub fn role_of(&self, store: &CoreStore, id: &NodeId) -> Result<Option<Role>, StoreError>`**

`id`'s role in `_mesh` as [`MembershipSnapshot::role`] derives it (the founder is
a host; host outranks client), without loading the whole snapshot. `None` if `id`
is not listed (yet). Blocking.

**`pub fn is_removed(store: &CoreStore, id: &NodeId) -> Result<bool, StoreError>`**

Whether the `removed` set holds a removal record of `id` (any cutoff). Blocking; reads
the whole set, so callers use it only on rare paths.

**`pub fn scope_of_role(role: Role) -> Scope`**

The replication scope of a member with `role` (sub-spec 8a §3): a client replicates
only `_mesh`, a host everything.

`pub struct Removal` › **`pub cutoff: u64,`**

Highest `cutoff_seq` over the records naming the node.

`pub struct Removal` › **`pub by: NodeId,`**

Origin of the highest-cutoff record (ties: lowest origin).

**`pub struct MembershipSnapshot`**

Membership as of one read of the store.

**`fn all_members(store: &CoreStore, set: &str) -> Result<Vec<Vec<u8>>, StoreError>`**

All members of `ns/set`, paged.

`impl MembershipSnapshot` › **`pub fn load(store: &CoreStore, genesis: &MeshGenesis) -> Result<Self, StoreError>`**

Blocking; reads the `members` and `removed` sets and each member's `info` / `addr`.

`impl MembershipSnapshot` › **`pub fn members(&self) -> impl Iterator<Item = (&NodeId, &MemberEntry)>`**

Every member (effective or not), in `NodeId` order.

`impl MembershipSnapshot` › **`pub fn removals(&self) -> impl Iterator<Item = (&NodeId, &Removal)>`**

Every node with at least one removal record, with its effective removal.

## `crates/mesh-core/src/node.rs`

**Module**

The public `Node` (spec §3.2): lifecycle, the supervisor that owns every task, and the
read side of membership and peer state.

**`const STOP_TIMEOUT: Duration = Duration::from_secs(3);`**

How long `shutdown` waits for each group of tasks before aborting them.

**`const RELEASE_TIMEOUT: Duration = Duration::from_secs(5);`**

How long `shutdown` waits for in-flight blocking store calls to release the store file.

`pub enum NodeStatus` › **`RefusedAsRemoved`**

Peers closed with `REMOVED`; the record itself has not arrived.

`pub struct MemberStatus` › **`pub online: bool,`**

A session runs with this member (always true for this node itself).

`pub struct MemberStatus` › **`pub last_seen_ms: Option<u64>,`**

Wall time (ms) of the last message received from this member.

`pub struct MemberStatus` › **`pub lag: u64,`**

Ops this node holds that the member may lack.

`pub struct MemberStatus` › **`pub version: Option<PeerVersion>,`**

The member's versions, once a `meshnode/version` probe succeeded (this node's own
for itself); the last known one while the member is offline.

`pub struct MemberStatus` › **`pub incompatible: bool,`**

`version` cannot sync with this node's (another `sync` protocol or store schema):
the member shows as "incompatible version" rather than just offline.

**`pub struct WakeOutcome`**

What [`Node::wake`] saw.

`pub struct WakeOutcome` › **`pub peers: usize,`**

Peers connected when `wake` was called.

`pub struct WakeOutcome` › **`pub rounds_completed: usize,`**

Of those, the ones that completed a round before `wake` returned.

`pub struct WakeOutcome` › **`pub timed_out: bool,`**

`limit` passed (or the node shut down) with some of them neither done nor
disconnected.

**`const INFO_VISIBLE_TIMEOUT: Duration = Duration::from_secs(5);`**

How long `set_info`/`set_tags_of` wait for the membership snapshot to show their write.

**`pub struct Node`**

A running mesh node. Call [`Node::shutdown`] to stop it; dropping it only cancels its
tasks.

`pub(…)` › **`version: Arc<PeerVersion>,`**

This node's own versions (what the version probe serves).

`pub(…)` › **`first_sync: Arc<watch::Sender<bool>>,`**

Sticky: true once any round has completed since start.

`pub(…)` › **`pub(crate) serve_paused: Arc<AtomicBool>,`**

Re-bootstrap pauses serving; whoever clears it must wake every session.

`pub(…)` › **`pub(crate) rebootstrap: tokio::sync::Mutex<()>,`**

Held for a whole re-bootstrap run: one at a time.

`pub(…)` › **`pub(crate) pulls: Arc<crate::sync::FullPulls>,`**

Completed pulls from Full peers, per re-bootstrap epoch.

`pub(…)` › **`pub(crate) crash_after_reset: AtomicBool,`**

Test hook: the next re-bootstrap stops the node right after its step 3.

`pub(…)` › **`pub(crate) hold_before_reset: watch::Sender<bool>,`**

Test hook: while true, a re-bootstrap waits in its step 3, after the status became
`Rebootstrapping` and before the store is reset.

`pub(…)` › **`pub(crate) force_lagged: Arc<Notify>,`**

Makes the reactor run a full rescan (a test hook, and the end of a re-bootstrap).

`pub(…)` › **`network_changes: AtomicU64,`**

Test hook: iroh `Endpoint::network_change` calls completed.

**`pub struct NodeHandle`**

A non-owning, cloneable handle to a running [`Node`], for services that must neither
keep the node running nor stop it: dropping a handle never cancels anything. A handle
that outlives [`Node::shutdown`] keeps the store file open until it is dropped.

`impl NodeHandle` › **`pub fn scope(&self) -> Scope`**

The namespaces this node replicates (see [`Node::scope`]).

`impl NodeHandle` › **`pub fn data_dir(&self) -> &std::path::Path`**

The node's data directory.

`impl NodeHandle` › **`pub async fn connect(`**

Dials an effective member on `alpn` with the node's endpoint and the addresses the
peer manager knows (published record, hints, discovery). The peer's gate decides
whether it serves the protocol.

`impl NodeHandle` › **`pub async fn connect_within(`**

[`NodeHandle::connect`] with its own dial timeout instead of the default 30 s.

`impl NodeHandle` › **`pub fn now_ms(&self) -> u64`**

The node's wall clock, in ms since the Unix epoch.

`impl NodeHandle` › **`pub fn subscribe(&self) -> broadcast::Receiver<NodeEvent>`**

The node's events (see [`Node::subscribe`]); `MembersChanged` follows every change
to the membership snapshot that [`NodeHandle::members`] reads.

`impl NodeHandle` › **`pub fn cancelled(&self) -> impl Future<Output = ()> + Send + 'static`**

Resolves once the node is cancelled: shut down, or its owning `Node` dropped.

**`struct AbortOnDrop<T>(tokio::task::JoinHandle<T>);`**

Aborts the task when dropped.

**`fn check_extra_protocols(cfg: &NodeConfig) -> Result<(), NodeError>`**

Extra protocols must not replace a built-in one or each other (iroh's `Router` keeps
only the last handler per ALPN).

**`pub(crate) async fn supervise<F, Fut>(`**

Runs the task built by `make` and restarts it with backoff if it panics (spec §10).
Returns when the task returns normally or is cancelled.

**`pub(crate) async fn publish_addr(`**

Writes `addr/<me>` if the encoded value differs from the stored one.

**`async fn first_sync(`**

Emits `FirstSyncComplete` the first time any round completes (nothing is persisted).
It also ends a joiner's provisional targets and triggers the rescan that drops those
the now complete membership does not list.

**`pub(crate) fn own_scope(listed: Option<Role>, joined_as: Option<Role>) -> Scope`**

The scope of this node's store (sub-spec 8a §3), from its role in `_mesh` (`listed`)
and the role it entered the mesh with (`joined_as`, from `role.json`).

A client is Partial. So is a node that joined as a client and is now listed as a host
(re-invited as host): its store still lacks every other namespace and its vector has
moved past those ops, so as Full it would serve markers over ops it never held and a
peer would take them as seen. It stays Partial until a re-bootstrap as Full (role
upgrade) rebuilds the store. A node listed nowhere yet (a joiner before its first
sync) goes by `joined_as`; with neither, it is a host (the pre-8a default).

**`pub(crate) async fn start(`**

Starts a node on an established membership: opens the store, binds the endpoint, mounts
the gated `sync/1` handler, publishes the address, runs the first rescan and spawns
the reactor, the address watcher and the peer tasks.

`impl Node` › **`pub async fn create_mesh(cfg: NodeConfig) -> Result<Node, NodeError>`**

Founds a new mesh in an empty data directory (spec §5.3 "Founder").

`impl Node` › **`pub async fn join(cfg: NodeConfig, ticket: InviteTicket) -> Result<Node, NodeError>`**

Joins the mesh a ticket belongs to (spec §5.3).

`impl Node` › **`pub async fn invite(&self, role: Role, ttl: Duration) -> Result<InviteTicket, NodeError>`**

Issues a single-use invite ticket valid for `ttl` (spec §5.2).

`impl Node` › **`pub(crate) fn add_join_peers(&self, ids: &[NodeId])`**

After a join: dials the inviter and the peers its reply listed, admitting them before
the membership lists them, until the first sync completes (spec §5.3 step 5).

`impl Node` › **`pub(crate) fn spawn_publish_own(&self)`**

After a join: writes `info/<self>` and `addr/<self>` once the first round completed.

`impl Node` › **`pub async fn open(cfg: NodeConfig) -> Result<Node, NodeError>`**

Opens an existing data directory.

`impl Node` › **`pub async fn declare_fresh(&self) -> Result<(), NodeError>`**

The owner declares this node up to date (sub-spec 8a ruling R6): records a full sync
now, for the staleness clock only (`synced_self_seq` is not advanced: nothing proves
that a peer holds this node's own ops). For a host that stayed stale (off for more
than 80 days with no other host), which would otherwise skip tombstone GC for ever.

The risk is the owner's: this node becomes a Fresh source again, so deletions that
other hosts already cleaned up (tombstone GC) may come back through it.

Refused with [`NodeError::Rebootstrapping`] while a re-bootstrap runs or a session
has decided on one (serving paused; its rebuilt store is fresh anyway), with
[`NodeError::Removed`] once removed, and with [`NodeError::NeverSynced`] for a store
that never completed a full sync (it holds nothing a stale host could safely rebuild
from). The final check and the refresh run under the same lock as a session's reset
decision ([`crate::sync::FullPulls`]), so a reset decided meanwhile is never undone.

`impl Node` › **`pub fn first_sync_complete(&self) -> bool`**

Whether a sync round has completed since this node started (sticky; no race with
`subscribe`). A round with a client counts: see [`NodeEvent::FirstSyncComplete`]
for what this does not promise.

`impl Node` › **`pub async fn clock_floor_ahead_ms(&self) -> Option<u64>`**

By how many ms the store's HLC floor is ahead of the wall clock beyond the allowed
skew, read live (the state behind `NodeEvent::ClockFloorAhead`, which is emitted
once at open and so is easily missed).

`impl Node` › **`pub async fn wait_first_sync(&self, limit: Duration) -> bool`**

Waits until [`Node::first_sync_complete`] holds; false if `limit` passes first.

`impl Node` › **`pub fn blobs(&self) -> &Blobs`**

The blob store (spec §8).

`impl Node` › **`pub fn scope(&self) -> Scope`**

The namespaces this node replicates (sub-spec 8a §3): `Scope::client()` (only
`_mesh`) for a client-role member, `Full` otherwise. Set from the node's own role
when its store is opened, before any local write or sync.

`impl Node` › **`pub fn members(&self) -> Vec<MemberStatus>`**

Every member of the mesh, with this node's view of its link.

`impl Node` › **`pub fn handle(&self) -> NodeHandle`**

A cloneable, non-owning view of this node. Dropping it never cancels anything.

`impl Node` › **`pub fn store(&self) -> &StoreHandle`**

Reads and local writes; local writes fail with `Removed` once this node is removed.

`impl Node` › **`pub fn sync_now(&self)`**

Starts a round with every connected peer (Android alarm hook).

`impl Node` › **`pub fn network_change(&self)`**

The network changed (Android hook): tell iroh and redial every peer now.

`impl Node` › **`pub fn set_catch_up_on_incoming(&self, after: Option<Duration>)`**

Turns the incoming-traffic catch-up on (`Some(silence)`) or off at runtime (see
[`NodeConfig::catch_up_on_incoming_after`]).

`impl Node` › **`pub async fn wake(&self, limit: Duration) -> WakeOutcome`**

Catches up after a sleep (Android): [`Node::network_change`], then
[`Node::sync_now`], then waits until every peer connected at the call has completed
a round or disconnected, for at most `limit`. A round already in progress at the
call counts once it completes; a peer that disconnects counts as done (not as a
round). `timed_out` is also true when the node is shut down with peers pending.

`impl Node` › **`pub async fn remove(&self, id: NodeId) -> Result<(), NodeError>`**

Removes member `id` (spec §4). Takes effect on each node once it receives the
record; the resulting `_mesh` change drives the rescan that applies it here.

`impl Node` › **`pub async fn set_info(`**

Changes this node's own name and/or tags in `info/<self>`.

`impl Node` › **`pub async fn set_tags_of(&self, id: NodeId, tags: Vec<String>) -> Result<(), NodeError>`**

Replaces the tags of member `id` (any member may change tags).

`impl Node` › **`async fn write_info_and_wait(&self, id: NodeId, info: MemberInfo) -> Result<(), NodeError>`**

Writes `info/<id>` and waits (bounded by [`INFO_VISIBLE_TIMEOUT`]) until the membership
snapshot shows it, so `members()` reads its own write. A timeout or shutdown is not an
error: the store write already succeeded.

`impl Node` › **`pub async fn shutdown(self)`**

Stops every task, closes every connection and the endpoint, and releases the store
file, so the data directory can be opened again once this returns.

`impl NodeHandle` › **`pub fn rounds_with_for_test(&self, peer: NodeId) -> u64`**

Rounds this node completed with `peer` so far (0 without a slot for it).

`impl Node` › **`pub async fn start_member_for_test(`**

Starts a member without `join` (the founder adds its `members` record itself).

`impl Node` › **`pub fn endpoint_addr_for_test(&self) -> EndpointAddr`**

This node's current iroh address.

`impl Node` › **`pub fn drop_next_join_reply(&self)`**

The next join this node accepts is applied, but its reply is never sent.

`impl Node` › **`pub fn partition(&self, ids: &[NodeId])`**

Closes connections to, and refuses dials and accepts from, `ids`.

`impl Node` › **`pub fn network_changes_for_test(&self) -> u64`**

iroh `Endpoint::network_change` calls completed through [`Node::network_change`].

`impl Node` › **`pub async fn maint_now(&self, job: crate::maint::MaintJob) -> Result<(), NodeError>`**

Runs one maintenance job now.

`impl Node` › **`pub fn force_lagged(&self)`**

Makes the reactor behave as if its change subscription lagged (a full rescan with
the applied-cutoff cache cleared).

`impl Node` › **`pub fn lose_events(&self, on: bool)`**

While `on`, the reactor discards the store change events as if they were lost
(only `force_lagged` or a later event brings the rescan).

`impl Node` › **`pub async fn deliver_from(&self, other: &Node) -> Result<(), NodeError>`**

Hand-delivers to this node every op `other` holds that it lacks, as one sync round
would, without any connection. The reactor then reacts as usual.

`impl Node` › **`pub fn add_hint(&self, id: NodeId, addr: NodeAddrBytes)`**

An extra dial address for a peer, as a join reply would give.

`impl Node` › **`pub fn send_raw_sync_frame(&self, peer: NodeId, bytes: Vec<u8>) -> bool`**

Writes `bytes` as they are (a whole frame, length prefix included) on the session
with `peer`, between two of its frames. False if no session runs with `peer`.

`impl Node` › **`pub fn last_peer_close_code(&self, peer: NodeId) -> Option<u64>`**

The application close code `peer` gave when the last session with it ended
(`None` if it ended otherwise, or none has ended yet).

`impl Node` › **`pub fn crash_after_reset(&self)`**

Arms a one-shot crash: the next re-bootstrap stops this node (cancels every task)
right after its step 3, leaving `rebootstrap.bin` and the reset store behind.

`impl Node` › **`pub fn hold_rebootstrap_before_reset(&self, on: bool)`**

While `on`, a re-bootstrap waits in its step 3: the status is already
`Rebootstrapping`, the store not yet reset.

`impl Node` › **`pub fn is_stopped(&self) -> bool`**

Whether this node's tasks were stopped (by `shutdown`, a drop or a test crash).

`impl Node` › **`pub fn connection_count(&self) -> usize`**

Open `sync/1` connections this node holds.

## `crates/mesh-core/src/peers/mod.rs`

**Module**

`PeerManager` (spec §6.1): one task per target peer that keeps **one** `sync/1`
connection to it and runs the session on it.

Each slot task dials with backoff (`backoff_min` doubling to `backoff_max`, reset after a
session that completed a round and by `reset_backoff_all`), takes incoming connections
handed over by the gated `SyncHandler`, and keeps at most one of them: when two
connections exist between a pair, the one dialled by the lower `NodeId` survives and the
other is closed with `SHUTDOWN`. Both sides apply the same rule, so they agree. The
exception is a connection arriving more than `DUPLICATE_GRACE` after the current one
started: the peer has lost the current one (a restart or a crash), so the newer wins.

Slot state the rest of the node touches (address, hint, handed-over connections,
requests) lives behind a mutex in the [`Slot`]; the task is woken through `kick`, a
`Notify` whose stored permit means no request is lost while the task is busy.

**`pub(crate) const DIAL_TIMEOUT: Duration = Duration::from_secs(30);`**

Upper bound on one dial attempt.

**`const DUPLICATE_GRACE: Duration = Duration::from_secs(2);`**

Two connections between a pair that start less than this apart are a simultaneous
dial, settled by the lower-`NodeId` rule. A connection arriving later means the peer
lost the current one (a restart or a crash), so the newer one wins (spec §6.1).

**`const JOIN_TIMEOUT: Duration = Duration::from_secs(3);`**

How long `join` waits for the slot tasks before aborting them.

**`pub(crate) struct SignOut`**

Sign-out in progress (spec §4): this node wrote its own removal record, so it keeps its
sessions until a peer proves it holds the record, by closing with `REMOVED` or by a
`Hello` whose version vector covers `seq`. The reactor then stops the node.

`pub(…)` › **`seq: AtomicU64,`**

This node's highest seq when the sign-out was noticed; 0 = not signing out.

`impl SignOut` › **`pub fn peer_hello(&self, me: &NodeId, vv: &VersionVector)`**

A peer's `Hello` advertised `vv`.

`impl SignOut` › **`pub fn peer_refused(&self)`**

A peer closed with `REMOVED`.

**`pub(crate) type RoundMark = (NodeId, Arc<PeerMetrics>, u64);`**

A peer and its completed-round count when a catch-up started.

**`const CATCH_UP_LIMIT: Duration = Duration::from_secs(60);`**

The longest a catch-up's host hook guard is held (spec §5.3: Balanced holds the
catch-up wake lock for at most 60 s).

**`pub(crate) struct CatchUp`**

The incoming-traffic catch-up (Android): peer traffic after at least `after` of
silence on the wall clock starts a round with every connected peer. The wall clock,
not the monotonic one, because monotonic time stops while a phone sleeps.

`pub(…)` › **`after_ms: AtomicU64,`**

The silence in ms; `OFF` = turned off.

`pub(…)` › **`last_ms: AtomicU64,`**

Wall time of the latest incoming connection or `sync/1` message.

`impl CatchUp` › **`const MIN_AFTER: Duration = Duration::from_secs(1);`**

The shortest silence honoured: a shorter one (even zero) is raised to this, so
steady traffic cannot start a round on every message.

`impl CatchUp` › **`pub fn set(&self, after: Option<Duration>)`**

`Some(silence)` turns it on (clamped to at least [`CatchUp::MIN_AFTER`]), `None` off.

`impl CatchUp` › **`fn traffic(&self) -> bool`**

Records incoming traffic now; true if it ends a silence long enough for a catch-up.
Only the first event after the silence sees the old time, so a burst (or traffic
from several peers at once) yields a single catch-up.

**`pub(crate) struct IncomingHook`**

What a session calls for every `sync/1` message it reads (see [`CatchUp`]). Holds the
manager weakly: sessions live inside it.

**`pub(crate) struct PeerEnv`**

What every session of this node shares.

`pub(…)` › **`pub status: Arc<watch::Sender<NodeStatus>>,`**

Peers that close with `REMOVED` are recorded here (spec §4).

`pub(…)` › **`pub stale: mpsc::Sender<NodeId>,`**

A session found the store stale (spec §7); the re-bootstrap hook.

`pub(…)` › **`pub on_catch_up: Option<CatchUpHook>,`**

The host's hook for the catch-up's duration (see [`crate::NodeConfig::on_catch_up`]).

`pub(…)` › **`pub pulls: Arc<crate::sync::FullPulls>,`**

Completed pulls from Full peers (re-bootstrap completion, ruling I2).

`pub(…)` › **`pub sync_alpn: Vec<u8>,`**

The ALPN sync sessions are dialled on (`ALPN_SYNC` but for a test override).

`pub(…)` › **`pub version: Arc<PeerVersion>,`**

This node's own version, what a peer's is compared with.

`struct Shared` › **`provisional: Provisional,`**

A joiner's provisional targets (see [`Provisional`]); `set_targets` keeps them.

`struct PmState` › **`blocked: HashSet<NodeId>,`**

Test partitions: no dials, accepts or sessions with these peers.

`struct PmState` › **`stopped: bool,`**

This node was removed: no targets any more (spec §3.3 step 6).

`struct PmState` › **`conns: Vec<Connection>,`**

Every connection handed to a slot, pruned once closed (`connection_count`).

`struct Slot` › **`wake: Arc<Notify>,`**

The session's store-change wake-up; persists across sessions.

`struct SlotState` › **`addr: Option<NodeAddrBytes>,`**

From `_mesh/addr/<hex>`.

`struct SlotState` › **`hint: Option<NodeAddrBytes>,`**

From a join reply or a caller.

`struct SlotState` › **`incoming: Vec<Connection>,`**

Incoming connections not yet looked at by the task.

`struct SlotState` › **`live: Option<Connection>,`**

The connection the session runs on.

`struct SlotState` › **`peer_close: Option<u64>,`**

The application close code the peer gave when the last session ended, if any.

`struct SlotState` › **`version: Option<PeerVersion>,`**

The peer's version from its latest successful `meshnode/version` probe.

`struct SlotState` › **`incompatible: bool,`**

That version cannot sync with this node's.

**`fn dial_target(`**

The address to dial `peer` at, built from the known address records. Without any, the
target is still dialled when the endpoint can resolve it (`resolvable`: discovery, or a
live connection whose path the endpoint knows).

`impl PmState` › **`fn track(&mut self, conn: Connection)`**

Remembers `conn` and forgets connections that have closed since.

`impl PeerManager` › **`pub(crate) fn provisional(&self) -> Provisional`**

The provisional set this manager keeps targets for; the `sync/1` gate admits it too.

`impl PeerManager` › **`pub fn add_provisional(&self, ids: &[NodeId])`**

A joiner's inviter and listed peers (spec §5.3 step 5): dialled, and kept as targets
and admitted by the gate although the snapshot does not list them, until
[`PeerManager::end_provisional`]. A no-op once that was called.

`impl PeerManager` › **`pub fn end_provisional(&self)`**

The first sync completed: provisional targets are no longer kept; the next
`set_targets` (the caller triggers a rescan) drops those that are not members.

`impl PeerManager` › **`pub fn set_targets(&self, targets: Vec<(NodeId, Option<NodeAddrBytes>)>)`**

Replaces the target set: new peers get a task, dropped peers' tasks stop (closing
with `SHUTDOWN`), and a changed address resets that peer's backoff. Provisional
targets (see [`PeerManager::add_provisional`]) are kept.

`impl PeerManager` › **`pub fn add_targets(&self, ids: &[NodeId])`**

Adds targets without dropping or changing any (the remembered peers of a resumed
re-bootstrap, spec §7); their addresses come from hints.

`impl PeerManager` › **`pub fn add_hint(&self, id: NodeId, addr: NodeAddrBytes)`**

An extra address for `id` (a join reply's peer list); dials it now.

`impl PeerManager` › **`pub(crate) async fn connect_within(`**

Dials `id` on `alpn` with the address knowledge the slots use, within `limit`.
The connection is the caller's; it does not touch the `sync/1` slot.
A peer with a live session is dialled even without an address record: the endpoint
already has a path to it (a joiner that dialled in is online before its
`_mesh/addr` record has replicated here).

`impl PeerManager` › **`pub fn close(&self, id: NodeId, code: VarInt)`**

Closes the current connection to `id` with `code`; the task reconnects with
backoff if `id` stays a target.

`impl PeerManager` › **`pub(crate) fn round_marks(&self) -> Vec<RoundMark>`**

Every connected peer with its completed-round count now: what
[`PeerManager::wait_rounds`] waits on.

`impl PeerManager` › **`pub(crate) async fn wait_rounds(`**

Waits until every peer in `pending` has completed a round past its mark or
disconnected, until `deadline` or shutdown. `rx` was subscribed before the marks
were taken (the round counters decide; events only wake the loop, so a lag loses
nothing). Returns the rounds completed and the peers still pending. Holds the
manager weakly: a node that goes away ends the wait.

`impl PeerManager` › **`async fn wait_rounds_weak(`**

[`PeerManager::wait_rounds`]. `accepted` is a connection just taken from a peer in
`pending` whose session may not run yet: while that connection is open (and the
peer's slot is still the marked one), the peer counts as connected.

`impl PeerManager` › **`fn catch_up(&self, accepted: Option<(NodeId, Connection)>)`**

The incoming-traffic catch-up: a round with every connected peer. With a host hook
its guard is held, on a task, until those rounds end (see
[`crate::NodeConfig::on_catch_up`]). `accepted` is the incoming connection that
triggered it, if any. Its peer may have no session yet (it redialled after the old
link died), so it is marked as well and waited on until its first round, or until
that connection closed with no session left.

`impl PeerManager` › **`pub fn set_catch_up(&self, after: Option<Duration>)`**

Turns the incoming-traffic catch-up on (`Some(silence)`) or off.

`impl PeerManager` › **`fn incoming_hook(sh: &Arc<Shared>) -> IncomingHook`**

The hook a session reports its incoming messages to.

`impl PeerManager` › **`pub fn connected_ids(&self) -> Vec<NodeId>`**

The peers a session runs with now.

`impl PeerManager` › **`pub fn wake_all(&self)`**

Wakes every session's live push (a store change).

`impl PeerManager` › **`pub fn target_ids(&self) -> Vec<NodeId>`**

The peers that currently have a task.

`impl PeerManager` › **`pub fn link(&self, id: &NodeId) -> Option<Option<u64>>`**

Whether a session runs with `id`, and its RTT in ms if iroh knows one.

`impl PeerManager` › **`pub fn version(&self, id: &NodeId) -> (Option<PeerVersion>, bool)`**

The peer's last known version, and whether it is incompatible with this node's.

`impl PeerManager` › **`pub(crate) fn accept(&self, conn: Connection)`**

An incoming `sync/1` connection that passed the gate.

`impl PeerManager` › **`pub fn stop(&self)`**

Stops every task and refuses new peers for good (this node was removed).

`impl PeerManager` › **`pub(crate) async fn join(&self)`**

Waits for every slot task after the node's token was cancelled; aborts stragglers.

`impl PeerManager` › **`pub fn send_raw(&self, id: &NodeId, bytes: Vec<u8>) -> bool`**

Hands raw bytes to the session with `id` to write as they are; false without one.

`impl PeerManager` › **`pub fn peer_close_code(&self, id: &NodeId) -> Option<u64>`**

The application close code `id` gave when the last session with it ended.

`impl PeerManager` › **`pub fn connection_count(&self) -> usize`**

Open connections held by this node's slots (live or not yet resolved).

**`pub(crate) struct SyncHandler(pub PeerManager);`**

The `sync/1` protocol handler, mounted behind the [`crate::transport::Gate`].

## `crates/mesh-core/src/peers/slot.rs`

**Module**

The per-peer slot task: dial with backoff, take handed-over connections, keep one
connection by the duplicate rule (spec §6.1) and run the `sync/1` session on it. The
peer's version is probed (`meshnode/version`) once per session and whenever a dial fails
because the peer does not offer this node's sync ALPN (8b spec §5.4).

**`struct Live`**

A running session and the connection it runs on.

`struct Live` › **`by: NodeId,`**

Who dialled `conn`.

`struct Live` › **`since: Instant,`**

When the session on `conn` started.

**`struct DialFailed`**

Why a dial failed: the error, and whether the peer refused the sync ALPN (it does not
speak this node's sync protocol version).

`struct SlotTask` › **`probing: Option<BoxFut<Result<PeerVersion, String>>>,`**

A `meshnode/version` probe in flight.

`impl SlotTask` › **`fn control(&mut self)`**

Applies requests from the rest of the node.

`impl SlotTask` › **`fn dial_addr(&self, resolvable: bool) -> Option<EndpointAddr>`**

`resolvable`: dial by bare id when no address record is known.

`impl SlotTask` › **`fn start_probe(&mut self)`**

Starts a `meshnode/version` probe unless one is in flight (or the peer is
partitioned, or has no address).

`impl SlotTask` › **`fn offer(&mut self, conn: Connection, by: NodeId)`**

A new connection dialled by `by`: run the session on it unless the current one
wins the duplicate rule (spec §6.1).

`impl SlotTask` › **`fn note_refused(&self)`**

Records that this peer closed with `REMOVED`; the node keeps running (spec §4).

`impl SlotTask` › **`fn finish(&self, l: Live)`**

Bookkeeping when the session on `l` is over.

## `crates/mesh-core/src/reactor.rs`

**Module**

The change reactor (spec §3.3): store `Change` events are only wake-up signals. Every
event wakes every session's live push; a `_mesh` event or a `Lagged` error runs a full
membership rescan, so a lost event costs nothing.

**`pub(crate) struct ReactorCtx`**

Everything a rescan reads or updates; cloned into each reactor run.

`pub(…)` › **`pub force_lagged: Arc<Notify>,`**

Test hook: behave as if the change subscription lagged.

`pub(…)` › **`pub lose_events: Arc<AtomicBool>,`**

Test hook: discard change events (see `Node::lose_events`).

`pub(…)` › **`pub rebootstrapping: Arc<AtomicBool>,`**

Set while a re-bootstrap runs (the node's `serve_paused`); see [`Reactor::rescan`].

`pub(…)` › **`rx: Receiver<Change>,`**

Subscribed at construction, so a rescan run before `run` misses no event.

`pub(…)` › **`scanned: bool,`**

Whether a rescan already ran since `rx` was subscribed.

`pub(…)` › **`applied: HashMap<NodeId, u64>,`**

Cutoffs already passed to `on_removal`; cleared on `Lagged` and on restart.

`pub(…)` › **`no_host: bool,`**

Whether `NoEffectiveHost` was emitted for the current state.

`impl Reactor` › **`pub async fn run(mut self, cancel: CancellationToken)`**

Rescans once unless that already happened since the subscription (a restart after
a panic gets a fresh reactor), then reacts to events until cancelled.

`impl Reactor` › **`pub async fn rescan(&mut self, lagged: bool) -> Result<(), NodeError>`**

One full membership rescan (spec §3.3 steps 1–7).

While a re-bootstrap runs, the store is emptied and refilled by the catch-up, so a
snapshot read from it may lack members it held before. Then, unless the snapshot
holds a removal record of this node, only steps 1–3 run followed by
[`Reactor::hold`]: membership only grows, only peers with a removal record are
closed, and the re-bootstrap ends with a full rescan.

`impl Reactor` › **`fn hold(&self, snap: &Arc<MembershipSnapshot>)`**

The rescan's end while a re-bootstrap runs (see [`Reactor::rescan`]): peers with a
removal record are closed (presence is reliable, absence is not); the snapshot and
the targets are replaced only if membership grows, and no target is dropped.

`impl Reactor` › **`fn publish(&self, snap: &Arc<MembershipSnapshot>)`**

Replaces the membership snapshot; `MembersChanged` if it differs.

**`fn targets_of(snap: &MembershipSnapshot, me: NodeId) -> Vec<(NodeId, Option<NodeAddrBytes>)>`**

Every effective member but `me`, with its address.

## `crates/mesh-core/src/rebootstrap.rs`

**Module**

The stale-node re-bootstrap (spec §7; handoff Must 1 and 2, R10, R18, R19, R20).

A store whose last full sync is older than 80 days may hold keys whose tombstones the
other replicas already garbage-collected, so it must neither serve nor keep its data.
It exports its unsynced own ops (to `rebootstrap.bin`, before anything is deleted),
empties itself, pulls everything back from its peers, then re-applies the export.

Detection: when the node opens with `rebootstrap.bin` (an interrupted run resumes), and
when a session ends with `SessionEnd::Stale`, which it does only when this store is
stale and a **Fresh Full** peer announced itself (sub-spec 8a ruling C1c). A stale
store is never reset otherwise, and staleness never blocks syncing: a stale node syncs
with stale, Empty and Partial peers as usual. A round with a Fresh peer (host or
client) refreshes the last full sync; one with a Stale or Empty peer refreshes nothing,
and a never-synced (Empty) store inherits a Stale peer's staleness. So a mesh where
every node is stale stays stale but fully working (no owner action is needed): all its
nodes keep syncing, and they re-bootstrap once a Fresh Full peer appears. Serving is
paused (`serve_paused`) from the reset decision until step 7; sessions still receive
and apply. The run completes only after a completed pull from a Full peer since the
reset (ruling I2), besides getting its own ops and `members` record back.

Role upgrade (sub-spec 8a §3): a client whose effective role becomes host (re-invited
as host) re-bootstraps through the same steps as Full, once a session met a Fresh Full
peer (ruling R8, like C1): its Partial store is reset and caught up in full, and only
then does its scope flip to Full and `role.json` say `host` (see [`run_rebootstrap`]).

**`const CHECK_EVERY: Duration = Duration::from_secs(1);`**

How often step 4 re-checks `vv[self]` besides each `RoundComplete` (events are lossy).

**`pub(crate) async fn driver(`**

Runs the re-bootstrap at start (if `due`: an interrupted run) and whenever a session
reports a stale store, or a due role upgrade, next to a fresh Full peer. When a
membership change makes a role upgrade due, it only starts rounds with every peer, so
that a Fresh Full peer's `Hello` (the reset trigger) comes soon. A failed run is
retried after `backoff_max` (also one that failed after an upgrade flipped the scope:
the retry resumes from `rebootstrap.bin`).

**`fn upgrade_due(inner: &Inner) -> bool`**

Whether this node must re-bootstrap as Full (sub-spec 8a §3 role upgrade): it is an
effective host in `_mesh` (re-invited as host; host outranks client) but its store is
still Partial, so it holds only `_mesh` and its vector moved past everything else.

**`pub(crate) async fn run_rebootstrap(inner: &Inner, fresh_peer: bool) -> Result<(), NodeError>`**

Spec §7 steps 1–7. Does nothing (and lets sessions serve again) if no re-bootstrap is
pending, no role upgrade is due ([`upgrade_due`]) and the store is not stale, or is
stale but `fresh_peer` is false (no Full, non-stale peer was just met to restore from;
ruling C1). Returns early, leaving `rebootstrap.bin` for the next start, when the node
is shut down meanwhile.

A role upgrade, like a stale reset, starts only right after a session met a Fresh Full
peer (`fresh_peer`, ruling R8): with no source to rebuild from, the node stays a
working Partial client (it syncs, and writes `_mesh`) instead of an empty, paused
store. Its rebuild announces `Full` from the reset on
([`crate::sync::FullPulls::set_rebuild_full`]), takes data only from Fresh Full peers
(and `_mesh` from clients) like any rebuild, and only once done flips the store's scope
to Full and rewrites `role.json` as `host`. A Partial node's re-bootstrap for any other
reason stays Partial (a scoped catch-up).

**`async fn reapply(`**

Step 5: the export's ops and `Covered` markers in export order (a marker may follow
ops), then a marker up to the last own seq used (a trailing expired or compacted op
leaves a hole the export has no marker for, and local writes need
`vv[self] == next_seq - 1`). A self marker drops every pending own op below it, so one is
applied only once `vv[self]` covers every exported op before it; otherwise this stops
and returns false (re-applying again later is harmless).

**`async fn pause(inner: &Inner)`**

Stops serving, refuses local writes until the re-bootstrap is done, and waits for the
local writes already admitted to finish.

**`enum Wait`**

How step 4 ended.

`enum Wait` › **`Stopped,`**

The node is shutting down.

`enum Wait` › **`Removed,`**

This node's removal arrived.

**`fn resume_serving(inner: &Inner)`**

Lets sessions serve again and wakes every one of them.

**`async fn wait_for_self_seq(inner: &Inner, s: u64, epoch: u64) -> Result<Wait, NodeError>`**

Waits until `vv[self] >= s`, this node's `members` record is back and a Full peer has
answered a `Hello` sent in `epoch` with everything it holds (ruling I2: own ops back
from a client alone leave every other namespace missing), checking after each
completed round, each status change and every [`CHECK_EVERY`]; gives up if the node
stops or is removed meanwhile.

**`async fn blocking<T: Send + 'static>(`**

Runs blocking file work off the async runtime.

## `crates/mesh-core/src/sync.rs`

**Module**

The `sync/1` replication session (spec §6.3–§6.6): rounds plus live push over one
bidirectional byte stream.

One reader future and one writer future run joined by `tokio::select!`; the first to
finish decides the [`SessionEnd`]. The reader never waits on the writer (it only updates
the shared state and kicks the writer), so two sessions pushing large diffs at each
other cannot deadlock on full pipes. Every outgoing frame is written by the writer.

Wake-ups: the node must call `notify_one` on the session's `wake` after store changes
and after clearing `serve_paused`; a stored permit guarantees no wake-up is lost while
the writer is busy.

**`const PAGE: usize = 256;`**

Items per `diff_since` page.

**`pub struct PeerMetrics`**

Per-peer numbers for `Node::members` (spec §6.6). `0` means unknown for the times.

`pub struct PeerMetrics` › **`pub rtt_ms: AtomicU64,`**

Set by the node from iroh's connection stats.

`pub struct PeerMetrics` › **`pub last_seen_ms: AtomicU64,`**

Wall time of the last message received.

`pub struct PeerMetrics` › **`pub lag: AtomicU64,`**

Σ over origins of `max(0, own_vv[o] − known[o])`.

`pub enum SessionCmd` › **`StartRound,`**

`sync_now()`: start a round unless one is already in progress.

`pub enum SessionCmd` › **`RawFrame(Vec<u8>),`**

Writes these bytes to the stream as they are (length prefix included), between two
frames. Test hook for protocol-violation tests.

`pub enum SessionEnd` › **`Closed,`**

The stream ended or failed.

`pub enum SessionEnd` › **`Protocol(String),`**

The peer broke the protocol; close with `PROTOCOL`.

`pub enum SessionEnd` › **`Reset,`**

This store was reset (re-bootstrap) after our first `Hello` of this session, and the
peer is (or may be) Full: what it sends may be computed against our pre-reset
vector, and a `Covered` marker from it would jump the emptied store's vector over ops
it never received (ruling R10). Redialed at once (`backoff_min`), so every session
of the new epoch starts from a `Hello` the peer has seen.

`pub enum SessionEnd` › **`Stale,`**

The store is stale, or a role upgrade is due (sub-spec 8a §3), and a Fresh Full peer
announced itself: the node re-bootstraps from it (spec §7, sub-spec 8a rulings C1c
and R8). Nothing was served to that peer, and serving is already paused.

**`pub struct FullPulls`**

Completed pulls from Full peers, per re-bootstrap epoch (sub-spec 8a ruling I2).

A re-bootstrap calls [`FullPulls::begin_epoch`] when it resets the store; a session
records, with each `Hello` it sends, the epoch current then, and when a Full peer
answers that `Hello` with `Done` (it sent everything it holds beyond our vector) the
session reports that epoch. A re-bootstrap completes only once a pull of its own epoch
was reported: everything a Full peer had, against a `Hello` sent after the reset.

It also carries the scope the current re-bootstrap rebuilds with: a role upgrade
(sub-spec 8a §3) rebuilds a Partial store as Full, so from its reset on every `Hello`
announces `Full` while the store's own scope flips only once the rebuild is done.

`pub struct FullPulls` › **`rebuilding: AtomicBool,`**

A re-bootstrap reset the store (`begin_epoch`) and has not finished yet.

`pub struct FullPulls` › **`decide: Mutex<()>,`**

Held (inside a store call) while a session decides on a reset and pauses serving,
and while the owner declares the store fresh, so the two never interleave.

`pub struct FullPulls` › **`hold_record: AtomicBool,`**

Test hook: while set, a completed round waits right before its `record_round` store
call (`held` counts the rounds that reached that point).

`impl FullPulls` › **`pub(crate) fn decide(&self) -> MutexGuard<'_, ()>`**

See the `decide` field. Blocking; held only inside a store call.

`impl FullPulls` › **`pub fn set_rebuild_full(&self, on: bool)`**

Sets whether the re-bootstrap in progress rebuilds the store as Full (a role
upgrade); `Hello`s announce `Full` while it is set.

`impl FullPulls` › **`pub fn rebuild_full(&self) -> bool`**

See [`FullPulls::set_rebuild_full`].

`impl FullPulls` › **`pub fn hold_record_round(&self, on: bool)`**

Test hook: while `on`, completed rounds wait right before recording themselves.

`impl FullPulls` › **`pub fn record_rounds_held(&self) -> u64`**

Test hook: rounds that reached the [`FullPulls::hold_record_round`] point.

`impl FullPulls` › **`pub fn begin_epoch(&self) -> u64`**

Starts a new epoch (the store was just reset) and returns it.

`impl FullPulls` › **`pub(crate) fn end_rebuild(&self)`**

The re-bootstrap that began the current epoch is done (or abandoned).

`impl FullPulls` › **`pub fn reached(&self, epoch: u64) -> bool`**

Whether a Full peer's `Done` answered a `Hello` sent in `epoch` (or later).

`pub struct SessionCtx` › **`pub(crate) incoming: Option<crate::peers::IncomingHook>,`**

Told of every message read (the node's incoming-traffic catch-up).

**`pub struct TestHandles`**

The other ends of a test session's channels.

`pub struct TestHandles` › **`pub pulls: Arc<FullPulls>,`**

The session's re-bootstrap epochs (`begin_epoch` simulates a reset).

**`struct Round`**

Flags of the current round (spec §6.3).

`struct Round` › **`hello_due: bool,`**

Our `Hello` must go out (a start, or the reply to the peer's).

`struct Round` › **`awaiting_reply: bool,`**

We started this round and the peer's `Hello` has not arrived yet: the next `Hello`
received is the reply (or a crossing start) and is not answered. At most one of
our starts is ever unanswered, so a received `Hello` is never mistaken for a start
and two sides cannot bounce `Hello`s at each other.

`struct Round` › **`hello_epoch: u64,`**

The [`FullPulls`] epoch when our `Hello` of this round went out.

`struct Round` › **`began: Option<Instant>,`**

When the round began (our start or the peer's `Hello`); `None` when idle.

`impl Round` › **`fn start() -> Round`**

A fresh round that this side starts.

`struct State` › **`advertised: VersionVector,`**

The vv from the peer's latest `Hello`, raised by its `Advertise`s.

`struct State` › **`told: VersionVector,`**

What we last announced we hold (our `Hello`, then our `Advertise`s): the bound the
peer checks our `Covered` markers against.

`struct State` › **`told_epoch: u64,`**

The [`FullPulls`] epoch when our latest `Hello` went out: the peer's picture of us
(its `known`) dates from it.

`struct State` › **`told_paused: bool,`**

Our latest `Hello` went out while serving was paused (it announced `Stale`).

`struct State` › **`first_hello_epoch: Option<u64>,`**

The [`FullPulls`] epoch of our first `Hello` in this session (`None` before it):
once the epoch moves past it, the session spans a reset ([`SessionEnd::Reset`]).

`struct State` › **`known: VersionVector,`**

What we believe the peer holds.

`struct State` › **`hello_gen: u64,`**

Bumped on every `Hello` received (it resets `known`).

`struct State` › **`live: bool,`**

Live mode is on once the peer's first `Hello` arrived.

`struct State` › **`peer_scope: Option<Scope>,`**

The scope from the peer's latest `Hello` (`None` before the first). Decides what
we serve it and whether its `Covered` markers count (sub-spec 8a §3).

`struct State` › **`peer_freshness: Option<Freshness>,`**

The freshness from the peer's latest `Hello`.

`struct State` › **`stale_applied: Option<u64>,`**

The oldest `since_ms` of a Stale peer whose ops this store applied since the last
completed round (sub-spec 8a C1e): recorded as a taint when the round completes.

`impl State` › **`fn peer_partial(&self) -> bool`**

The peer announced a Partial scope: its `Covered` markers may mean "filtered",
and its `vv[me]` does not prove it holds our ops.

**`fn own_freshness(s: &crate::db::CoreStore, paused: bool) -> Result<Freshness, StoreError>`**

This store's freshness for its `Hello` (sub-spec 8a C1b): re-bootstrapping (`paused`)
counts as stale, never as a source.

**`enum Start`**

Why a round start was requested.

`enum Start` › **`Requested,`**

Session entry or `sync_now()`: only when no round is in progress.

`enum Start` › **`Tick,`**

The `sync_interval` tick: also replaces a round in progress for longer than that.

`enum Start` › **`Silence,`**

A message after `silence` (spec §6.3): replaces any round in progress.

**`fn record_round(`**

What a completed round records (spec §7 with sub-spec 8a C1c), by the freshness the
peer announced in its `Hello`:
- **Fresh:** refreshes this node's last-full-sync time. With a Full peer that is
  `mark_full_sync` (it also advances `synced_self_seq` to the peer's `vv[me]`); with a
  Partial peer the time only (its vector moves past what it filtered out), and only
  to keep an existing, non-stale time current (rulings C1d, C1e): a client never
  rescues a stale node (its data could bring back deletions the host the client is
  fresh through has GC'd) and never makes an Empty one Fresh (it holds only `_mesh`
  from the client). So only the founder or a Fresh Full peer makes a host Fresh, and a
  stale node turns Fresh only by resetting from a Fresh Full peer.
- **Stale:** refreshes nothing; a store that never synced inherits the peer's
  staleness ([`mesh_store::Store::inherit_full_sync`], clamped).
- **Empty** (or unknown): nothing. Two Empty stores stay Empty.

Then, if this store applied ops from a Stale peer since the last completed round
(`stale_applied`, the oldest such `since_ms`), its time is lowered to that (clamped),
even if it had one (ruling C1e): it holds stale data now.

**`struct Session`**

Everything but the command receiver, shared by the reader and the writer.

`struct Session` › **`kick: Notify,`**

Reader → writer: something to send.

**`struct Parts`**

[`SessionCtx`] without the command receiver (the writer owns that).

**`pub async fn run_session<R, W>(ctx: SessionCtx, r: R, w: W, dialer: bool) -> SessionEnd`**

Runs one session until the stream closes or an error ends it. The dialer starts a
round on entry and every `sync_interval`.

`impl Session` › **`fn request_start(&self, why: Start)`**

Starts a round now if `why` allows it against the current round (decided at once,
so a Hello read right after cannot be overtaken by a stale request); the writer
sends the `Hello`.

`impl Session` › **`async fn maybe_complete(&self) -> Result<(), SessionEnd>`**

Completes the round if both `Done`s have crossed: `mark_full_sync` with the peer's
confirmed `vv[me]` (not with a Partial peer), count it and emit `RoundComplete`.

`impl Session` › **`async fn read_loop<R: AsyncRead + Unpin>(&self, mut r: R) -> SessionEnd`** (note)

------------------------------------------------------------ reader

`impl Session` › **`fn check_spans_reset(&self) -> Result<(), SessionEnd>`**

Ruling R10: ends a session that spans a reset of this store, i.e. our first `Hello`
of it went out before the current epoch, unless the peer announced a Partial scope
(its markers are ignored, it earns no pull credit, and its ops wait in `pending` as
usual). Checked before every message read and every writer pass; the reset's
`start_round_all` wakes every writer, so no such session outlives the reset by more
than a wake-up, and none applies anything of the peer's after it (the `Covered` apply
also re-checks under `decide`).

`impl Session` › **`async fn check_stale(&self, peer_scope: &Scope, peer: Freshness) -> Result<(), SessionEnd>`**

Spec §7 with sub-spec 8a ruling C1c, on each `Hello`: if this store is stale and the
peer is a **Fresh Full** peer, the session ends with [`SessionEnd::Stale`] before
anything is served to it, and the node re-bootstraps from it. Staleness never blocks
syncing otherwise: stale, Empty and Partial peers are synced with as usual.

The same holds for a role upgrade (sub-spec 8a §3, ruling R8): a Partial store whose
node is listed as a host resets only once a Fresh Full peer is there to rebuild from
(not while a re-bootstrap already runs). Until then it stays a working client.

Nothing is decided while the store is being rebuilt (reset done, run not finished;
ruling R9): its rebuild needs exactly these Fresh Full peers, so even a stale time in
the store being rebuilt never turns them away. Before the reset (serving paused, the
reset decided but not done) a Fresh Full peer still ends the session as before, so
it restarts with a fresh `Hello` once the store is reset.

The decision and the pause it implies are taken under [`FullPulls::decide`], so an
owner's `declare_fresh` either comes first (the store is fresh: no reset) or sees
serving paused and is refused.

`impl Session` › **`fn peer_view(&self) -> (Option<Scope>, Option<Freshness>)`**

The peer's scope and freshness from its latest `Hello`.

`impl Session` › **`fn check_rebuild_source(`**

While this node re-bootstraps (serving paused) it rebuilds only from Fresh Full peers
(and `_mesh` from clients): a session with any other Full peer ends before anything
of it is applied, and is redialed later. So a rebuilt store holds no data from a
stale source, and comes back Fresh (sub-spec 8a C1c/C1d).

`impl Session` › **`async fn check_scope(&self, scope: &Scope) -> Result<(), SessionEnd>`**

Refuses a peer whose announced scope contradicts its role in `_mesh` (host ⇔
`Full`, client ⇔ `Scope::client()`), like an unknown member. A peer with no role
yet (a provisional peer during a join) is taken at its word: serving it scoped and
ignoring its markers is always safe, and `Full` is today's treatment.

A peer listed both as a client and as a host is a client re-invited as a host
(sub-spec 8a §3 role upgrade): until it learns that and rebuilds as Full it still
announces Partial, and it must be served (scoped) to learn it at all; so for it
either scope is accepted. A node listed only as a host must announce Full.

`impl Session` › **`async fn write_loop<W: AsyncWrite + Unpin>(`** (note)

------------------------------------------------------------ writer

`impl Session` › **`fn may_start(&self, round: &Round, why: Start) -> bool`**

Whether a start for `why` may replace `round`. Never while one of our Hellos is
unanswered or a reply is about to go out: the Hello coming back (or going out)
already exchanges fresh vectors, and a second one in flight would be answered as a
new round.

`impl Session` › **`async fn write_pending<W: AsyncWrite + Unpin>(&self, w: &mut W) -> Result<(), SessionEnd>`**

Sends whatever is due: a `Hello`, the diff, and `Done`.

`impl Session` › **`async fn flush<W: AsyncWrite + Unpin>(&self, w: &mut W) -> Result<Option<u64>, SessionEnd>`**

Streams `diff_since_scoped(known, peer scope)` page by page until a page is empty,
raising `known` for every item sent. A Partial peer gets only what its scope
admits; the rest of each origin goes as `Covered` markers. Returns the `hello_gen`
the empty page was computed under, or `None` if serving was paused meanwhile.

## `crates/mesh-core/src/transport.rs`

**Module**

iroh endpoint construction, ALPNs, close codes, id/address conversion and the membership gate.

**`pub use mesh_proto::ALPN_VERSION;`**

The version probe (frozen, unversioned; see [`crate::version`]).

**`pub async fn build_endpoint(cfg: &NodeConfig, key: &SigningKey) -> Result<Endpoint, NodeError>`**

Binds the node's endpoint. The caller registers ALPNs through the `Router`.

**`pub(crate) struct Provisional(Arc<Mutex<ProvisionalState>>);`**

Peers a joiner admits and dials before its membership lists them: the inviter and the
peers its join reply listed (spec §5.3 step 5). The joiner's store starts empty, so its
snapshot knows only the founder; these peers are admitted until the first sync completes,
after which the snapshot is complete and alone decides. Shared by the `sync/1` gate and
the peer manager.

`struct ProvisionalState` › **`over: bool,`**

The first sync completed: nothing is admitted provisionally any more.

`impl Provisional` › **`pub fn add(&self, ids: &[NodeId]) -> bool`**

Admits `ids` until [`Provisional::end`]; returns false (and admits nothing) once it
has ended.

`impl Provisional` › **`pub fn end(&self)`**

The first sync completed: admits nothing more, for good.

**`pub(crate) struct ExtraConns`**

Connections of extra protocols, inbound and outbound. A connection whose peer stops
being an effective member is closed with `REMOVED` (like the `sync/1` connections).

`impl ExtraConns` › **`pub fn track(&self, conn: Connection)`**

Tracks `conn` and closes it at once if its peer is no longer effective.

`impl ExtraConns` › **`pub fn sweep(&self)`**

Closes the connections of non-effective peers and forgets closed ones.

`impl ExtraConns` › **`pub async fn watch(self: Arc<Self>, cancel: tokio_util::sync::CancellationToken)`**

Sweeps on every membership change until `cancel` fires.

**`pub(crate) struct Extra`**

Adapts a shared dyn handler (from `NodeConfig::extra_protocols`) so it can sit behind a
[`Gate`]; accepted connections are tracked for removal.

**`pub struct Gate<H>`**

Refuses connections from non-members and removed nodes before the inner handler sees them.

`impl<H> Gate<H>` › **`pub(crate) fn with_provisional(mut self, p: Provisional) -> Self`**

Also admits the provisional peers of a joiner that are not members in its snapshot
yet (they are not known to be removed either: a removed member is still refused).

## `crates/mesh-core/src/version.rs`

**Module**

The `meshnode/version` probe (8b spec §5.4): a member learns another member's product and
protocol versions without a `sync/1` session, so a peer on an incompatible version shows
as such instead of just offline.

Wire: the dialer opens a bi-stream (sending nothing but its end) and the acceptor writes
its [`PeerVersion`] as JSON (at most [`VERSION_MAX_BYTES`]) and finishes; the dialer reads
it and closes. Mounted behind the membership [`crate::transport::Gate`] like `sync/1`.

**`const EXCHANGE_TIMEOUT: Duration = Duration::from_secs(10);`**

How long one probe exchange (after the dial) may take, on either side.

**`const TLS_NO_APPLICATION_PROTOCOL: u8 = 0x78;`**

The TLS alert `no_application_protocol` (RFC 8446 §6; rustls `AlertDescription` 0x78).

**`pub trait CurrentVersion`**

This build's version, as [`PeerVersion::current`] (a trait: `PeerVersion` lives in
mesh-proto, which cannot see the store's schema).

`pub trait CurrentVersion` › **`fn current(product: &str) -> Self;`**

`product` (from `NodeConfig::product_version`), the protocol versions of this build's
ALPN constants and `mesh_store::SCHEMA_VERSION`.

**`pub(crate) fn local_version(cfg: &NodeConfig) -> PeerVersion`**

What this node reports: [`PeerVersion::current`], or a test's override.

**`pub(crate) fn sync_alpn(cfg: &NodeConfig) -> Vec<u8>`**

The ALPN this node serves and dials sync on: `ALPN_SYNC`, or a test's override.

**`pub(crate) fn alpn_refused(e: &ConnectError) -> bool`**

Whether a dial failed because the peer offers none of the ALPNs asked for: its TLS stack
refused the handshake with the `no_application_protocol` alert, which QUIC carries as the
transport error code `0x100 | alert` (RFC 9001 §4.8) in the peer's CONNECTION_CLOSE.

**`pub(crate) async fn fetch(`**

Asks the member at `addr` for its version.

**`pub(crate) struct VersionHandler`**

Serves this node's version to members (behind the gate).

## `crates/mesh-core/src/winfs.rs`

**Module**

Windows-only file helpers for `local`: a durable rename and an owner-only DACL.

**`pub(crate) fn durable_rename(from: &Path, to: &Path, replace: bool) -> io::Result<()>`**

Renames `from` to `to` and returns only once the rename is on disk
(`MOVEFILE_WRITE_THROUGH`). Without `replace` it fails with `AlreadyExists` if `to`
exists.

While another handle has `to` open (a reader, an antivirus scan), replacing it fails
with `ERROR_ACCESS_DENIED` or `ERROR_SHARING_VIOLATION` until that handle closes, so
those are retried for up to about two seconds.

**`pub(crate) fn current_user() -> io::Result<Vec<u64>>`**

The current process user's `TOKEN_USER` (its SID points into the returned buffer).
`u64` elements keep the buffer aligned for the structure.

**`pub(crate) fn restrict_to_current_user(path: &Path) -> io::Result<()>`**

Replaces the DACL of `path` with one granting full access to the current user only,
with inheritance from the parent directory disabled (spec §3.1: `node.key` is
owner-only).

**`pub(crate) fn grant_read_to_authenticated_users(path: &Path) -> io::Result<()>`**

Adds read access for Authenticated Users (S-1-5-11) to `path` as its one explicit ACE,
keeping the entries it inherits from its directory: an unprotected DACL "inherits ACEs
from the parent object"
(<https://learn.microsoft.com/en-us/windows/win32/secauthz/security-information>).
For non-secret files in a directory the user cannot list (a direct open works through
the default bypass-traverse privilege).

`mod tests` › **`fn read_dacl(path: &Path) -> (bool, Vec<(u8, u32, bool)>)`**

The DACL of `path`: whether it is protected, and each ACE's type, mask and whether
its SID is the current user's.

## `crates/mesh-core/tests/blobs.rs`

**Module**

Minimal blobs (spec §8): add, fetch from members, pin, behind the gate.

**`async fn pair(da: &Path, db: &Path) -> (Node, Node)`**

Founder A plus joined B, with each seeing the other online.

## `crates/mesh-core/tests/common/mod.rs`

**Module**

Shared harness for the in-process node tests (spec §11.1).

**`pub const T: Duration = Duration::from_secs(30);`**

Default timeout for a single await in the tests.

**`const POLL: Duration = Duration::from_millis(25);`**

How often polling helpers re-check their condition.

**`pub fn test_cfg(dir: &Path, name: &str) -> (NodeConfig, ManualClock)`**

A loopback-only config: relay disabled, discovery off, fast timings and its own clock.

**`struct Dump`**

Every register (per namespace) and every `_mesh` set of one node.

**`pub async fn converged(nodes: &[&Node], limit: Duration)`**

Waits until every node returns the same registers (over every namespace any of them has)
and the same `_mesh` sets. Panics after `limit`.

**`pub async fn wait_event(`**

Waits for the first event matching `pred`. Panics after `limit`.

**`pub async fn wait_until<F, Fut>(what: &str, limit: Duration, mut cond: F)`**

Polls `cond` until it holds. Panics after `limit`.

## `crates/mesh-core/tests/convergence.rs`

**Module**

Multi-node convergence scenarios (spec §6, §11.2): live push, split and heal, relaying,
late join, restart, an oversized batch and clock skew.

**`const PROTOCOL: u64 = 3;`**

Close code for a protocol violation (spec §6.2).

**`async fn invited_with(inviter: &Node, cfg: NodeConfig) -> Node`**

Joins the mesh `inviter` belongs to with `cfg`, as a host, and waits for the first sync.

**`async fn fully_connected(nodes: &[&Node])`**

Waits until every pair of `nodes` has a session.

**`async fn mesh(count: usize, tweak: impl Fn(&mut NodeConfig)) -> Mesh`**

`count` nodes (the first founds, the others join as hosts), fully connected and
converged; `tweak` adjusts every config.

**`async fn random_write(n: &Node, rng: &mut StdRng, side: &str, i: usize)`**

One random write on `n`: a `set`, a `delete` or a `set_add`. Shared keys are `s0`..`s4`.

## `crates/mesh-core/tests/join.rs`

**Module**

Invite tickets and the `join/1` protocol (spec §5).

## `crates/mesh-core/tests/join_non_founder.rs`

**Module**

A joiner admitted by a member other than the founder (spec §5.3 step 5): it must dial the
peers the reply lists, not only the founder its empty store knows of.

**`async fn mesh_of_two(da: &Path, db: &Path) -> (NodeId, Node)`**

A founds the mesh and B (a host) joins through A and syncs; A then shuts down.

**`async fn inviter_stays_running_through_joiners_first_sync()`**

The joiner's own `_mesh` writes during its join window trigger membership rescans while
the inviter is only a provisional peer (not yet in the joiner's snapshot). Those rescans
must not close the inviter with `REMOVED`: the inviter would turn `RefusedAsRemoved` and
stop serving invites and joins.

## `crates/mesh-core/tests/maint.rs`

**Module**

Scheduled maintenance and diagnostic events (spec §9, §3.2).

## `crates/mesh-core/tests/membership.rs`

**`fn apply_all(to: &CoreStore, from: &CoreStore, acc: &MeshAcceptor)`**

Copies every op `from` has and `to` lacks.

## `crates/mesh-core/tests/node.rs`

**Module**

`Node` lifecycle, peer connections and replication between in-process nodes.

**`async fn pair(da: &Path, db: &Path, hints_for_b: bool) -> (Node, Node)`**

A founder `a` and a member `b` (added by `a` as a host), not yet connected.

**`struct CrashableNode`**

Runs a member node on its own runtime in its own thread, so that dropping the runtime
kills it like a process: every task (iroh's connection drivers included) stops at once
and nothing more reaches the wire, not even a stream FIN or a connection close.

`impl CrashableNode` › **`fn start(dir: std::path::PathBuf, genesis: MeshGenesis, peer: NodeId) -> CrashableNode`**

Starts the member in `dir`; it becomes ready once connected to `peer` and holding
`peer`'s address register.

**`mod extra`** (note)

---------------------------------------------------------------- extra protocols

`mod extra` › **`async fn echo_pair(da: &Path, db: &Path) -> (Node, Node)`**

`a` (founder, serves `test/echo`) and `b` (member with a hint for `a`), both online.

`mod catch_up` › **`async fn quiet_pair(`**

Connected `a` and `b` with only the incoming-traffic catch-up able to start a round
once the first one is over: the periodic round and the session's own silence rule
are an hour away. Returns `b`'s wall clock.

`mod catch_up` › **`async fn quiet_pair_with(`**

[`quiet_pair`] with `b`'s catch-up hook.

`mod catch_up` › **`async fn round_within(rx: &mut broadcast::Receiver<NodeEvent>, within: Duration) -> bool`**

Whether a `RoundComplete` arrives on `rx` within `within`.

`mod catch_up` › **`async fn traffic_to_b(a: &Node, b: &Node, key: &str)`**

`a` writes a key and `b` receives it (inbound `sync/1` traffic on `b`).

`mod catch_up` › **`struct Probe`**

Records the start of each catch-up, the drop of the guard its hook returned, and
how many rounds `b` had completed with `a` at that drop.

`mod catch_up` › `struct Probe` › **`b: Arc<StdMutex<Option<NodeHandle>>>,`**

`b`, once it exists. Taken out before shutdown: the hook lives inside `b`.

`mod catch_up` › **`async fn incoming_connection_after_silence_holds_the_guard_until_its_first_round()`**

The other trigger: after the link died, the peer redials the silent node. That peer
has no session yet when the connection is accepted; the guard must still be held
until its first round.

## `crates/mesh-core/tests/partial.rs`

**Module**

Partial replication in the node (sub-spec 8a §3): a client-role member replicates only
`_mesh`, announces its scope in `Hello`, and Full nodes never take a Partial peer's
`Covered` markers as proof that anything was seen.

**`async fn founder(dir: &Path) -> Node`** (note)

---------------------------------------------------------------- node helpers

**`async fn caught_up_with(to: &Node, from: &Node)`**

Waits until `to` holds everything of `from`'s own origin (ops or covered markers).

**`async fn mesh_abc(dirs: &[tempfile::TempDir]) -> (Node, Node, Node)`**

Hosts A (founder) and B, client C (invited by A).

**`async fn client_store_holds_only_mesh()`** (note)

---------------------------------------------------------------- node tests

**`async fn client_join_catch_up_is_scoped()`**

Ruling R1: the catch-up a client joiner gets (its first round with the inviter, which
recorded it as a client before replying) is scoped.

**`fn key(n: u8) -> SigningKey`** (note)

---------------------------------------------------------------- session tests

**`fn founder_store(dir: &Path) -> StoreHandle`**

The founder's store (node 1) listing node 2 as a host and node 3 as a client, with some
`app` ops of its own.

**`fn stale_founder_store(dir: &Path) -> StoreHandle`**

The founder's store, stale: its last full sync was 81 days ago.

`impl Raw` › **`async fn until_done(&mut self) -> Vec<SyncMsg>`**

Every frame up to and including the next `Done`.

**`async fn stale_store_keeps_syncing_with_a_client()`**

Ruling C1c: a stale store syncs on with a stale client (it serves it, says it is
stale, and the round refreshes nothing).

**`async fn stale_store_and_fresh_host_end_stale()`**

Ruling C1: a stale store meeting a fresh Full peer ends the session to re-bootstrap
from it, without serving it.

**`async fn stale_store_syncs_with_stale_host()`**

Ruling C1c (replaces the C1 `PeerStale` refusal): two stale stores sync as usual; the
round refreshes nothing and nothing resets.

**`async fn fresh_client_round_refreshes_time_only_if_not_stale()`**

Rulings C1c/C1d: a round with a Fresh client refreshes the last-full-sync time of a
store that is not stale (not `synced_self_seq`), but never rescues a stale one.

**`async fn empty_pair_stays_empty()`**

Ruling C1c: two Empty stores that complete a round both stay Empty.

**`async fn inherited_staleness_is_clamped()`**

Ruling C1c: an inherited `since_ms` is clamped, so the store is stale whatever a stale
peer claims.

**`async fn live_markers_never_above_announced()`**

Ruling I3: in live mode, a client never gets a `Covered` above what the host has
announced (`Hello` or `Advertise`), and the in-scope op behind it follows.

**`async fn client_dir_without_role_json_opens_partial()`**

A client data dir without `role.json` (lost, or from before it existed) still opens as
a client once its `members` record is in the store.

**`async fn advertise_before_hello_is_protocol_error()`**

Ruling A1: an `Advertise` before the peer's `Hello` (scope and role unchecked) is a
protocol violation; a `Covered` after it raises nothing.

**`async fn stale_client_syncs_with_stale_host()`**

Ruling A2: a stale client syncs on with a stale host (and with an empty one); it resets
only for a Fresh host.

**`async fn stale_host_serves_empty_host()`**

Ruling C1b: a stale host serves an Empty Full host, and marks no full sync from it.

**`async fn empty_store_inherits_staleness_from_stale_peer()`**

Ruling C1b: an Empty store that completes a round with a stale Full peer inherits its
last full sync, so it is stale too (and keeps every own op unsynced).

**`async fn marker_after_reset_ends_session()`**

A marker from a peer that last heard a `Hello` of ours from before a reset of this store
(re-bootstrap) covers only what it believes we still hold: applying it would raise our
vector over ops the reset deleted. The session ends instead, and the next one starts
with a fresh `Hello`.

**`async fn rebuild_takes_data_only_from_fresh_full_peers()`**

While re-bootstrapping (serving paused) a store rebuilds only from Fresh Full peers: a
Stale or Empty Full peer's session ends before anything of it is applied, and its Done
earns no pull credit. A client's `_mesh` is still taken.

**`async fn empty_host_with_fresh_client_stays_empty()`**

Ruling C1e: a round with a Fresh client never makes an Empty store Fresh (it holds only
`_mesh` from it); only the founder or a Fresh Full peer can.

**`async fn fresh_store_applying_stale_ops_turns_stale()`**

Ruling C1e: a Fresh store that applies ops from a Stale peer in a completed round takes
the peer's staleness (clamped), although it already had a sync time.

**`async fn no_serving_under_a_hello_from_before_a_reset()`**

Re-review 4: a stale store sends its (Stale) Hello before pausing; the reset runs; the
peer's reply arrives after it. The session survived the rebuild, so serving under that
Hello would make the peer take the rebuilt data as stale (taint, then a reset). The
session restarts instead, without sending any op.

**`async fn round_spanning_a_reset_records_no_inheritance()`**

Re-review 5: a round begun before a reset (re-bootstrap) and completed after it records
nothing in the reset store: here a Stale peer's round would otherwise make the empty
store inherit staleness (`inherit_full_sync`), and a stale store under re-bootstrap
turns every Fresh peer away (a stall).

**`async fn round_spanning_a_reset_records_no_taint()`**

Re-review 5: as above, with ops from the Stale peer applied before the reset: their
taint (`taint_full_sync`) belongs to the store that was reset and is dropped.

**`async fn list_as_host(by: &Node, c: NodeId)`**

A re-invites client C as a host: `_mesh` lists C as a host too (host outranks client).

**`fn saw_starting(rx: &mut broadcast::Receiver<NodeEvent>) -> bool`**

Whether `rx` holds a `RebootstrapStarting` (drains what is queued).

**`async fn client_upgraded_to_host_rebootstraps_full()`**

Sub-spec 8a §3 role upgrade: a client whose effective role becomes Host re-bootstraps as
Full (reset, full catch-up, own ops re-applied). Its scope and `role.json` flip only when
that is done; then it holds the hosts' service data and writes outside `_mesh`.

**`async fn client_upgraded_while_offline_learns_it_and_upgrades()`**

The upgrade must not depend on a live push: a client that was offline while it was
re-invited as a host learns it from peers that already list it as a host (they serve
it, scoped, while it still announces Partial) and then upgrades.

**`async fn upgrade_resumes_as_full_after_a_crash()`**

An upgrade interrupted right after its reset resumes as Full after a restart: it
announces Full (else the hosts would serve it scoped and its rebuild would lack every
other namespace) and ends with the hosts' data.

**`async fn upgrading_peer_may_announce_either_scope()`**

A node listed both as a client and as a host is upgrading: it may still announce
Partial (it is served scoped) or already Full. A node listed only as a host must
announce Full, and one listed only as a client must announce Partial.

**`async fn rebuilding_stale_store_keeps_a_fresh_full_peer()`** (note)

---------------------------------------------------------------- Task 4 fix round 2 (R9)

**`async fn rebuilding_stale_store_keeps_a_fresh_full_peer()`**

Ruling R9 (a): while the store is being rebuilt (reset done: a new epoch, serving
paused), a stale store never ends a Fresh Full peer's session: the rebuild needs exactly
those peers, so a stale time in the store being rebuilt cannot turn them all away.
Before the reset (paused, no new epoch yet) such a peer still ends the session, so it
restarts with a fresh `Hello` once the store is reset.

**`async fn round_recorded_after_a_reset_records_nothing()`**

Ruling R9 (b): a round whose epoch check passed before a reset, but whose record lands
after it, records nothing in the reset store: the epoch is checked inside the store call
that writes, atomically with the reset. Here the Stale peer's round would otherwise make
the emptied store inherit staleness (`inherit_full_sync`).

**`async fn removed_node_is_not_upgrading()`**

Review m1: the session-side "upgrade due" check needs an effective member, as the
driver's does: a node listed as host and client but removed is not upgrading.

**`async fn marker_against_a_pre_reset_hello_never_lands()`**

Ruling R10: a session that spans a reset never lets the peer's marker, computed
against our pre-reset `Hello`, land in the emptied store. Here our post-reset `Hello` is
sent (so the latest-Hello epoch guard alone would pass), and the peer, which has not
read it yet, still serves from our old vector: an `Advertise` and then a `Covered`
marker. Applied, it would jump `vv[B]` over ops the store never received.

## `crates/mesh-core/tests/rebootstrap.rs`

**Module**

Stale-node re-bootstrap (spec §7, §11.2): crash-safe export, reset, catch-up, re-apply,
and own edits too old to re-apply.

**`async fn all_own_ops_synced(n: &Node)`**

Waits until a peer confirmed holding every own op of `n` (its `synced_self_seq` is its
own `vv`), so nothing written so far counts as unsynced.

**`async fn full_sync_since(n: &Node, ms: u64)`**

Waits until `n` completed a full sync at or after wall time `ms`.

**`async fn rebootstrap_events(rx: &mut broadcast::Receiver<NodeEvent>) -> Vec<NodeEvent>`**

The events of one re-bootstrap on `rx`, up to and including `RebootstrapDone`.

**`struct Trio`**

Founder `b` and members `a` and `c` (added by `b`), all connected and converged, with
every own op of `a` confirmed by a peer.

**`async fn stale_scenario(t: &Trio) -> u64`**

Spec §11.2 `stale_rebootstrap` steps 1–4: A is cut off and writes `n/k` (soon too old to
re-apply); B deletes `n/k` and the tombstone is GC'd on B and C at day 92; A writes the
recent `n/recent`. Returns A's `synced_self_seq`. Nothing is healed yet.

**`async fn assert_outcome(a: &Node, b: &Node, c: &Node)`**

Spec §11.2 step 5, after the re-bootstrap: no resurrection, the recent edit everywhere.

**`struct StuckOnC`**

A stale and re-bootstrapping, connected only to C, which lacks A's synced ops (only B
holds them, and B is cut off from both). C knows A as a member.

`struct StuckOnC` › **`s: u64,`**

A's `synced_self_seq`.

## `crates/mesh-core/tests/removal.rs`

**Module**

Member removal, learning of one's own removal, and the removal-aware gate (spec §4, §3.3).

**`async fn mesh3(role_c: Role) -> Mesh3`**

Three nodes joined through invites (`a` founds; `b` is a host, `c` has `role_c`), all
connected to each other and converged.

**`async fn isolate_all(m: &Mesh3)`**

Cuts every pair of the three nodes apart, so nothing moves except by `deliver_from`.

**`async fn removal_end_to_end()`**

Connected end to end: whether C hears the record or only the REMOVED close depends on
timing, so only what holds in every interleaving is asserted.

**`async fn staged_mutual(`**

A and B remove each other while all three are cut apart; the records then reach C by
hand in the chosen order, and C hands both on. Also returns the events of C from before
the deliveries.

**`async fn lagged_events_rescan()`**

The change event for the removal is lost; a `Lagged` rescan (cache cleared) alone must
apply it: C ends non-effective on A and its post-cutoff write is retracted there.

## `crates/mesh-core/tests/session.rs`

**Module**

The `sync/1` session (spec §6.3–§6.6) over in-memory pipes: two `CoreStore`s joined by
`tokio::io::duplex`, or one real session driven by raw frames.

**`const QUIET: Duration = Duration::from_millis(500);`**

How long a session must stay silent to count as quiescent.

**`fn quiet() -> Timings`**

Rounds only when a test asks for one.

**`fn pair_nodes(dir: &std::path::Path, own_a: u64, own_b: u64) -> (TestNode, TestNode)`**

Founder (node 1) and a second member (node 2). The founder's first two own ops add both
to `members`, so `own_a` counts them.

**`fn tap(mut r: DuplexStream, mut w: DuplexStream, log: Log) -> JoinHandle<()>`**

Forwards frames from `r` to `w`, recording each; ends (dropping `w`) at EOF or error.

`struct Pair` › **`a2b: Log,`**

Frames A sent to B and B sent to A (only filled when tapped).

**`fn run_pair(a: &TestNode, b: &TestNode, timings: Timings) -> Pair`**

Runs A (the dialer) and B against each other; every frame passes through a tap.

**`struct Raw`**

A raw peer: the test writes and reads frames itself.

`impl Raw` › **`async fn hellos_until_done(&mut self) -> usize`**

Reads frames up to and including the session's next `Done`; returns how many
`Hello`s came before it.

`impl Raw` › **`async fn assert_quiet(&mut self)`**

Nothing more arrives: the session has gone quiet.

**`fn run_against_raw(n: &TestNode, peer: NodeId) -> (Side, Raw)`**

A real, non-dialing session for `n` against a raw peer `peer`.

**`async fn eventually(limit: Duration, mut f: impl FnMut() -> bool) -> bool`**

Polls `f` every 10 ms until it is true or `limit` passes.

**`fn foreign_ops(dir: &std::path::Path, k: u8, value_lens: &[usize]) -> Vec<SignedOp>`**

Signed ops of a throw-away node `k` (not necessarily a member), one per value length.

**`async fn round_exchanges_and_marks_full_sync()`** (note)

---------------------------------------------------------------- tests

**`fn short_silence() -> Timings`**

Fast silence, no interval rounds.

**`async fn let_silence_pass()`**

Waits out `silence` so the next message counts as arriving after it.

## `crates/mesh-core/tests/stale_partial.rs`

**Module**

Staleness and re-bootstrap with client-role members (spec §7 with sub-spec 8a §3,
ruling C1c): a round with a Fresh peer (host or client) refreshes a node's last full
sync; staleness never blocks syncing; the only reset is a stale node meeting a Fresh
Full peer; an Empty (never synced) node turns Fresh only through a Fresh peer and
inherits staleness from a Stale one. A re-bootstrap completes only after a pull from
a Full peer.

**`struct Quad`**

Hosts A (founder), B and D, client C, on one shared clock ("day 0"), converged.

`struct Quad` › **`clocks: [ManualClock; 4],`**

a, b, c, d

`impl Quad` › **`async fn age_a(&self)`**

A and its client C lose the hosts B and D, and 81 days pass with B and D syncing
(fresh). A and C are kept apart while the clock moves (a round between them would
refresh both), then reconnected: both stale. C keeps refusing B and D, so the only
way back to a Fresh peer is through B or D healing (they shut A out until then).

**`async fn more_rounds(n: &Node, peer: NodeId, k: u64)`**

Some more completed rounds between `n` and `peer`.

**`async fn lone_host_with_clients_stays_fresh()`**

Ruling C1c: a lone host with clients stays Fresh through them (each round with a
Fresh peer refreshes), however long it runs; nothing resets.

**`async fn stale_host_resets_only_on_a_fresh_host_and_keeps_all_data()`**

Ruling C1c: a stale host A with a (stale) client keeps its data and syncs on, also
across a restart; when a Fresh Full host is back, A re-bootstraps from it and ends with
all the data.

**`async fn two_stale_hosts_sync_and_neither_resets()`**

Ruling C1c: two stale hosts sync with each other as usual; both stay stale and
neither resets.

**`async fn stale_host_and_two_new_hosts_joining_in_parallel()`**

Ruling C1c: two new (Empty) hosts join a stale host A in parallel. A never resets, both
new hosts end Stale (an Empty pair refreshes nothing), and all three keep syncing.
When a Fresh host is back, all re-bootstrap from it and keep their data.

**`async fn rebootstrap_completes_only_after_a_full_round()`**

Ruling I2: a re-bootstrap that got its own ops back from a client alone does not
complete; it waits for a pull from a Full peer.

**`async fn live_mesh_write_after_svc_writes_reaches_client_at_once()`**

Ruling I3: a live `_mesh` write after out-of-scope writes reaches a client at once, in
live mode (no round), with nothing parked in the client's pending.

**`async fn stale_client_and_stale_host_keep_syncing()`**

Ruling A2: a stale client and a stale host (its only host) keep syncing `_mesh`.

**`async fn stale_host_not_refreshed_by_client_fresh_via_other_host()`**

Ruling C1d: a stale host is not refreshed by a client that is Fresh only through
another host (whose GC'd deletions the stale data could bring back); it stays Stale
until it resets from that Fresh host, and then has all the data.

**`async fn stale_host_and_new_host_that_meets_fresh_client_first()`**

Ruling C1e: a new host E that meets a Fresh client before it meets the stale host A
stays Empty (a client round never makes a host Fresh), so A never resets from E; E then
takes A's data and its staleness.

**`async fn partial_rebootstrap_stays_partial()`**

Sub-spec 8a §3: a client's re-bootstrap for any other reason than a role upgrade (here:
stale, meeting a Fresh host) asks for a scoped catch-up and leaves it a client.

**`async fn ops_of(n: &Node) -> usize`**

Ops of `key` in `NS` this node holds (any origin).

**`async fn declare_fresh_clears_staleness_and_gc_runs()`**

Ruling R6: a host that stayed stale (off for more than 80 days with no other host)
skips tombstone GC for ever; the owner's `declare_fresh` records a full sync now (the
time only), and the next GC tick collects old tombstones again.

**`async fn declare_fresh_refused_while_rebootstrapping()`**

Ruling R6: `declare_fresh` is refused while the node re-bootstraps.

**`async fn declare_fresh_refused_on_a_never_synced_store()`**

`declare_fresh` on a store that never completed a full sync is refused: it holds
nothing a stale host could safely rebuild from.

**`async fn client_listed_as_host_waits_for_a_fresh_host()`**

Ruling R8: a client re-invited as a host while the mesh's only host is stale has no
source to rebuild from, so it does not reset: it stays a working client (Running,
Partial, `_mesh` writes accepted). Once a Fresh Full host is there (here: the owner
declares A up to date), it upgrades and ends with the service data.

## `crates/mesh-core/tests/transport.rs`

**`async fn frame_round_trip()`** (note)

---------------------------------------------------------------- frames

**`fn key(n: u8) -> SigningKey`** (note)

---------------------------------------------------------------- gate

**`fn snapshot(dir: &std::path::Path, add2: bool, remove2: bool) -> Arc<MembershipSnapshot>`**

Node 1 is the founder (always a member); node 2 is optionally added and optionally removed.

**`async fn dial(snap: Arc<MembershipSnapshot>) -> (Connection, Router, iroh::Endpoint)`**

Starts a gated echo server (node 1) and returns a connection from node 2 plus the keep-alive handles.

## `crates/mesh-core/tests/version.rs`

**Module**

The `meshnode/version` probe and the "incompatible version" member status (8b spec §5.4).

**`fn sync2_cfg(dir: &Path, name: &str, product: &str) -> NodeConfig`**

A config that advertises (and speaks) `sync/2`, like a newer, incompatible build.

**`async fn pair(da: &Path, db: &Path, ca: NodeConfig, cb: NodeConfig) -> (Node, Node)`**

Founder `a` and member `b` (added by `a` as a host), each given the other's address.

**`async fn upgraded_peer_is_compatible_again()`**

B, once on an incompatible build, restarts on a compatible one: A's flag clears, and A
never shows B online and incompatible at once (a running sync session clears it).
