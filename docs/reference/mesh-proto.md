# mesh-proto: code reference

The source comments of this area, moved here when comments were removed from the code
(2026-12-13). Each entry names the declaration or line the comment was attached to.

## `crates/mesh-proto/src/httpfwd.rs`

**Module**

`httpfwd/1` request-forwarding messages (one request frame, one response frame per stream).

**`pub const PING_SERVICE: &str = "_ping";`**

Reserved service name answered by every node (204) without consulting its services; not a
valid user service name (see `valid_service_name`).

**`pub fn is_hop_by_hop(name: &str) -> bool`**

Case-insensitive: headers that must not be forwarded in either direction.

**`fn valid_token(s: &str) -> bool`**

RFC 9110 token: one or more `tchar`.

**`pub struct ForwardRequest`**

Deserialization validates limits.

**`pub struct ForwardResponse`**

Deserialization validates limits.

## `crates/mesh-proto/src/ids.rs`

**Module**

Node / mesh identifiers.

`impl NodeId` › **`pub fn short(&self) -> String`**

First 10 lowercase hex chars of the id.

**`pub struct NodeAddrBytes(pub Vec<u8>);`**

Opaque serialized transport address of a node.

## `crates/mesh-proto/src/join.rs`

**Module**

`join/1` protocol messages and the mesh genesis.

**`pub struct MeshGenesis`**

Founding record of a mesh; its hash is the [`MeshId`].

**`pub struct MemberInfo`**

Self-reported member details. Deserialization validates limits.

**`pub struct JoinRequest`**

`info` is validated by its own deserialization, so decoding a request enforces its limits.

**`pub enum JoinResponse`**

Deserialization validates limits.

## `crates/mesh-proto/src/lib.rs`

**Module**

Wire/data types for the Meshnode mesh: ids, signed ops, sync messages, invite tickets.

**`pub const FORMAT_VERSION: u8 = 1;`**

Format version byte prefixed to every top-level encoded message.

**`pub fn encode<T: Serialize>(v: &T) -> Vec<u8>`**

Version byte followed by postcard.

**`pub fn decode<T: DeserializeOwned>(b: &[u8]) -> Result<T, ProtoError>`**

Inverse of [`encode`]. Any `SignedOp` inside is validated (limits, no NUL).

**`pub fn encode_raw<T: Serialize>(v: &T) -> Vec<u8>`**

Plain postcard, no version byte (the encoding of `_mesh` values).

**`pub fn decode_raw<T: DeserializeOwned>(b: &[u8]) -> Result<T, ProtoError>`**

Inverse of [`encode_raw`], with the same validation as [`decode`].

## `crates/mesh-proto/src/op.rs`

**Module**

Signed replication operations.

**`pub(crate) fn take_stashed_error() -> Option<ProtoError>`**

Takes the validation error recorded by the last failed `SignedOp` deserialization on this thread.

**`pub(crate) fn stash_error(e: ProtoError) -> String`**

Records `e` for [`take_stashed_error`] and returns its message for the serde error.

**`pub struct SignedOp`**

An op plus Ed25519 signature by `body.origin`. Deserialization validates the body.

`impl SignedOp` › **`pub fn sign(body: OpBody, key: &SigningKey) -> SignedOp`**

Signs `body`. (Serializing an `OpBody` cannot fail; a zero signature would fail verify.)

## `crates/mesh-proto/src/service.rs`

**Module**

Service manifests stored in `_mesh` (`service/<name>`), raw postcard.

**`pub fn valid_service_name(s: &str) -> bool`**

`[a-z0-9-]{1,32}`.

**`pub enum ServiceKind`**

Content hashes are iroh-blobs hashes.

**`pub struct ServiceManifest`**

Deserialization validates limits.

`pub struct ServiceManifest` › **`pub outbound: Vec<String>,`**

`host:port` entries the service may connect to.

## `crates/mesh-proto/src/sync.rs`

**Module**

Sync protocol messages.

**`pub enum Scope`**

Which namespaces a sync peer replicates.

`pub enum Scope` › **`Full,`**

Everything (a full node).

`pub enum Scope` › **`Partial(Vec<String>),`**

Only the listed namespaces.

`impl Scope` › **`pub fn client() -> Scope`**

The scope of a mesh client: only the `_mesh` namespace.

`impl Scope` › **`pub fn admits(&self, ns: &str) -> bool`**

Whether namespace `ns` is replicated under this scope.

**`pub enum Freshness`**

How recent a sync peer's data is, announced in `Hello` (spec §7, sub-spec 8a C1b).

`pub enum Freshness` › **`Fresh,`**

A full sync within the staleness window: a source a stale node may restore from.

`pub enum Freshness` › **`Stale { since_ms: u64 },`**

No full sync for longer than the staleness window (its last one at `since_ms`), or
re-bootstrapping. Never a restore source.

`pub enum Freshness` › **`Empty,`**

Has never completed a full sync (a new store): nothing to restore from, and nothing
that could resurrect data either.

`pub enum SyncMsg` › **`freshness: Freshness,`**

Whether the sender's data can be trusted as recent (spec §7, sub-spec 8a C1b).

`pub enum SyncMsg` › **`Advertise`**

The sender now holds `vv` (it only grows): raises the bound the receiver checks
`Covered` markers against, without starting a round. Sent in live mode before a
marker above what the sender's `Hello` announced.

**`pub fn batch_ops(ops: Vec<SignedOp>) -> Vec<SyncMsg>`**

Splits ops into `SyncMsg::Ops` batches of at most 256 ops and 1 MiB (sum of encoded op sizes).
A single op larger than 1 MiB still gets its own batch.

## `crates/mesh-proto/src/ticket.rs`

**Module**

Invite tickets: `"mesh1"` + lower-case base32 of `1 || postcard(ticket) || crc32_be`.

## `crates/mesh-proto/src/version.rs`

**Module**

The `meshnode/version` probe's payload: what a node runs, readable by every version.

The ALPN is deliberately unversioned and frozen; the payload is JSON so later versions can
add fields without breaking older readers (unknown fields are ignored).

**`pub const ALPN_VERSION: &[u8] = b"meshnode/version";`**

Frozen: never bumped. Future changes add JSON fields instead.

**`pub const VERSION_MAX_BYTES: usize = 4 * 1024;`**

The largest `PeerVersion` JSON a probe reads.

**`pub struct PeerVersion`**

A node's product version, the version of each wire protocol it speaks and its store schema.

`pub struct PeerVersion` › **`pub product: String,`**

The product version (e.g. "0.1.0").

`pub struct PeerVersion` › **`pub protocols: BTreeMap<String, u32>,`**

Protocol name ("sync", "join", "httpfwd") to the `/N` of its ALPN.

`pub struct PeerVersion` › **`pub store_schema: u64,`**

The store's `SCHEMA_VERSION`.

`impl PeerVersion` › **`pub fn compatible_with(&self, other: &PeerVersion) -> bool`**

Whether two nodes can sync: the same `sync` protocol and the same store schema.

`impl PeerVersion` › **`pub fn from_json(b: &[u8]) -> Result<PeerVersion, ProtoError>`**

Decodes a probe reply, refusing one over [`VERSION_MAX_BYTES`].

**`pub fn alpn_version(alpn: &[u8]) -> u32`**

The `/N` at the end of a versioned ALPN (`meshnode/sync/1` → 1); 0 if it has none.
