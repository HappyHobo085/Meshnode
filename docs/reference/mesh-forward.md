# mesh-forward: code reference

The source comments of this area, moved here when comments were removed from the code
(2026-12-13). Each entry names the declaration or line the comment was attached to.

## `crates/mesh-forward/Cargo.toml`

**`[dependencies]`** (note)

Placement, manifest reads and remote `httpfwd` forwarding, without the WASM runtime, the
services crate or an HTTP server: what a thin client links. `tests/no_runtime_deps.rs`
keeps it that way.

**`test-hooks = []`** (note)

Test-only helpers: forward and connection counters, host order override.

## `crates/mesh-forward/src/frame.rs`

**Module**

Conversion between `http` messages and `httpfwd` frames (spec §3.2), and one exchange on
a stream.

**`pub enum FrameConvError`**

A received `httpfwd` frame does not make a valid `http` request or response.

**`pub enum Unframeable`**

A request that cannot be put in an `httpfwd` frame; answered with [`Unframeable::status`]
instead of being forwarded.

**`pub fn copy_headers(`**

Appends `headers` to `map`, skipping hop-by-hop ones.

**`pub fn frame_headers(headers: &http::HeaderMap) -> Vec<(String, Vec<u8>)>`**

`headers` as frame headers, without hop-by-hop ones.

**`pub(crate) async fn exchange(`**

Sends one request frame on a new stream and reads the response frame (at most
`HTTPFWD_MAX_FRAME`; a larger length prefix fails at once).

**`pub(crate) fn encode_request(name: &str, req: Request<Bytes>) -> Result<Vec<u8>, Unframeable>`**

The whole `httpfwd` frame (length prefix included) for `req`, without hop-by-hop
headers.

**`pub(crate) fn to_response(fr: ForwardResponse) -> Result<Response<Bytes>, ForwardError>`**

The response a frame describes, without hop-by-hop headers.

## `crates/mesh-forward/src/lib.rs`

**Module**

Meshnode forwarding without a runtime: which hosts run a service (placement), how
manifests are read from `_mesh`, and the client side of `httpfwd` (a connection cache,
RTT-ranked failover, frame conversion). The services and gateway crates build on it; a
thin client uses [`RemoteForwarder`] alone.

## `crates/mesh-forward/src/placement.rs`

**Module**

Which hosts run a service (spec §5.1), and where manifests live in `_mesh`.

**`pub fn manifest_key(name: &str) -> String`**

`_mesh` register holding the manifest of `name`.

**`pub async fn read_manifest(node: &NodeHandle, name: &str) -> Option<ServiceManifest>`**

The live manifest of `name` as `node` sees it: `None` if it is undeployed (or never
deployed), or cannot be read (logged).

**`pub(crate) async fn fetch_manifest(`**

Like [`read_manifest`], but tells undeployed (`Ok(None)`) from unreadable (`Err`, logged).

**`pub async fn list_manifests(node: &NodeHandle) -> Vec<ServiceManifest>`**

Every readable manifest as `node` sees `_mesh`, sorted by service name. Unreadable ones
are skipped (logged); a store error ends the listing with what was read.

**`pub fn placed(m: &ServiceManifest, node: &NodeHandle) -> bool`**

Whether `node` runs `m`: it must be an effective host, then match the placement
(`AllHosts`; its own `info/<me>` tags intersect `Tags`; it is listed in `Nodes`).

**`pub fn placed_hosts(m: &ServiceManifest, node: &NodeHandle) -> Vec<NodeId>`**

Every effective host that `m`'s placement selects, as `node` sees the membership.
Empty means no host runs the service (a warning for the UI).

**`pub fn placed_among(m: &ServiceManifest, me: NodeId, members: &[MemberStatus]) -> bool`**

[`placed`] over an explicit membership snapshot.

**`pub fn hosts_among(m: &ServiceManifest, members: &[MemberStatus]) -> Vec<NodeId>`**

[`placed_hosts`] over an explicit membership snapshot.

## `crates/mesh-forward/src/remote.rs`

**Module**

The client side of `httpfwd` (spec §3.3): forward a request to the best placed host, over
cached connections, trying the next host when one cannot serve it.

**`const MAX_ATTEMPTS: usize = 3;`**

Hosts tried per request.

**`const MAX_FORWARDS: usize = 64;`**

Forwards in flight on one forwarder at once.

**`const CONNECT_CAP: Duration = Duration::from_secs(5);`**

Longest the connect phase of one attempt may take: a host listed online that no longer
answers is left for the next one, whatever the attempt's own limit (ruling R15 M6).

**`const DROPPED: VarInt = VarInt::from_u32(0);`**

Close code for a cached connection dropped after an error.

**`const RETRYABLE: [&str; 3] = [`**

`503` bodies after which the next host is tried.

**`pub enum ForwardError`**

Why [`RemoteForwarder::forward`] gave no answer, or why one attempt to one host failed
(the attempt errors are logged, and the next host is tried).

`forward` itself returns only [`NoHost`](Self::NoHost), [`Timeout`](Self::Timeout),
[`NotDeployed`](Self::NotDeployed) and [`Unframeable`](Self::Unframeable).

`pub enum ForwardError` › **`NoHost,`**

No host could serve the service: none is placed and online, the manifest is
unreadable, or no attempt timed out after reaching its host (each failed to
connect, failed on the stream, or got a retryable `503`).

`pub enum ForwardError` › **`NotDeployed,`**

The service has no manifest (undeployed).

`pub enum ForwardError` › **`Unframeable(#[from] Unframeable),`**

The request cannot be put in an `httpfwd` frame.

`pub enum ForwardError` › **`ConnectTimeout(u64),`**

Connecting took the attempt's connect limit (milliseconds: at most 5 s, less if
the attempt's whole limit is shorter): counted as a failure to connect, not as a
timeout.

`pub enum ForwardError` › **`Timeout(u64),`**

An attempt reached its host and got no answer within its limit (milliseconds).
From `forward`: every host was tried, and at least one of them timed out so
(ruling R11; the others failed in any way).

**`pub struct RemoteForwarder`**

Forwards requests over `httpfwd` to the hosts a service is placed on. Cheap to clone;
clones share the connection cache and the forwarding limit. It never serves a request
itself, and needs nothing but a node handle.

`struct Inner` › **`conns: Mutex<HashMap<NodeId, Connection>>,`**

One connection per peer, dropped (and closed) after an error.

`struct Inner` › **`attempts: AtomicU64,`**

Forward attempts made (test hook).

`struct Inner` › **`connects: AtomicU64,`**

Connections opened (test hook).

`struct Inner` › **`first: Mutex<Vec<NodeId>>,`**

Hosts tried first, in this order (test hook).

`struct Inner` › **`hang: Mutex<Vec<NodeId>>,`**

Hosts whose connect never completes (test hook).

`impl RemoteForwarder` › **`pub async fn forward(`**

Forwards `req` for `service` to an online effective host its placement selects (this
node excluded), nearest first, trying up to three. Each attempt gets the manifest's
`request_timeout_ms` plus `slack` (connecting at most 5 s of it), and a host that
fails, or answers one of the retryable `503`s (not placed there, not yet
replicated, re-bootstrapping), is followed by the next. Returns the first other answer, whatever its status. When no
host answered: [`ForwardError::Timeout`] if some attempt reached its host and timed
out, else [`ForwardError::NoHost`].

`impl RemoteForwarder` › **`pub fn attempts(&self) -> u64`**

Forward attempts this forwarder has made.

`impl RemoteForwarder` › **`pub fn connects(&self) -> u64`**

`httpfwd` connections this forwarder has opened.

`impl RemoteForwarder` › **`pub fn try_first(&self, ids: Vec<NodeId>)`**

Tries the candidates among `ids` first, in this order, instead of by RTT.

`impl RemoteForwarder` › **`pub fn hang_connect_to(&self, ids: Vec<NodeId>)`**

Connecting to any of `ids` hangs from now on (a host listed online that no longer
answers).

`impl Inner` › **`fn candidates(&self, m: &ServiceManifest) -> Vec<NodeId>`**

Online effective hosts the placement selects, except this node, by recent RTT
(unknown RTT last).

`impl Inner` › **`async fn attempt(`**

One request to `peer` over a cached or new connection, within `limit`, of which
connecting may take at most [`CONNECT_CAP`]. On any error the connection is closed
and dropped from the cache.

**`pub enum PingError`**

Why a `_ping` failed.

`pub enum PingError` › **`Timeout(u64),`**

No answer within the limit (milliseconds).

`pub enum PingError` › **`Status(u16),`**

The peer answered something other than `204`.

`pub enum PingError` › **`Frame(String),`**

The request or response frame, or the stream, failed.

**`pub struct PingTiming`**

Where the time of a successful [`ping`] went.

`pub struct PingTiming` › **`pub connect: Duration,`**

Dialling the peer.

`pub struct PingTiming` › **`pub exchange: Duration,`**

Request out, response back, on the new connection.

`pub struct PingTiming` › **`pub total: Duration,`**

Both.

**`struct CloseOnDrop(Connection);`**

Closes its connection when dropped, whichever way the ping ends (or is cancelled).

**`pub async fn ping(`**

Sends one `_ping` `httpfwd` request straight to `peer` on a fresh connection (the cold
path), within `limit` in all, and reports the connect and exchange times. The peer
answers `204` without consulting its services, whatever its state. Uses the
forwarder's frame helpers but not its connection cache or its host selection.

## `crates/mesh-forward/tests/no_runtime_deps.rs`

**Module**

`mesh-forward` is what the thin client links: it must not pull in the WASM runtime, the
services crate, or the HTTP server stack.
