# mesh-store: code reference

The source comments of this area, moved here when comments were removed from the code
(2026-12-13). Each entry names the declaration or line the comment was attached to.

## `crates/mesh-store/Cargo.toml`

**`test-hooks = []`** (note)

Test-only helpers (`vv_of`, `pending_len`, `__test_drop_op`). Never enable in
production builds; the crate's own tests enable it through the dev-dependency below.

**`name = "set_schema"`** (note)

Dev-only: rewrites a stopped node's store schema (docs/manual-checks/sub-spec-8b.md §4).

## `crates/mesh-store/examples/set_schema.rs`

**Module**

Dev-only: rewrites the store schema of a stopped node, to check the incompatible-store
refusal by hand (`docs/manual-checks/sub-spec-8b.md` §4). Never use it on data you need
without a backup.

  cargo run -p mesh-store --features test-hooks --example set_schema -- <store.redb | data dir> <schema>

A data directory means its `store.redb`. The file must exist (redb would otherwise create
an empty one), and no process may have it open: a running meshd holds the store's lock,
and the rewrite is then refused.

## `crates/mesh-store/src/apply.rs`

**Module**

Remote apply pipeline (§5.3), held-back (`pending`) ops, and change events.

Every remote op goes through the steps of §5.3 inside one write transaction, in this
order: mesh check and signature → duplicate / equivocation (against `ops` **and**
`pending`) → `Clock::observe` (skew defers) → removal cutoff (`removed` table) →
`Acceptor::judge` → gap check against `vv[origin]` → merge, record, advance the vv,
and drain this origin's now-unblocked `pending` ops (each re-running observe, the
removal check and judge).

**`pub const PENDING_TTL_MS: u64 = 86_400_000;`**

Pending ops older than this (by `first_seen_ms`) are dropped by `retry_pending`.

**`pub(crate) const EVENT_CAPACITY: usize = 1024;`**

Capacity of the change-event broadcast channel.

**`pub enum Verdict`**

The acceptor's judgement of a remote op's origin.

Narrower than sub-spec §5.2: there is no `Invalid`, because the removal cutoff is
checked inside the store (the `removed` table), so the acceptor judges membership only.

`pub enum Verdict` › **`UnknownOrigin,`**

The origin is not a member (yet); the op is held in `pending`.

**`pub trait Acceptor: Send + Sync`**

Decides whether a remote op's origin is acceptable (implemented by `mesh-core`).

**Contract:** `judge` runs *inside* the store's write transaction, with the store's
clock mutex held (from `apply`, `apply_batch`, `apply_covered` and `retry_pending`). It
must read the store only through the given [`ReadView`] and must never call any
[`Store`] method: a writing method would deadlock on the clock mutex, and a reading
one would open a separate read transaction that does not see the batch's uncommitted
writes. It should be quick and must not block (it delays every other writer).

**`pub struct ReadView<'a>`**

Read access to the store from inside the apply transaction (sees earlier writes of
the same transaction, e.g. a membership op drained or batched just before).

`impl ReadView<'_>` › **`pub fn get(&self, ns: &str, key: &str) -> Result<Option<Vec<u8>>, StoreError>`**

The live value of `ns/key`, or `None` if absent or deleted.

`impl ReadView<'_>` › **`pub fn set_contains(&self, ns: &str, set: &str, member: &[u8]) -> Result<bool, StoreError>`**

True if `member` is in the add-only set `ns/set`.

`impl ReadView<'_>` › **`pub fn set_members(`**

As [`Store::set_members`], inside the transaction.

`impl ReadView<'_>` › **`pub fn list_keys(`**

As [`Store::list_keys`], inside the transaction.

**`pub enum Outcome`**

Result of [`Store::apply`].

`pub enum Outcome` › **`Applied,`**

Merged, recorded and counted in the version vector.

`pub enum Outcome` › **`Duplicate,`**

Already have it (identical op stored or pending, or its seq is already covered).

`pub enum Outcome` › **`Deferred(DeferReason),`**

Held in `pending`; `retry_pending` (or a later op filling the gap) applies it.

`pub enum Outcome` › **`Ignored,`**

Above its removed origin's cutoff: stored marked invalid (covered), not merged.

`pub enum Outcome` › **`Rejected(RejectReason),`**

Not stored and not counted.

`pub enum DeferReason` › **`Gap,`**

A lower seq of the same origin is missing.

`pub enum DeferReason` › **`UnknownOrigin,`**

The acceptor does not know the origin yet.

`pub enum DeferReason` › **`Skew,`**

The op's HLC is more than `MAX_SKEW_MS` ahead of our wall clock.

`impl DeferReason` › **`pub(crate) fn code(self) -> u8`**

`PendingRow::reason` encoding.

`pub enum RejectReason` › **`BadSig,`**

The signature does not verify.

`pub enum RejectReason` › **`WrongMesh,`**

The op belongs to another mesh.

`pub enum RejectReason` › **`Equivocation,`**

A different op with the same `(origin, seq)` is already stored or pending.

**`pub struct Change`**

A change to the store, published after the transaction that made it commits.

Change events are **lossy**: they go through a bounded broadcast channel, and a
receiver that falls behind gets `RecvError::Lagged` and misses events. On `Lagged`,
rescan whatever state the receiver derives from the store. Events carry no data, only
what changed; re-delivering work is safe because `on_removal` and `retry_pending` are
idempotent.

`pub struct Change` › **`pub local: bool,`**

True for this node's own writes, false for applied remote ops.

`pub enum ChangeKind` › **`Key(String),`**

A register key.

`pub enum ChangeKind` › **`Set(String),`**

An add-only set.

**`pub(crate) fn change_for(op: &OpBody, local: bool) -> Change`**

The change event for a merged op.

**`pub(crate) fn vv_get(tx: &WriteTransaction, origin: &NodeId) -> Result<u64, StoreError>`**

`vv[origin]` (0 if absent).

**`pub(crate) fn removed_get(`**

`removed[origin]`: the origin's effective removal cutoff seq, if it was removed.

**`pub(crate) fn insert_op(`**

Inserts `op` into `ops`.

**`pub(crate) struct Pipeline<'a, W: WallClock>`**

The apply pipeline over one write transaction. Collects the `Change`s to publish
after commit and counts applied ops.

Callers hold the store's clock lock for the whole transaction and must not keep any
table open while calling into it.

`pub(…)` › **`node: NodeId,`**

This node: echoes of its own ops must raise `meta.next_seq`.

`pub(…)` › **`now_ms: u64,`**

Wall time at the start of the transaction (`received_ms`, `first_seen_ms`, merge time).

`impl<'a, W: WallClock> Pipeline<'a, W>` › **`pub(crate) fn admit(&mut self, op: SignedOp) -> Result<Outcome, StoreError>`**

All of §5.3 for a newly received op.

`impl<'a, W: WallClock> Pipeline<'a, W>` › **`fn stored_or_pending(&self, origin: &NodeId, seq: u64) -> Result<Option<SignedOp>, StoreError>`**

The op held in `ops` or `pending` under `(origin, seq)`, if any.

`impl<'a, W: WallClock> Pipeline<'a, W>` › **`fn step(&mut self, op: SignedOp, first_seen_ms: u64) -> Result<Outcome, StoreError>`**

Steps 3–7 for an op that is in neither `ops` nor `pending` (does not drain).
A deferral stores the op in `pending` with `first_seen_ms`.

`impl<'a, W: WallClock> Pipeline<'a, W>` › **`fn record(&mut self, op: &SignedOp, invalid: bool) -> Result<(), StoreError>`**

Inserts `op` into `ops`. If it is one of this node's own ops (echoed back after
a DB loss or re-bootstrap) at or above `next_seq`, raises `next_seq` past it in
the same transaction so a later local write never reuses its seq.

`impl<'a, W: WallClock> Pipeline<'a, W>` › **`fn raise_next_seq(&mut self, op: &SignedOp) -> Result<(), StoreError>`**

If `op` is one of this node's own ops at or above `next_seq`, raises `next_seq`
past it, so a later local write never reuses its seq.

`impl<'a, W: WallClock> Pipeline<'a, W>` › **`fn defer(`**

Stores `op` in `pending`. An own op held there also raises `next_seq` past it.

`impl<'a, W: WallClock> Pipeline<'a, W>` › **`pub(crate) fn drain(&mut self, origin: NodeId) -> Result<(), StoreError>`**

Step 7's loop for `origin`: drops `pending` entries already covered by `vv[origin]`,
then repeatedly advances the vv over an op already stored at `vv + 1` (an invalid
op stored ahead of a gap) or takes `pending[(origin, vv + 1)]` and re-runs steps
3–7 on it, keeping its `first_seen_ms`. Stops at the first missing or re-deferred op.

`impl<'a, W: WallClock> Pipeline<'a, W>` › **`fn drop_covered_pending(&mut self, origin: &NodeId, vv: u64) -> Result<(), StoreError>`**

Removes `pending[(origin, 1..=vv)]`: those seqs are already covered.

`impl<'a, W: WallClock> Pipeline<'a, W>` › **`pub(crate) fn retry_all(&mut self) -> Result<(), StoreError>`**

`retry_pending`: walks `pending` in key order. Entries older than
[`PENDING_TTL_MS`] are dropped (logged); the rest are re-run through steps 3–7
(and drained on success). Entries already drained by an earlier one are skipped.

`impl<W: WallClock> Store<W>` › **`pub fn apply(&self, op: SignedOp, acc: &dyn Acceptor) -> Result<Outcome, StoreError>`**

Applies a remote op (§5.3) in one write transaction and publishes its changes
after commit. See [`Outcome`] for the possible results.

Errors: `Proto` if a (hand-built) op fails `OpBody::validate`; `Io`/`Full`/`Corrupt`
from the database.

`impl<W: WallClock> Store<W>` › **`pub fn apply_batch(`**

Applies `ops` in order in **one** write transaction (Ruling R17): the outcomes and
the resulting state are exactly those of calling [`Store::apply`] on each op in
turn (later ops see the effects of earlier ones, including drains), but with one
commit and one fsync for the whole batch. Change events are published after the
commit, in the same order sequential applies would publish them.

Errors: as [`Store::apply`]; an error aborts the whole batch (nothing of it is
committed), whereas sequential applies would have kept the ops before the failing
one.

`impl<W: WallClock> Store<W>` › **`pub fn retry_pending(&self, acc: &dyn Acceptor) -> Result<usize, StoreError>`**

Retries every `pending` op in key order (after a membership change, and about once
a minute so resolved skew is picked up). Returns how many ops were applied,
including ones unblocked behind them. Entries that still can't be applied stay with
their original `first_seen_ms`; entries first seen more than 24 h ago are dropped.

`impl<W: WallClock> Store<W>` › **`pub fn subscribe(&self) -> tokio::sync::broadcast::Receiver<Change>`**

Subscribes to change events (capacity 1024). Lossy: a slow receiver sees `Lagged`
and must rescan; see [`Change`].

`impl<W: WallClock> Store<W>` › **`pub(crate) fn publish(&self, changes: Vec<Change>)`**

Publishes committed changes. Having no subscriber is not an error.

`impl<W: WallClock> Store<W>` › **`pub fn vv_of(&self, origin: NodeId) -> Result<u64, StoreError>`**

`vv[origin]` (0 if absent). Test helper (`test-hooks` feature).

`impl<W: WallClock> Store<W>` › **`pub fn pending_len(&self) -> Result<u64, StoreError>`**

Number of `pending` entries. Test helper (`test-hooks` feature).

## `crates/mesh-store/src/error.rs`

**Module**

Store error type and conversions from redb errors.

`pub enum StoreError` › **`Io(String),`**

I/O or database-engine failure (including "database already open").

`pub enum StoreError` › **`Corrupt { table: &'static str, detail: String },`**

Data on disk could not be decoded or violates an invariant.

`pub enum StoreError` › **`Full,`**

The disk is full; the transaction was rolled back.

`pub enum StoreError` › **`WrongMesh,`**

The store file belongs to a different mesh.

`pub enum StoreError` › **`Rebootstrapping,`**

A local write was refused because this node's own ops are not all back yet
(`vv[self] != next_seq - 1`, e.g. after `reset_to_empty` until the catch-up and the
re-applied export restore them; Ruling R18). Retry after re-bootstrap completes.

`pub enum StoreError` › **`OutOfScope { ns: String },`**

A local write to namespace `ns` was refused: this store's scope
([`crate::Store::scope`]) does not replicate it (sub-spec 8a §3). Nothing was written.

`pub enum StoreError` › **`"data was written by an incompatible Meshnode version (store schema {found}, this build reads {supported});...`**

The file was written by a Meshnode build with another store schema version.

## `crates/mesh-store/src/keys.rs`

**Module**

Byte-key encoding for every table.

| Table | Key bytes |
|---|---|
| `reg` | `ns ‖ 0x00 ‖ key ‖ 0x00 ‖ origin[32]` |
| `set` | `ns ‖ 0x00 ‖ set ‖ 0x00 ‖ member ‖ origin[32]` (origin = the last 32 bytes) |
| `ops`, `pending`, `superseded` | `origin[32] ‖ seq (u64 big-endian)` |
| `vv`, `removed` | `origin[32]` |
| `meta` | UTF-8 name |

`ns`, `key` and `set` never contain `0x00` (enforced by `OpBody::validate`), so for
`reg` the rows of one key are exactly the rows starting with `ns ‖ 0 ‖ key ‖ 0`, and
their byte order matches the string order of keys.

**`pub(crate) fn ns_prefix(ns: &str) -> Vec<u8>`**

`ns ‖ 0`: prefix of every `reg` / `set` row of a namespace.

**`pub(crate) fn item_prefix(ns: &str, name: &str) -> Vec<u8>`**

`ns ‖ 0 ‖ name ‖ 0`: prefix of every `reg` row of a key, or `set` row of a set.

**`pub(crate) struct RegKey<'a>`**

A decoded `reg` key, borrowing from the raw bytes.

`pub(…)` › **`pub group: &'a [u8],`**

`ns ‖ 0 ‖ key ‖ 0`: identical for all rows of one key.

**`pub(crate) struct SetKey<'a>`**

A decoded `set` key, borrowing from the raw bytes.

`pub(…)` › **`pub group: &'a [u8],`**

`ns ‖ 0 ‖ set ‖ 0`: identical for all rows of one set.

**`pub(crate) fn op_key(origin: &NodeId, seq: u64) -> [u8; OP_KEY_LEN]`**

Key of `ops`, `pending` and `superseded`.

**`pub(crate) fn origin_key(origin: &NodeId) -> [u8; ORIGIN_LEN]`**

Key of `vv` and `removed`.

**`pub(crate) fn u64_value(v: u64) -> [u8; 8]`**

Encodes a `u64` value (used by `meta` counters, `vv`, `removed`, `superseded`).

## `crates/mesh-store/src/lib.rs`

**Module**

Replicated key-value store for a Meshnode mesh, backed by one redb file.

Registers are multi-origin last-writer-wins by `(order, hlc, origin)`; sets are
add-only. See the sub-spec §5 for the full model.

# Contracts for callers

- **Blocking I/O.** Every [`Store`] method is synchronous; writing methods commit a
  redb transaction and fsync before returning, and all of them may block on the
  store's internal writer lock. On a tokio runtime, call them from
  `tokio::task::spawn_blocking` (or a dedicated thread), never directly from an async
  task.
- **Acceptor.** [`Acceptor::judge`] runs inside the write transaction with the clock
  mutex held: it reads only through its [`ReadView`] and never calls the `Store`.
- **Change events are lossy.** [`Store::subscribe`] is a bounded broadcast channel; on
  `Lagged`, rescan. `on_removal` and `retry_pending` are idempotent, so re-running
  them after a missed event is safe.
- **Full syncs.** Call [`Store::mark_full_sync`] after every completed two-way
  exchange (including the catch-up after joining) with the peer's `vv[self]`.
- **Covered markers.** Pass the sender's `Hello` `vv[origin]` as `advertised` to
  [`Store::apply_covered`].
- **Removal records are exempt from cutoffs.** Adds to the set [`CUTOFF_EXEMPT_SET`]
  (`_mesh`/`removed`) are never retracted by `on_removal` nor ignored above a cutoff,
  even when their issuer is removed; other ops are unaffected.

**`pub struct Store<W: WallClock = SystemClock>`**

The replicated store. All methods take `&self`; writers are serialized internally.
Every method blocks (and writing methods fsync): see the crate docs for using it
from async code.

`pub struct Store<W: WallClock = SystemClock>` › **`clock: Mutex<Clock<W>>,`**

Held for the whole of every write transaction (local write, apply, retry), so seq
and HLC order agree and change events are published in commit order.

`pub struct Store<W: WallClock = SystemClock>` › **`events: tokio::sync::broadcast::Sender<Change>,`**

Change events, sent after each commit.

`pub struct Store<W: WallClock = SystemClock>` › **`wall: W,`**

A second handle to the wall clock, for readers that must not wait on `clock`
(node-local entry TTLs).

`pub struct Store<W: WallClock = SystemClock>` › **`scope: RwLock<Scope>,`**

Namespaces this node replicates (sub-spec 8a §3); local writes outside it are
refused. In memory only, default `Full`: the node sets it from its role at open.

`pub struct Store<W: WallClock = SystemClock>` › **`local_scanned: std::sync::atomic::AtomicU64,`**

Rows read by local-entry sweeps (test-hooks only).

**`pub(crate) fn meta_u64<T>(table: &T, name: &str) -> Result<Option<u64>, StoreError>`**

Reads a u64 `meta` row.

**`pub(crate) fn meta_u64_req<T>(table: &T, name: &str) -> Result<u64, StoreError>`**

Reads a u64 `meta` row that must exist.

`impl<W: WallClock> Store<W>` › **`pub fn open(path: &Path, mesh: MeshId, key: SigningKey, wall: W) -> Result<Self, StoreError>`**

Opens (creating if new) the store at `path` for `mesh`, owned by `key`.

Errors: `IncompatibleSchema` if the file was written under another schema version;
`WrongMesh` if the file belongs to another mesh; `Corrupt { table: "meta" }`
if it belongs to another node or its metadata is malformed; `Io` if the file is
already open (by this or another process) or cannot be opened.

`impl<W: WallClock> Store<W>` › **`pub fn set_scope(&self, scope: Scope)`**

Sets the namespaces this node replicates. Not persisted: the node sets it from
its effective role after each open. Only local writes are checked against it
([`StoreError::OutOfScope`]); remote ops are filtered by the sync session, and
node-local entries (`local_*`) are not replicated, so neither is affected.

`impl<W: WallClock> Store<W>` › **`pub fn scope(&self) -> Scope`**

The scope set by [`Store::set_scope`] (`Full` until then).

`impl<W: WallClock> Store<W>` › **`pub(crate) fn check_scope(&self, ns: &str) -> Result<(), StoreError>`**

`Err(OutOfScope)` unless the current scope admits `ns`.

`impl<W: WallClock> Store<W>` › **`pub fn clock_floor_ahead_ms(&self) -> Option<u64>`**

How far this node's HLC floor (the highest HLC it has issued or observed, persisted
across restarts) is ahead of its wall clock, if by more than `MAX_SKEW_MS`; `None`
otherwise. A `Some` means the wall clock was set back (or was far ahead earlier):
local writes keep working but carry HLCs ahead of real time, and peers defer them as
skewed until their clocks catch up. The UI should warn the user.

`impl<W: WallClock> Store<W>` › **`pub(crate) fn lock_clock(&self) -> MutexGuard<'_, Clock<W>>`**

Locks the clock; held for every write transaction (local writes, apply, retry).
A poisoned lock is recovered: the clock holds no invariant a panic could break
(it only ever moves forward).

## `crates/mesh-store/src/local.rs`

**Module**

Local writes: build, sign, merge and record an op in one transaction.

`impl<W: WallClock> Store<W>` › **`pub fn set(&self, ns: &str, key: &str, value: &[u8]) -> Result<SignedOp, StoreError>`**

Sets `ns/key` to `value` with the empty order.

`impl<W: WallClock> Store<W>` › **`pub fn delete(&self, ns: &str, key: &str) -> Result<SignedOp, StoreError>`**

Writes a tombstone for `ns/key` with the empty order.

`impl<W: WallClock> Store<W>` › **`pub fn set_ordered(`**

Writes `ns/key` with an explicit `order` (compared before the HLC); `None` is a tombstone.

`impl<W: WallClock> Store<W>` › **`pub fn set_add(&self, ns: &str, set: &str, member: &[u8]) -> Result<SignedOp, StoreError>`**

Adds `member` to the add-only set `ns/set`.

`impl<W: WallClock> Store<W>` › **`fn local_write(&self, payload: Payload) -> Result<SignedOp, StoreError>`**

Validates `payload` (before consuming a seq or ticking the clock), then in one
write transaction: reads `next_seq`, ticks the clock, signs, merges, inserts into
`ops`, sets `vv[self] = seq`, and advances `next_seq` / `last_hlc`. After commit,
publishes a local `Change` if the merge changed a row.

Refused with [`StoreError::Rebootstrapping`] while `vv[self] != next_seq - 1`
(Ruling R18): some of this node's own seqs are not held contiguously (after
`reset_to_empty`, or with an echoed own op waiting in `pending`), and writing now
would set `vv[self]` past them, so peers would skip them as covered.

Refused with [`StoreError::OutOfScope`] when the store's scope does not admit the
payload's namespace (sub-spec 8a §3): a partial node never creates ops that only
full nodes would hold.

## `crates/mesh-store/src/maint.rs`

**Module**

Maintenance (§5.5, §5.7): compaction, tombstone GC, staleness, re-bootstrap support
and namespace purge.

**`pub const SETTLE_MS: u64 = 7 * 86_400_000;`**

How long an op must have been superseded (or invalid) before compaction may delete
it (§5.5). Retraction of a removed origin can restore ops younger than this.

**`pub const TOMBSTONE_TTL_MS: u64 = 90 * 86_400_000;`**

Age after which a winning tombstone with the empty order is GC'd (§5.7). The age is
measured both by the tombstone's HLC wall time and by when this store received it
(Ruling R14), so a tombstone arriving late from an offline device is kept here for
this long after its arrival.

**`pub const STALE_MS: u64 = 80 * 86_400_000;`**

A store whose last full sync is older than this must re-bootstrap (§5.7).

**`pub struct Export`**

Result of [`Store::export_unsynced_local_ops`].

`pub struct Export` › **`pub items: Vec<SyncItem>,`**

Items to re-apply, in order.

`pub struct Export` › **`pub expired: Vec<SignedOp>,`**

Own `Set` ops too old to re-apply (older than [`TOMBSTONE_TTL_MS`]).

**`const KEEP_TABLES_ON_RESET: [tables::Def; 4] = [META, REMOVED, SVC_LOCAL, SVC_LOCAL_COUNT];`**

Tables [`Store::reset_to_empty`] leaves alone: `svc_local*` hold node-local service
entries (replay nonces and the like), which no catch-up would bring back.

**`const KEEP_ON_RESET: [&str; 5] = [`**

`meta` rows kept by [`Store::reset_to_empty`].

**`fn compactable(tx: &WriteTransaction, k: &[u8; OP_KEY_LEN]) -> Result<bool, StoreError>`**

True if the `ops` row under `k` may be deleted by compaction: it exists, is not a
valid `SetAdd` (an invalid op was never merged, so any kind may go), is at or below
`vv[origin]` (so its absence is reported as `Covered`), and is not its origin's
current `reg` row for its key.

**`fn delete_ops(tx: &WriteTransaction, doomed: &[[u8; OP_KEY_LEN]]) -> Result<(), StoreError>`**

Deletes the `ops` row and the `superseded` entry under each key of `doomed`.

**`struct Doomed`**

A key due for GC: its winner and what deleting it would remove.

`struct Doomed` › **`seq: u64,`**

Seq of the winning tombstone's op.

`struct Doomed` › **`unsafe_own: bool,`**

Deleting would drop one of this node's own ops not yet covered by a full sync.

`impl<W: WallClock> Store<W>` › **`pub fn compact(&self) -> Result<usize, StoreError>`**

Compaction (§5.5), in one write transaction. Deletes an `ops` row whose
`superseded` entry is at least [`SETTLE_MS`] old, together with that entry. Valid
ops enter `superseded` when they lose; invalid ops when they become invalid. Never
deletes a valid `SetAdd` op, an op above its origin's vv, or an op that is its
origin's current `reg` row. Peers asking for a deleted seq receive a `Covered`
marker from `diff_since`. Returns the number of `ops` rows deleted.

`impl<W: WallClock> Store<W>` › **`pub fn gc(&self) -> Result<usize, StoreError>`**

Tombstone GC (§5.7), in one write transaction. Does nothing while the store is
stale. For every key whose winner (over all origins) is a tombstone with the empty
order that is older than [`TOMBSTONE_TTL_MS`] both by `hlc.ms()` and by its local
`received_ms` (Ruling R14; ordered tombstones are never GC'd), deletes **all** of
the key's `reg` rows
(deleting only the tombstone would bring back an older value of another origin),
every valid `ops` row of the key (including superseded ops compaction has not
removed yet, so a fresh peer catching up from this store can't resurrect an old
value) and every invalid op of the key that does not beat the winner, each with its
`superseded` entry. A key is skipped if that would delete one of this node's own
ops with a seq above the `synced_self_seq` of the last full sync (any own op if it
never synced): the op may not have reached any peer yet. Set rows are untouched. Publishes one `Change` per GC'd key
after commit (`local: false`: nothing to broadcast). Returns the number of keys.

`impl<W: WallClock> Store<W>` › **`pub fn is_stale(&self) -> Result<bool, StoreError>`**

True if the last full sync is older than [`STALE_MS`]; the caller must then
re-bootstrap (§5.7). A store that has never completed a full sync is not stale.

`impl<W: WallClock> Store<W>` › **`pub fn export_unsynced_local_ops(&self) -> Result<Export, StoreError>`**

This node's own ops with a seq above the `synced_self_seq` of the last full sync
(Ruling R15) — all of them if it never synced — in seq order, for re-applying after
re-bootstrap. Own ops already compacted leave holes; for a hole strictly above the
boundary (before an exported op that does not directly follow the previous exported
one or the boundary) a `Covered { origin: self, upto: seq - 1 }` is emitted, so
re-applying never parks an op behind a gap. Seqs at or below the boundary are never
covered by an export: the catch-up from the peers brings them back. Re-apply `Op`
items with `apply` and `Covered` items with `apply_covered(self, upto, upto, ..)`,
in order.

Own `Set` ops whose `hlc.ms()` is older than [`TOMBSTONE_TTL_MS`] (by the store's
wall clock) are not exported: they come back in [`Export::expired`] and their seqs
count as holes. `SetAdd` ops never expire.

`impl<W: WallClock> Store<W>` › **`pub fn reset_to_empty(&self) -> Result<(), StoreError>`**

Clears every table except `meta` and `removed`, in one write transaction. `meta`
keeps the mesh and node ids, schema, `next_seq` and `last_hlc` (so seqs and HLCs
never repeat); `last_full_sync_ms` and `synced_self_seq` are removed because the
store is now empty.
`removed` is kept so the catch-up that follows still stores ops above a removal
cutoff as invalid. Publishes nothing.

Local writes are refused with [`StoreError::Rebootstrapping`] from here until
`vv[self]` is back at `next_seq - 1` (Ruling R18, enforcing the R10 contract): the
catch-up from the peers plus re-applying the items from
[`Store::export_unsynced_local_ops`] restore it. A local write in between would set
`vv[self]` past seqs this store no longer holds, so `diff_since` would report the
unsynced ops as `Covered` and peers would skip them.

`impl<W: WallClock> Store<W>` › **`pub fn purge_namespace(&self, ns: &str) -> Result<Vec<SignedOp>, StoreError>`**

Writes a local tombstone for every live key of `ns` (via [`Store::set_ordered`]
with the winner's order, so it beats ordered winners too; each gets its own seq
and op) and returns the ops in key order for broadcasting. Not atomic: keys are
listed first, then deleted one by one.

Set members are untouched: sets are grow-only, so they survive a purge until the
namespace itself is tombstoned in `_mesh` (sub-spec 3). A `ns` containing NUL has
no keys, so nothing is written.

Refused with [`StoreError::OutOfScope`] before anything is written when the store's
scope does not admit `ns`.

## `crates/mesh-store/src/merge.rs`

**Module**

Merge rule (§5.4): pure comparison helpers plus the in-transaction merge.

**`pub fn beats(a: (&[u8], Hlc, NodeId), b: (&[u8], Hlc, NodeId)) -> bool`**

Lexicographic `(order, hlc, origin)` comparison: true if `a > b`.

**`pub(crate) fn winner<I>(rows: I) -> Option<(NodeId, RegRow)>`**

The winning register among one key's `reg` rows (max by `(order, hlc, origin)`).

**`pub(crate) fn merge_op(`**

Merges `op` into `reg` / `set` inside `tx` (§5.4). Does **not** touch `ops`, `vv` or `meta`.

- `Set`: if `op` beats this origin's current `reg` row (by `(order, hlc)`), it replaces
  it and the old `(origin, seq)` goes into `superseded` at `now_ms`; otherwise `op`
  itself goes into `superseded` and `reg` is untouched.
  If `op` *is* this origin's current row (same seq), nothing changes.
- `SetAdd`: inserts the `set` row if absent (the first adder's row is kept).

Opens `reg`, `set` and `superseded` itself and closes them before returning, so the
caller must not hold any of those tables open. Returns true if a `reg`/`set` row changed.

## `crates/mesh-store/src/read.rs`

**Module**

Reads: registers, keys, sets, namespace sizes.

**`pub struct RegEntry`**

The winning register of a key, as stored.

`pub struct RegEntry` › **`pub value: Option<Vec<u8>>,`**

`None` is a tombstone.

**`pub(crate) fn scan_reg_winners<T, F>(`**

Calls `f(ns, key, winner_origin, winner_row)` for each key whose `reg` rows lie in
`[start, ..)` and start with `within`, in key order. Stops early when `f` returns `false`.
`start` must be at a key boundary (a key's rows are never split by it).

`pub(…)` › **`struct Best`**

Best row so far for the key whose rows are being scanned.

`pub(…)` › `struct Best` › **`group: Vec<u8>,`**

`ns ‖ 0 ‖ key ‖ 0`.

**`pub(crate) fn reg_entry_in<T>(reg: &T, ns: &str, key: &str) -> Result<Option<RegEntry>, StoreError>`**

The winning register of `ns/key` in `reg` (read or write table), or `None`.

**`pub(crate) fn set_contains_in<T>(`**

True if `member` is in `ns/set` according to `table` (read or write `set` table).

**`pub(crate) fn set_member_origins_in<T>(`**

Origins that added `member` to `ns/set` in `table`, ascending.

**`pub(crate) fn list_keys_in<T>(`**

Live keys of `ns` starting with `prefix` in `reg` (read or write table), sorted,
strictly after `start_after` (which need not exist), at most `limit`.

**`pub(crate) fn set_members_in<T>(`**

Members of `ns/set` in `table` (read or write `set` table), byte-sorted, strictly
after `start_after`, at most `limit`.

Rows are keyed `member ‖ origin`, so a member's rows can sort after a longer member
that extends it; this scans every row of the set at or above `start_after` and keeps
the `limit` smallest members.

`impl<W: WallClock> Store<W>` › **`pub fn get(&self, ns: &str, key: &str) -> Result<Option<Vec<u8>>, StoreError>`**

The live value of `ns/key`, or `None` if absent or deleted.

`impl<W: WallClock> Store<W>` › **`pub fn get_entry(&self, ns: &str, key: &str) -> Result<Option<RegEntry>, StoreError>`**

The winning register of `ns/key` (including tombstones), or `None` if never written.

`impl<W: WallClock> Store<W>` › **`pub fn list_keys(`**

Live keys of `ns` starting with `prefix`, sorted, strictly after `start_after`
(which need not exist), at most `limit`.

`impl<W: WallClock> Store<W>` › **`pub fn set_contains(&self, ns: &str, set: &str, member: &[u8]) -> Result<bool, StoreError>`**

True if `member` is in the add-only set `ns/set`.

`impl<W: WallClock> Store<W>` › **`pub fn set_members(`**

Members of `ns/set`, byte-sorted, strictly after `start_after`, at most `limit`.

`impl<W: WallClock> Store<W>` › **`pub fn set_member_origins(`**

Origins that added `member` to the add-only set `ns/set`, ascending by id.

`impl<W: WallClock> Store<W>` › **`pub fn namespace_sizes(&self) -> Result<BTreeMap<String, u64>, StoreError>`**

Per namespace: total bytes of live register values plus distinct set members.

## `crates/mesh-store/src/removal.rs`

**Module**

Retracting a removed origin (§5.6): `on_removal(origin, cutoff_seq)`.

The `removed` table holds each removed origin's effective cutoff, the highest one seen.
A first removal retracts the origin's ops above the cutoff and restores, per key, that
origin's best remaining op at or below it. A raised cutoff re-merges the ops in
`(old, new]` that are still stored. An equal or lower cutoff changes nothing.

**`pub const CUTOFF_EXEMPT_SET: (&str, &str) = ("_mesh", "removed");`**

The set holding removal records: `(ns, set)`. Its adds are never retracted by a
removal cutoff, even when their issuer is itself removed (node-core spec §2.3).

**`pub(crate) fn is_cutoff_exempt(p: &Payload) -> bool`**

True for a removal record (`set_add` into [`CUTOFF_EXEMPT_SET`]): exempt from cutoffs.

**`pub struct RemovalReport`**

What [`Store::on_removal`] did.

`pub struct RemovalReport` › **`pub retracted_ops: usize,`**

Ops of the origin newly marked invalid (first removal only).

`pub struct RemovalReport` › **`pub restored_keys: usize,`**

Register keys whose row for the origin now holds a different op: an older value
restored by a first removal, or a re-validated op merged by a raised cutoff.

`pub struct RemovalReport` › **`pub unrestorable_keys: Vec<(String, String)>,`**

`(ns, key)` whose row for the origin was deleted while some of the origin's ops at
or below the cutoff were already compacted, so an older value may have been lost
(§5.6 "remaining limit"). Each is also logged with `tracing::warn!`.

**`struct RegFix`**

A `reg` row of the removed origin above the cutoff, and its replacement (if any).

**`struct SetFix`**

A `set` row of the removed origin above the cutoff, and the origin's lowest valid add
of the same member at or below the cutoff (if any).

**`fn op_range(origin: &NodeId, lo: u64, hi: u64) -> ([u8; OP_KEY_LEN], [u8; OP_KEY_LEN])`**

`ops` keys of `origin` with seq in `lo..=hi`.

**`fn retract(`**

First removal of `origin` with `cutoff` (§5.6 steps 1–3). Returns the report and the
changes to publish.

**`fn revalidate(`**

A raised cutoff `old → new`: ops of `origin` in `(old, new]` still in `ops` lose their
invalid mark and `superseded` entry and are merged again (§5.4), in seq order.

`impl<W: WallClock> Store<W>` › **`pub fn on_removal(&self, origin: NodeId, cutoff_seq: u64) -> Result<RemovalReport, StoreError>`**

Applies a removal of `origin` with `cutoff_seq` (§5.6), in one write transaction:
its ops with `seq > cutoff_seq` are invalid everywhere. The effective cutoff is
the highest one seen (`removed[origin] = max(existing, cutoff_seq)`):

- **first removal**: marks the origin's ops above the cutoff invalid, replaces each
  of its `reg` rows above the cutoff with its best remaining valid op at or below
  it (or deletes the row; see [`RemovalReport::unrestorable_keys`]) and deletes
  its `set` rows above the cutoff unless it has a valid add of the member at or
  below it;
- **raised cutoff**: the origin's stored ops in `(old, new]` become valid and are
  merged again;
- **equal or lower cutoff**: nothing (an all-zero report, no commit).

Removal records (set rows in ns `_mesh`, set `removed`, see [`CUTOFF_EXEMPT_SET`])
are exempt: they are never marked invalid and their set rows are never deleted,
even when their issuer is the removed origin.

The version vector is not changed. `Change` events (`local: false`) are published
after commit for every affected key and set.

## `crates/mesh-store/src/svc_local.rs`

**Module**

`svc_local`: node-local service entries (`meshnode:kv/local`). Never replicated: they
create no op, touch neither the op log nor the version vector, are not in catch-up,
and survive [`Store::reset_to_empty`].

Rows: `ns \0 key` -> `expiry_ms` (u64 big-endian, 0 = none) `++ value`. An entry is
live while `expiry_ms == 0 || now < expiry_ms`; expired entries are invisible on read
and deleted by [`Store::local_sweep`].

`svc_local_count`: `ns` -> `count ++ due` (two u64 big-endian). `count` is the number of
rows of `ns` (live or not yet swept). `due` is 0 when no row of `ns` can expire, else a
lower bound on the earliest expiry among its rows: nothing in `ns` has expired before
`due`. So a new key at the cap is refused in O(1) unless `now >= due`, and only then is
the namespace scanned (which frees a slot or makes `due` exact again).

"Now" is read from the store's wall clock directly, never through the HLC mutex, so
local reads do not wait behind replicated commits.

**`pub const LOCAL_MAX_VALUE: usize = 64 * 1024;`**

The largest local value, in bytes.

**`pub const LOCAL_MAX_KEYS: u64 = 100_000;`**

The most live local keys one namespace may hold.

**`pub const LOCAL_MAX_KEY: usize = 512;`**

The longest local key, in bytes (as for replicated keys).

**`const MAX_NS: usize = 64;`**

The longest namespace, in bytes (as for replicated namespaces).

**`fn row_key(ns: &str, key: &str) -> Vec<u8>`**

`ns \0 key`.

**`fn ns_range(ns: &str) -> (Vec<u8>, Vec<u8>)`**

The key range of namespace `ns`: `[ns \0, ns \1)`.

**`fn ns_of(k: &[u8]) -> Result<&[u8], StoreError>`**

The namespace part of a row key.

**`fn split_row(v: &[u8]) -> Result<(u64, &[u8]), StoreError>`**

`(expiry_ms, value)` of a row value.

**`fn earliest(a: u64, b: u64) -> u64`**

The earlier of two expiries, where 0 means "none".

**`struct NsMeta`**

A `svc_local_count` row.

`struct NsMeta` › **`due: u64,`**

0: no row can expire; else no row expires before this.

**`struct Swept`**

What a [`sweep`] did.

`struct Swept` › **`visited: u64,`**

Rows read.

`struct Swept` › **`changed: bool,`**

Whether any row or count row changed (worth a commit).

**`fn sweep(t: &mut T<'_>, c: &mut T<'_>, ns: Option<&str>, now_ms: u64) -> Result<Swept, StoreError>`**

Deletes the expired rows of `ns` (of every namespace when `ns` is `None`), and sets
each scanned namespace's count and an exact `due` (the earliest surviving expiry).

`fn sweep(…)` › **`let mut seen: BTreeMap<Vec<u8>, (u64, u64)> = BTreeMap::new();`** (note)

Per namespace: (rows removed, earliest surviving expiry).

`impl<W: WallClock> Store<W>` › **`fn local_now_ms(&self) -> u64`**

The store's wall clock, the clock local expiries are measured with (read without
the HLC mutex).

`impl<W: WallClock> Store<W>` › **`pub fn local_rows_scanned(&self) -> u64`**

Rows the local sweeps of this store have read so far (test-hooks only).

`impl<W: WallClock> Store<W>` › **`pub fn local_get(&self, ns: &str, key: &str) -> Result<Option<Vec<u8>>, StoreError>`**

The live value of `ns/key`, if any.

`impl<W: WallClock> Store<W>` › **`pub fn local_set(`**

Sets `ns/key` to `value`, expiring `ttl_ms` from now (0 = never); an overwrite
replaces the expiry. The inner `Err` is a cap breach (key over [`LOCAL_MAX_KEY`]
bytes, value over [`LOCAL_MAX_VALUE`] bytes, or a new key when `ns` already holds
[`LOCAL_MAX_KEYS`] live keys); the entry is not written then. A refusal costs no
scan unless some entry of `ns` may have expired.

`impl<W: WallClock> Store<W>` › **`pub fn local_delete(&self, ns: &str, key: &str) -> Result<(), StoreError>`**

Deletes `ns/key` (a no-op if absent). `due` stays a valid lower bound.

`impl<W: WallClock> Store<W>` › **`pub fn local_sweep(&self, now_ms: u64) -> Result<usize, StoreError>`**

Deletes every entry expired at `now_ms`, in all namespaces. Returns how many.

`impl<W: WallClock> Store<W>` › **`pub fn local_drop_namespace(&self, ns: &str) -> Result<usize, StoreError>`**

Deletes every entry of `ns`, live or not (for a purged data generation), and its
count row. Returns how many entries.

`impl<W: WallClock> Store<W>` › **`pub fn local_namespaces(&self) -> Result<Vec<String>, StoreError>`**

The namespaces holding local entries (live or not yet swept), sorted.

`impl<W: WallClock> Store<W>` › **`pub fn local_count(&self, ns: &str) -> Result<u64, StoreError>`**

The number of live entries of `ns` now (a scan).

`impl<W: WallClock> Store<W>` › **`pub fn local_count_all(&self, ns: &str) -> Result<u64, StoreError>`**

The number of stored entries of `ns`, expired ones not yet swept included.

`impl<W: WallClock> Store<W>` › **`pub fn local_fill_for_test(`**

Inserts `n` entries `<prefix><i>` (value `[1]`, absolute `expiry_ms`) in one
transaction, bypassing the caps (to reach them quickly in tests).

## `crates/mesh-store/src/sync.rs`

**Module**

Catch-up support (§5.8): version vectors, diffs for a peer, and covered ranges.

**`pub enum SyncItem`**

One element of a catch-up stream (serializable so mesh-core can persist a re-bootstrap
export).

`pub enum SyncItem` › **`Covered`**

Everything of `origin` up to and including `upto` that the sender does not send:
seqs it holds no op row for (compacted or GC'd) and, in a scoped diff
([`Store::diff_since_scoped`]), ops outside the peer's scope. From a Full sender the
receiver may treat it as seen. A Partial sender's markers may mean "filtered", so a
Full receiver must ignore every marker a Partial peer sends (sub-spec 8a §3).

`impl<W: WallClock> Store<W>` › **`pub fn version_vector(&self) -> Result<VersionVector, StoreError>`**

Highest contiguous seq held per origin (includes this node once it has written).

`impl<W: WallClock> Store<W>` › **`pub fn diff_since(`**

Items the peer (whose vector is `theirs`) lacks: origins in `NodeId` order, seqs
ascending, at most `limit` items (ops and covered markers both count). Only rows
of `ops` at or below `vv[origin]` are served, never `pending`. A run of seqs
without a row becomes one `Covered` marker. Origins we don't know are ignored.

Same as [`Store::diff_since_scoped`] with [`Scope::Full`].

`impl<W: WallClock> Store<W>` › **`pub fn diff_since_scoped(`**

[`Store::diff_since`] for a peer replicating only `scope` (sub-spec 8a §3). Within
one origin, a maximal run of seqs that are either without a row (compacted) or
ops whose namespace `scope` does not admit becomes ONE `Covered { origin, upto }`;
admitted ops are sent as [`SyncItem::Op`]. Items count toward `limit` exactly as
in `diff_since`; with `Scope::Full` the output is identical to it.

Scan budget: one call walks at most `4 × limit` op rows, filtered rows included, so
a long filtered run never holds one long read transaction. When the budget runs out
inside a filtered or compacted run, the call ends with a `Covered` marker up to the
last seq walked, and the next page (from the peer's raised vector) resumes there.
(Each admitted row yields an item, so with `Full` the budget is never reached.)

`impl<W: WallClock> Store<W>` › **`pub fn apply_covered(`**

The sender compacted or GC'd everything of `origin` up to `upto`: raise
`vv[origin]` to it (if higher), then drain the origin's unblocked pending ops.
Pending entries now covered are dropped. For this node's own origin, `next_seq`
is raised to `upto + 1` so a seq is never reused. Publishes change events for
anything merged by the drain.

`advertised` is the sender's `vv[origin]` from its `Hello` (Ruling R16): a marker
above it is a lie or a bug and is ignored (no-op, `tracing::warn!`), as is a marker
for this node's own origin above `u64::MAX / 2` (it would exhaust `next_seq`).
When re-applying this node's own [`Store::export_unsynced_local_ops`] items, pass
`upto` itself.

`impl<W: WallClock> Store<W>` › **`pub fn mark_full_sync(&self, synced_self_seq: u64) -> Result<(), StoreError>`**

Records that a **full sync** just completed (Ruling R15). A full sync is a completed
two-way exchange with a peer: both sides sent everything the other lacked. mesh-core
must call this after each one, including the catch-up right after joining.

`synced_self_seq` is the peer's `vv[self]` at the end of the exchange: the highest
of this node's own seqs the peer confirmed holding. Two values are stored:

- `last_full_sync_ms = wall.now_ms()`, used only for staleness ([`Store::is_stale`]);
- `synced_self_seq`, the boundary for "unsynced own ops": [`Store::gc`] never
  deletes own ops with a seq above it, and [`Store::export_unsynced_local_ops`]
  returns every one of them (exported, or listed in [`crate::Export::expired`] if
  it is a `Set` older than [`crate::TOMBSTONE_TTL_MS`]). An own write made during
  the session after the peer's diff was computed is above it, so it is never
  counted as synced.

The stored boundary only grows (a later sync with a peer that confirms less does not
lower it) and is capped at the last own seq this node used (`next_seq - 1`). A store
that never synced has no boundary (every own op is unsynced) and is never stale.

`impl<W: WallClock> Store<W>` › **`pub fn inherit_full_sync(&self, at_ms: u64) -> Result<(), StoreError>`**

A store that never synced completed a round with a stale peer whose last full sync
was at `at_ms` (sub-spec 8a C1c): records that time as its own, clamped to at most
`now - STALE_MS - 1`, so the store is stale like its source (whatever the peer
claims) and never a restore source for that data. Does nothing once a full sync is
recorded. `synced_self_seq` is not touched: a stale source proves nothing about this
node's own ops.

`impl<W: WallClock> Store<W>` › **`pub fn taint_full_sync(&self, at_ms: u64) -> Result<(), StoreError>`**

This store applied ops from a stale peer whose last full sync was at `at_ms`
(sub-spec 8a C1e): lowers `last_full_sync_ms` to `at_ms` clamped to at most
`now - STALE_MS - 1`, or sets it, so the store is stale like the data it took, even
if it had a recent time. `synced_self_seq` is not touched.

`impl<W: WallClock> Store<W>` › **`pub fn refresh_full_sync_time(&self) -> Result<(), StoreError>`**

A round with a Fresh peer that is no full replica (a client, sub-spec 8a C1c):
`last_full_sync_ms = wall.now_ms()`, like [`Store::mark_full_sync`], but
`synced_self_seq` is left as it is (a Partial peer's vector proves nothing about
this node's own ops).

`impl<W: WallClock> Store<W>` › **`pub fn last_full_sync_ms(&self) -> Result<Option<u64>, StoreError>`**

Wall time of the last `mark_full_sync`, if any.

`impl<W: WallClock> Store<W>` › **`pub fn next_seq(&self) -> Result<u64, StoreError>`**

The seq the next local write will use (kept by [`Store::reset_to_empty`]).

`impl<W: WallClock> Store<W>` › **`pub fn synced_self_seq(&self) -> Result<Option<u64>, StoreError>`**

The own-seq boundary recorded by `mark_full_sync` (`None` if never synced).

`impl<W: WallClock> Store<W>` › **`pub fn __test_drop_op(&self, origin: NodeId, seq: u64) -> Result<(), StoreError>`**

Test hook simulating compaction: deletes only the `ops` row of `(origin, seq)`
(`test-hooks` feature).

`impl<W: WallClock> Store<W>` › **`pub fn __test_set_meta_u64(&self, name: &str, v: u64) -> Result<(), StoreError>`**

Test hook: overwrites a raw `meta` u64 row (`test-hooks` feature).

## `crates/mesh-store/src/tables.rs`

**Module**

redb table definitions and postcard value structs.

Value encodings:
- `meta`: `mesh`/`node` = 32 raw bytes; `next_seq`, `last_hlc`, `schema`,
  `last_full_sync_ms`, `synced_self_seq` = u64 big-endian.
- `reg`: [`RegRow`]; `set`: [`SetRow`]; `ops`: [`OpRow`]; `pending`: [`PendingRow`] (postcard).
- `vv` (highest gap-free seq), `removed` (max cutoff seq), `superseded` (superseded-at ms): u64 big-endian.
- `svc_local`: `ns \0 key` -> expiry ms (u64 big-endian, 0 = none) `++` value;
  `svc_local_count`: `ns` -> row count `++` sweep-due ms (two u64 big-endian). Node-local,
  never replicated.

**`pub(crate) const SVC_LOCAL: Def = TableDefinition::new("svc_local");`**

Node-local service entries (`meshnode:kv/local`); never replicated (see `svc_local.rs`).

**`pub(crate) mod meta`**

`meta` row names.

`pub(…)` › **`pub const SYNCED_SELF_SEQ: &str = "synced_self_seq";`**

Highest own seq a peer confirmed holding at a completed full sync (Ruling R15).

**`pub const SCHEMA_VERSION: u64 = 1;`**

The store schema this build reads and writes.

**`pub(crate) struct RegRow`**

One origin's current winner for a key (`reg` value; origin is in the key).

**`pub(crate) struct SetRow`**

Who added a set member (`set` value; origin is in the key).

**`pub(crate) struct OpRow`**

A stored op (`ops` value).

**`pub(crate) struct PendingRow`**

An op held back from merging (`pending` value). `reason`: 0 = gap, 1 = unknown
origin, 2 = skew (`DeferReason::code`).

**`pub(crate) fn create_all(tx: &WriteTransaction) -> Result<(), StoreError>`**

Creates every table (no-op for existing ones) inside `tx`.

## `crates/mesh-store/src/test_hooks.rs`

**Module**

Test-only helpers (`test-hooks` feature). Never enable in production builds.

**`pub fn set_schema(path: &Path, schema: u64) -> Result<(), StoreError>`**

Rewrites the `schema` meta row of the closed store at `path`.

## `crates/mesh-store/tests/common/mod.rs`

**Module**

Shared helpers for mesh-store integration tests.

**`pub fn key(n: u8) -> SigningKey`**

Deterministic signing key for test node `n`.

**`pub fn db_path(dir: &Path, n: u8) -> PathBuf`**

Database file used by test node `n` inside `dir`.

**`pub fn store(dir: &Path, n: u8, clock: &ManualClock) -> Store<ManualClock>`**

Opens (or creates) node `n`'s store in `dir`: mesh `[7; 32]`, key `[n; 32]`.

**`pub struct AcceptAll;`**

Accepts every op from any origin.

**`pub struct MembersOnly(pub std::collections::HashSet<NodeId>);`**

Accepts ops only from the listed origins; everything else is `UnknownOrigin`.

## `crates/mesh-store/tests/crash.rs`

**Module**

Crash safety: a hard-killed writer leaves a consistent, reopenable store.

**`fn run_child(dir: &Path) -> !`**

Child: writes forever, printing each committed seq. Never returns.

## `crates/mesh-store/tests/local.rs`

**Module**

`svc_local`: node-local, non-replicated service entries with a TTL.

## `crates/mesh-store/tests/props.rs`

**Module**

Property tests (spec §6): replicas converge regardless of delivery order, duplicates,
partial catch-ups, compaction, removal retraction (within the settle period) and
tombstone GC (live reads only, see `gc_invisible_to_live_reads`).

Writers are stores that only perform local writes (to produce signed ops); readers only
receive ops. The reference "union view" is a reader that applied every op in
`(origin, seq)` order. `PROPTEST_CASES` sets the number of cases (default 256).

**`const NSS: [&str; 2] = ["a", "ab"];`**

"ab" extends "a": catches a namespace scan bleeding into another namespace.

**`const KEYS: [&str; 4] = ["k", "k2", "kk", "l"];`**

"kk" extends "k": catches prefix / start-after mistakes in `list_keys`.

**`const MEMBERS: [&[u8]; 3] = [b"x", b"xy", b"y"];`**

"xy" extends "x": member rows `member ‖ origin` interleave.

**`const READER_BASE: u8 = 100;`**

Node ids of readers start here (writers are 1..=N).

**`const MAX_ACTIONS: usize = 16;`**

Script length bound. The brief allows up to 40; 16 keeps 10 000 cases near 15 minutes
on Windows, where every commit fsyncs (40 took 25 min). Shrunk counterexamples are
small anyway.

**`const MAX_ROUNDS: usize = 32;`**

Bound on full-exchange rounds; convergence must happen well before this.

**`enum Write`** (note)

Writers

`enum Write` › **`Ordered`**

`set_ordered(order = [order])`, a tombstone if `tomb`.

`struct Action` › **`tick: u64,`**

Milliseconds the writer's clock advances before this write (0 keeps HLC ties).

**`fn offsets_strategy(writers: usize) -> impl Strategy<Value = Vec<u64>>`**

Writer clock offsets from `T0`: all < 1 s apart, repeats give equal HLC wall times.

**`fn script_strategy(`**

N writers (offsets) and a script of local actions.

**`struct Writers`**

Writer stores (node ids `1..=n`), each with its own clock.

`impl Writers` › **`fn new(dir: &Path, offsets: &[u64]) -> Self`**

Fresh writers, writer `i` with its clock at `T0 + offsets[i]`.

`impl Writers` › **`fn run(&self, script: &[Action], first: usize) -> Vec<SignedOp>`**

Runs `script` and returns the ops in script order. `first` numbers the values.

**`fn run_writers(dir: &Path, offsets: &[u64], script: &[Action]) -> Vec<SignedOp>`**

Runs `script` on fresh writer stores (node ids `1..=offsets.len()`, each with its own
clock at `T0 + offset`) and returns the ops in script order.

**`fn in_order(ops: &[SignedOp]) -> Vec<SignedOp>`**

`ops` sorted by `(origin, seq)`.

**`enum Step`** (note)

Readers

`enum Step` › **`Op(usize),`**

Deliver `ops[i]` with `apply`.

`enum Step` › **`Pull`**

Pull at most `limit` items from a peer reader (`peer` picks it, see `peer_of`),
applying the ops with `apply_batch` if `batch`, else one `apply` each.

`enum Step` › **`Compact,`**

Advance this reader's clock by `SETTLE_MS + 1`, then `compact()`.

`enum Step` › **`Remove(usize),`**

Apply removal number `i` of the property.

`enum Step` › **`Gc,`**

`gc()` (clocks are advanced by the property, not here).

`struct ScheduleSpec` › **`subset: bool,`**

Deliver only a random prefix of the permutation (the rest arrives by pulls).

**`fn schedule_strategy(n_ops: usize, spec: ScheduleSpec) -> impl Strategy<Value = Vec<Step>>`**

A reader's delivery sequence: a random permutation of `0..n_ops` (or a prefix of one)
with up to 20 % duplicates, interleaved with pulls, compactions, removals and GCs at
random positions.

**`fn peer_of(r: usize, peer: usize, m: usize) -> usize`**

The peer that reader `r` of `m` pulls from for `Step::Pull { peer }` (never `r`).

**`fn feed(to: &S, items: Vec<SyncItem>, advertised: &VersionVector, batch: bool)`**

Applies catch-up items in order: `Covered` → `apply_covered` (bounded by the sender's
`advertised` vector); `Op` → `apply`, or, if `batch`, each run of consecutive ops in
one `apply_batch` (the two exchange modes of the sync session).

**`fn pull(to: &S, from: &S, limit: usize, batch: bool) -> usize`**

One catch-up of `to` from `from`, at most `limit` items. Returns how many moved.

**`fn full_exchange(rs: &[&S]) -> bool`**

Pulls between every ordered pair until a round transfers nothing, then retries
`pending` everywhere. Returns false if that did not settle within `MAX_ROUNDS`.
Alternates the batched and per-op exchange modes between pairs and rounds.

**`fn run_schedules(`**

Runs the readers' schedules interleaved (step `i` of every reader, then step `i + 1`).
`remove(r, i)` performs removal `i` on reader `r`. Returns the number of keys GC'd.

**`struct Dump`**

Everything a client can read for the generated namespaces, keys, sets and members,
plus the version vector and the number of held-back ops.

**`struct KeyRead`**

`get_entry` and `get` of one generated key.

**`fn reference(dir: &Path, ops: &[SignedOp], finish: impl FnOnce(&S)) -> Dump`**

The reference union view: a fresh reader applying `ops` in `(origin, seq)` order, then
`finish` (e.g. a removal).

**`fn reference_at(dir: &Path, now: u64, ops: &[SignedOp], finish: impl FnOnce(&S)) -> Dump`**

[`reference`] with the reference store's clock at `now`.

**`type ConvergenceCase = (Vec<u64>, Vec<Action>, Vec<Vec<Step>>);`** (note)

Properties

**`type RetractionCase = (Vec<u64>, Vec<Action>, u64, Option<u64>, Vec<Vec<Step>>);`**

Script, removed origin X = writer 1, cutoff `c`, optional raised cutoff `c2 > c`, and
two readers' schedules (each with both removals placed). Reader 0 is delivered every
op, reader 1 a random part (the rest arrives by catch-up from reader 0).

**`fn convergence((offsets, script, schedules) in convergence_strategy())`**

Readers given the ops (all of them, or a random part) in different orders, with
duplicates and partial catch-ups from each other, end equal to the union view
after a full exchange.

**`fn compaction_invisible((offsets, script, compacting, catching_up) in compaction_strategy())`**

Compacting at random points (clock advanced past SETTLE each time) never changes
what a reader that saw every op reads, nor what a peer catching up from it reads.

**`fn retraction_deterministic((offsets, script, c, c2, schedules) in retraction_strategy())`**

A removal of origin X with cutoff `c` (and optionally a raised cutoff `c2`) placed
anywhere in each reader's delivery sequence gives the same reads as applying every
op first and the effective (max) cutoff last. No clock advance: within SETTLE.

**`enum SyncMode`** (note)

Tombstone GC

**`enum SyncMode`**

How a reader of the GC property records full syncs.

`enum SyncMode` › **`Never,`**

Never calls `mark_full_sync` (never stale; it has no own ops, so GC is not blocked).

`enum SyncMode` › **`Early,`**

Marks right after the phase-1 exchange: stale after the clock jump, so its GCs are
no-ops, and it is excluded from the comparison (a stale store must re-bootstrap).

`enum SyncMode` › **`Fresh,`**

Marks after the clock jump, as if a periodic full sync had just completed.

**`type GcCase = (`**

Script A (old ops, at `T0`), the number of A's trailing ops that arrive late, script B
(new ops, after the clock jump), one sync mode per reader, phase-1 schedules over the
on-time ops of A, and phase-2 schedules over `late ++ B` (with GCs).

**`fn late_action_strategy() -> impl Strategy<Value = Action>`**

A tombstone (plain or ordered) or a set add by writer 0: what an offline device
delivers late. Late *values* are left out on purpose: a value older than the TTL that
arrives after a replica GC'd the key's (newer) tombstone wins there and loses where the
tombstone is still held, a limit of HLC-ordered GC that R14 does not address (see the
final-fix report).

**`fn gc_schedules(`**

Phase schedules for `m` readers over `n` ops: reader 0 gets every op, so nothing is
lost for good; the others a random part.

**`fn gc_strategy() -> impl Strategy<Value = GcCase>`**

Script A ends with 1..=3 plain deletes by writer 1 (after a clock tick, so they tend to
win), then writer 0's late-candidate tail: every case has old plain tombstones, so
GC fires in most cases.

**`fn live(mut d: Dump) -> Dump`**

`d` reduced to what a client sees through live reads: a tombstoned key and a GC'd key
both read as absent, so `get_entry` results without a value are dropped.

**`fn gc_case(case: GcCase) -> Result<usize, TestCaseError>`**

Runs one GC case; returns the number of keys GC'd by all readers.

Timeline: script A is written at `T0`. Its trailing `late` ops (an offline writer's
tombstones and set adds) are held back; readers get the rest (random parts, partial
pulls) and then do a full exchange, so every reader holds every on-time op (this
models "every non-stale replica full-synced after the op arrived"; without it a
replica can keep a value whose tombstone only reached replicas that GC'd it, the
accepted limit in the spec). All clocks then jump by `TOMBSTONE_TTL_MS + 10 s`; readers
record full syncs per their `SyncMode`. Phase 2 delivers the late ops and script B (new
writes) in random parts, with partial pulls and `gc()` calls interleaved; a final full
exchange follows.

Compared: each non-stale reader's live reads (`get`, `get_entry` of live keys,
`list_keys`, `set_members`, `set_contains`), version vector and pending count against
a reference that applied every op of A and B in `(origin, seq)` order and never GC'd.
Tombstone entries are not compared: GC removes them by design.

**`fn mark_synced(s: &S)`**

Records a completed full sync on a reader (readers write nothing of their own).

**`fn gc_invisible_to_live_reads()`**

Random `gc()` calls (after the clocks passed the TTL) are invisible to the live reads
of non-stale readers after a final exchange (see `gc_case`). Run with an explicit
runner so the test can also check that GC deleted keys across the cases (non-vacuity).

## `crates/mesh-store/tests/rules.rs`

**Module**

One test per store rule.

**`const DAY_MS: u64 = 86_400_000;`** (note)

Remote apply (Task 4)

**`fn hand_op(n: u8, seq: u64, hlc_ms: u64, key_: &str, value: &[u8]) -> SignedOp`**

A `Set` op signed by test node `n`, built by hand (for equivocation / gaps).

**`struct MembersFromStore;`**

Admits an origin only if `_mesh/members` contains it (read through the view).

**`struct ListingAcceptor;`**

Admits node 1 always; others only if listed by `view.set_members("_mesh", "members")`
and `view.list_keys("_mesh", "open/")` holds `open/now`.

**`fn feed(to: &Store<ManualClock>, from: &Store<ManualClock>, items: Vec<SyncItem>)`**

Feeds `items` (from `from.diff_since`) into `to`; `from`'s vector is the advertised one.

**`fn reapply(to: &Store<ManualClock>, items: Vec<SyncItem>)`**

Re-applies exported items (ops with `apply`, markers with `apply_covered`).

**`fn batch_dump(s: &Store<ManualClock>) -> impl PartialEq + std::fmt::Debug`**

Everything readable about the keys / sets used by `apply_batch_equals_sequential_apply`.

**`fn exempt_ops(x: &Store<ManualClock>) -> Vec<SignedOp>`**

Origin 1 writes 4 filler ops, then a removal record for node 3 (seq 5) and `n/k` (seq 6).

## `crates/mesh-store/tests/scope.rs`

**Module**

Partial replication in the store (sub-spec 8a §3): scoped catch-up diffs and the
refusal of out-of-scope local writes.

**`fn shape(items: &[SyncItem]) -> Vec<(u64, u64)>`**

Seqs of the ops in `items`, with covered markers as `(0, upto)`.

**`fn remote_ops_unaffected_by_scope()`**

The store does not filter remote ops by scope: the sync session decides what a
partial node asks for and receives. A remote op in another namespace still applies.

**`fn page_through(`**

Concatenates every page of a scoped diff, raising `theirs` from each page as a peer
would (an op raises its seq, a marker its `upto`).

**`fn reach(items: &[SyncItem], origin: mesh_proto::NodeId) -> (Vec<u64>, u64)`**

The seqs of `origin` that `items` deliver as ops, and the highest seq they reach.
