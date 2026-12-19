# mesh-client: code reference

The source comments of this area, moved here when comments were removed from the code
(2026-12-13). Each entry names the declaration or line the comment was attached to.

## `crates/mesh-client/Cargo.toml`

**`[dependencies]`** (note)

The Meshnode SDK for apps (sub-spec 8a §4): a client-role node that replicates `_mesh`
only and forwards requests to the mesh's hosts. No WASM runtime, services, gateway or
blob fetching: `tests/no_runtime_deps.rs` keeps it that way.

**`test-hooks = ["mesh-forward/test-hooks"]`** (note)

Test-only helpers: loopback-only client nodes with fast timings, host order override,
forward attempt counter.

**`[dev-dependencies]`** (note)

In-process hosts for the tests (mesh-core + mesh-services + the gateway's `httpfwd`
handler). Dev-only: they do not reach the library's dependency tree.

## `crates/mesh-client/examples/fetch.rs`

**Module**

Fetches one page from a mesh service through a client node.

```text
fetch join <dir> <ticket> <service> <path>   # join with a client invite, then fetch
fetch open <dir> <service> <path>            # reuse the client joined in <dir>
```

Prints the status line, the headers and the body; exits non-zero on an error.

**`const WAIT: Duration = Duration::from_secs(30);`**

How long to wait for the service to show up in a fresh replica.

## `crates/mesh-client/src/client.rs`

**Module**

[`MeshClient`]: join or open, request, inspect, invite, remove, shut down.

**`const KEY_FILE: &str = "node.key";`**

The node identity file a joined directory holds.

**`const LOCK_FILE: &str = "client.lock";`**

One client per data directory: held (an exclusive OS file lock) while it is open.

**`const MAX_BODY: usize = 16 * 1024 * 1024;`**

Largest request body sent; a larger one gets a local `413`.

**`const ATTEMPT_SLACK: Duration = Duration::from_secs(5);`**

Added to the service's own `request_timeout_ms` for each attempt (as the gateway does).

**`pub struct ClientOptions`**

How a client presents itself, and how long a request may take.

`pub struct ClientOptions` › **`pub name: String,`**

The member name others see.

`pub struct ClientOptions` › **`pub platform: String,`**

The platform others see (`"android"`, `"windows"`, ...).

`pub struct ClientOptions` › **`pub request_timeout: Duration,`**

Bound on a whole [`MeshClient::request`] call, every attempt included (30 s by
default); past it the call fails with [`ClientError::Timeout`].

**`pub struct ClientStatus`**

A snapshot of the client's state.

`pub struct ClientStatus` › **`pub mesh: String,`**

The mesh id, in hex.

`pub struct ClientStatus` › **`pub id: String,`**

This client's node id, in hex.

`pub struct ClientStatus` › **`pub online_hosts: usize,`**

Hosts this client has a live session with.

`pub struct ClientStatus` › **`pub first_sync_done: bool,`**

A sync round has completed since this client started.

`pub struct ClientStatus` › **`pub removed: bool,`**

This client has been removed from the mesh.

**`pub struct Member`**

A mesh member, as this client sees it.

`pub struct Member` › **`pub name: String,`**

Empty until the member's info has replicated.

`pub struct Member` › **`pub platform: String,`**

Empty until the member's info has replicated.

`pub struct Member` › **`pub online: bool,`**

A session runs with it (always true for this client itself).

`pub struct Member` › **`pub rtt_ms: Option<u64>,`**

Recent round-trip time, when known.

**`pub struct ServiceInfo`**

A deployed service.

`pub struct ServiceInfo` › **`pub kind: String,`**

`"wasm"` or `"static"`.

`pub struct ServiceInfo` › **`pub hosts: Vec<String>,`**

Node ids (hex) of the hosts its placement selects, online or not; empty when no
host runs it.

**`pub struct MeshClient`**

A client-role member of a mesh. See the crate docs.

Call [`MeshClient::shutdown`] to stop it. Dropping it stops it too, in the background,
on the Tokio runtime it was started on (from any thread, one without a runtime
included): the directory stays locked until the node has let go of it, so reopening it
meanwhile is refused with [`ClientError::AlreadyOpen`]. Only `shutdown` guarantees an
immediate reopen.

`pub struct MeshClient` › **`owned: Option<Owned>,`**

`None` only once shut down or dropped.

**`struct Owned`**

What holds the data directory, torn down in order.

`struct Owned` › **`lock: File,`**

Released last, once the node has let go of the directory.

`struct Owned` › **`rt: Handle,`**

The runtime the client started on (its node's I/O lives there): a drop tears down
on it, whatever thread the drop happens on (ruling R16).

**`enum Net`**

How the client's node reaches the network.

`enum Net` › **`Normal,`**

Relays, discovery, every interface: the real thing.

`enum Net` › **`LoopbackForTest,`**

Loopback only, no relay or discovery, fast timings (tests).

`impl MeshClient` › **`pub async fn join(`**

Joins the mesh of a client invite `ticket`, keeping the new identity in `dir`
(created if needed). Fails with [`ClientError::InvalidTicket`] for a ticket that is
unreadable or not for the client role (before touching `dir`), or that the inviter
refuses; [`ClientError::AlreadyJoined`] if `dir` holds a joined node (a `node.key`
alone, left by an interrupted or failed join, is reused: retrying with the same
ticket is how such a join completes);
[`ClientError::AlreadyOpen`] if another client has `dir` open;
[`ClientError::NoHost`] if the inviter cannot be reached.

Returns once joined; the first sync completes in the background
([`ClientStatus::first_sync_done`]).

`impl MeshClient` › **`pub async fn open(dir: &Path, opts: ClientOptions) -> Result<MeshClient, ClientError>`**

Opens the client joined earlier in `dir`: [`ClientError::NotJoined`] if there is
none (a host's data directory included), [`ClientError::AlreadyOpen`] if another
client has it open.

A client re-invited as a host while running (role upgrade) is out of scope for
sub-spec 8a; once its role has changed, `open` refuses its directory.

`impl MeshClient` › **`pub async fn join_for_test(`**

[`MeshClient::join`] on loopback only, without relay or discovery, with fast
timings (in-process tests).

`impl MeshClient` › **`pub async fn open_for_test(dir: &Path, opts: ClientOptions) -> Result<MeshClient, ClientError>`**

[`MeshClient::open`] as [`MeshClient::join_for_test`] joins.

`impl MeshClient` › **`async fn start(node: Node, opts: &ClientOptions, lock: File) -> MeshClient`**

Runs inside a Tokio runtime (an async fn), whose handle it keeps for the teardown.

`impl MeshClient` › **`pub async fn request(`**

Sends `req` to `service` on the nearest online host that runs it, trying the next
on failure (up to three hosts), within [`ClientOptions::request_timeout`]. The
method, path and query, headers (hop-by-hop ones dropped) and body are forwarded;
the URI's scheme and authority are not.

The host's response is returned as it is, `4xx` and `5xx` included. Answered
locally: `400` for a request whose path does not start with `/`, `413` for a body
over 16 MiB, and `431`/`414` for headers or a path too large to forward.

`impl MeshClient` › **`pub fn members(&self) -> Vec<Member>`**

Every member, this client included.

`impl MeshClient` › **`pub fn services(&self) -> Vec<ServiceInfo>`**

Every deployed service, by name, with the hosts its placement selects.

`impl MeshClient` › **`pub fn subscribe(&self) -> tokio::sync::broadcast::Receiver<ClientEvent>`**

Membership, service, removal and online/offline events from now on.

`impl MeshClient` › **`pub async fn invite(&self, role: Role, ttl: Duration) -> Result<String, ClientError>`**

Issues a single-use invite ticket for `role`, valid for `ttl` (any member may
invite). The new member joins through this client, so it must be running then.

`impl MeshClient` › **`pub async fn remove(&self, id: NodeId) -> Result<(), ClientError>`**

Removes member `id` from the mesh (any member may; the last host cannot be).

`impl MeshClient` › **`pub async fn shutdown(mut self)`**

Stops the client and releases its directory, which can be opened again once this
returns.

`impl MeshClient` › **`pub fn try_first(&self, ids: Vec<NodeId>)`**

Tries the hosts among `ids` first, in this order, instead of by RTT.

`impl MeshClient` › **`pub fn attempts(&self) -> u64`**

Forward attempts made so far.

**`fn node_config(dir: &Path, opts: &ClientOptions, net: Net) -> NodeConfig`**

A client node: never a gateway, never `httpfwd`, never services.

**`fn lock_dir(dir: &Path) -> Result<File, ClientError>`**

Takes `<dir>/client.lock` without waiting.

**`fn local(code: StatusCode) -> Response<Bytes>`**

A response made here, not by a host.

## `crates/mesh-client/src/error.rs`

**Module**

What a [`crate::MeshClient`] call can fail with.

**`pub enum ClientError`**

Why a [`crate::MeshClient`] call failed. A host's own answer, `4xx`/`5xx` included, is
never an error: [`crate::MeshClient::request`] returns it as a response.

`pub enum ClientError` › **`InvalidTicket,`**

The ticket is not a valid client invite: unreadable, for another role, expired,
already used, or refused by the inviter.

`pub enum ClientError` › **`AlreadyJoined,`**

`join` into a directory that already holds a joined node (`mesh.json`).

`pub enum ClientError` › **`NotJoined,`**

`open` on a directory that holds no joined client (none, or a host's).

`pub enum ClientError` › **`AlreadyOpen,`**

Another client (in this process or another, or one dropped and still stopping),
or another node, has this directory open.

`pub enum ClientError` › **`Removed,`**

This client has been removed from the mesh; every call fails so from now on.

`pub enum ClientError` › **`NoHost,`**

No host could be reached: none runs the service and is online, the service is not
deployed, or every attempt failed to connect (or got a retryable `503`). For
`join`: the inviter could not be reached.

`pub enum ClientError` › **`Timeout,`**

A host was reached but did not answer in time, or the request took longer than
[`crate::ClientOptions::request_timeout`].

`impl ClientError` › **`pub(crate) fn node(e: NodeError) -> ClientError`**

A node error from `invite`, `remove`, `open` and the like.

`impl ClientError` › **`pub(crate) fn join(e: NodeError) -> ClientError`**

A node error from `join`.

## `crates/mesh-client/src/events.rs`

**Module**

What a client tells its subscribers, and the task that derives it from the node's events
and store changes.

**`pub enum ClientEvent`**

Events published to [`crate::MeshClient::subscribe`] receivers.

`pub enum ClientEvent` › **`MembersChanged,`**

The membership or a member's link (online, RTT) changed: read `members()` again.

`pub enum ClientEvent` › **`ServicesChanged,`**

A service was deployed, changed or undeployed, or the hosts that may run one
changed: read `services()` again.

`pub enum ClientEvent` › **`Removed,`**

This client was removed from the mesh. Sent once; every call fails with
[`crate::ClientError::Removed`] from now on.

`pub enum ClientEvent` › **`Online,`**

At least one host is online again (after none was, or at start).

`pub enum ClientEvent` › **`Offline,`**

No host is online any more.

**`const MANIFEST_PREFIX: &str = "service/";`**

`_mesh` registers holding service manifests.

**`pub(crate) struct Shared`**

State shared by the client and its event task.

`pub(…)` › **`manifests: Mutex<Vec<ServiceManifest>>,`**

Every readable manifest, as of the last refresh (the sync `services()` reads it).

`impl Shared` › **`pub(crate) fn is_removed(&self, node: &NodeHandle) -> bool`**

Whether this client has been removed, from the flag or the node's status (sending
`Removed` the first time it is seen).

**`pub(crate) fn online_hosts(node: &NodeHandle) -> usize`**

Online effective hosts other than this node.

**`pub(crate) struct Receivers`**

The node's receivers, taken before the first manifest read so no change is missed.

**`pub(crate) async fn run(node: NodeHandle, shared: Arc<Shared>, rx: Receivers)`**

Runs until the node's channels close (or the task is aborted at shutdown).

## `crates/mesh-client/src/lib.rs`

**Module**

`mesh-client`: the Meshnode SDK for apps (sub-spec 8a §4).

A [`MeshClient`] is a client-role mesh member: it keeps its identity in a data
directory, replicates only the membership namespace (`_mesh`), and sends HTTP requests
to the services that the mesh's hosts run, over `httpfwd`, nearest online host first.
It never runs services, never serves `httpfwd`, never opens a gateway and never fetches
blobs. See the README for a walk-through.

**`pub use mesh_proto::{NodeId, Role};`**

Types in this crate's API.

## `crates/mesh-client/tests/client.rs`

**Module**

`mesh-client` against in-process hosts (sub-spec 8a §6.3). The hosts are mesh-core nodes
running `Services` and serving `httpfwd` with the gateway's handler; the client side
uses only the SDK (its loopback-only test constructors aside).

**`const T: Duration = Duration::from_secs(30);`**

Limit for any single wait.

**`async fn wait_until<F: FnMut() -> bool>(what: &str, mut cond: F)`** (note)

------------------------------------------------------------------------ harness

**`async fn warm_cache() -> CodeCache`**

A code cache shared by every test in this process, filled once with `counter`.

**`enum Serve`**

How a host serves `httpfwd`.

`enum Serve` › **`Attached,`**

With its services.

`enum Serve` › **`Unattached,`**

Answers the retryable `503 Service not yet replicated`.

`enum Serve` › **`Hang,`**

Reads each request and never answers.

**`struct Host`**

An in-process host that can be stopped and started again on its data directory.

**`async fn hosts(serve: &[Serve]) -> Vec<Host>`**

A founder host plus one host per further entry; every host sees every other online
before this returns.

**`async fn deploy_site(h: &Host) -> TempDir`**

Deploys a one-page static site on every host from `h`; keep the returned dir alive.

**`fn client_dir(root: &TempDir) -> PathBuf`**

A new client data dir (not yet created: `join` creates it).

**`async fn wait_service(c: &MeshClient, service: &str, n: usize)`**

Waits until `c` lists `service` placed on `n` hosts, all of them online.

**`async fn wait_event(rx: &mut broadcast::Receiver<ClientEvent>, want: ClientEvent)`**

Waits for an event matching `want` on `rx`.

**`async fn join_and_request_static_site()`** (note)

-------------------------------------------------------------------------- tests

## `crates/mesh-client/tests/no_runtime_deps.rs`

**Module**

`mesh-client` is what apps link: it must not pull in the WASM runtime, the services
crate, the gateway, or the HTTP server stack (sub-spec 8a §1.1 criterion 4). Dev-dependencies
(the in-process test hosts) are not part of what apps link, hence `-e normal`.
