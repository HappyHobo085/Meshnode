# mesh-gateway: code reference

The source comments of this area, moved here when comments were removed from the code
(2026-12-13). Each entry names the declaration or line the comment was attached to.

## `crates/mesh-gateway/Cargo.toml`

**`test-hooks = ["mesh-forward/test-hooks"]`** (note)

Test-only helpers: forward and serve counters.

## `crates/mesh-gateway/src/config.rs`

**Module**

Gateway configuration (spec §4.1).

**`pub struct GatewayConfig`**

Where the gateway listens.

`pub struct GatewayConfig` › **`pub listen: SocketAddr,`**

The main listener; must be loopback.

`pub struct GatewayConfig` › **`pub ports: BTreeMap<u16, String>,`**

Extra listeners on `listen`'s IP: port to the service it serves. A port of 0 picks
a free one (tests).

`impl GatewayConfig` › **`pub fn validate(&self) -> Result<(), GatewayError>`**

Rejects a non-loopback address, an invalid service name, or a mapping that
collides with the main port.

## `crates/mesh-gateway/src/error.rs`

**Module**

Why the gateway could not start.

**`pub enum GatewayError`**

Why the gateway could not start.

## `crates/mesh-gateway/src/forward.rs`

**Module**

The forwarding side of `httpfwd` (spec §3.3): serve a request locally when this node
runs the service, otherwise forward it to the best placed host.

**`const ATTEMPT_SLACK: Duration = Duration::from_secs(5);`**

Added to the manifest's `request_timeout_ms` for each forward attempt.

**`pub struct Forwarder`**

Serves requests for mesh services: locally when this node runs the service, else
forwarded over `httpfwd` to a placed host. Cheap to clone; clones share the connection
cache and the forwarding limit.

`impl Forwarder` › **`pub async fn dispatch(&self, name: &str, req: Request<Bytes>) -> Response<Bytes>`**

Answers a request for service `name`. Never fails: every outcome is an HTTP
response (`404 Service not deployed`, `502 No host could serve <name>`, or the
serving host's response).

`impl Forwarder` › **`pub fn attempts(&self) -> u64`**

Forward attempts this forwarder has made.

`impl Forwarder` › **`pub fn connects(&self) -> u64`**

`httpfwd` connections this forwarder has opened.

`impl Forwarder` › **`pub fn try_first(&self, ids: Vec<NodeId>)`**

Tries the candidates among `ids` first, in this order, instead of by RTT.

`impl Inner` › **`fn is_client(&self) -> bool`**

Whether this node must forward rather than serve from its own store: it is a client,
or its store is not a full replica (yet). A client re-invited as a host is listed as
a host while its store is still Partial, and then while it re-bootstraps as Full
(sub-spec 8a §3); any re-bootstrapping store lacks data until it is done.

## `crates/mesh-gateway/src/lib.rs`

**Module**

Meshnode gateway: `httpfwd` forwarding between nodes and the localhost HTTP server.

## `crates/mesh-gateway/src/routing.rs`

**Module**

Host-based routing (spec §4.2).

**`pub(crate) enum Target`**

What a request's Host selects.

`pub(…)` › **`Unknown,`**

Main port, unrecognised Host: `404`.

`pub(…)` › **`Misdirected,`**

Mapped port, foreign Host: `421`.

**`pub(crate) fn normalize_host(raw: &str) -> Option<String>`**

The Host lower-cased with its port removed (`[::1]:7777` gives `[::1]`); `None` if the
port is not numeric or the bracketed form is malformed.

**`pub(crate) fn route_main(host: &str) -> Target`**

Routing on the main port. `host` is the raw Host value.

**`pub(crate) fn route_mapped(host: &str, service: &str) -> Target`**

Routing on a port mapped to `service`: only the loopback names reach it, so a page on
a domain that resolves to 127.0.0.1 cannot (DNS-rebinding protection).

## `crates/mesh-gateway/src/serve_httpfwd.rs`

**Module**

The serving side of `httpfwd` (spec §3.2): one request frame and one response frame per
bidirectional stream, answered by [`Services::handle`], which serves locally only, so a
forwarded request is never forwarded again.

**`const READ_TIMEOUT: Duration = Duration::from_secs(30);`**

The request frame must arrive within this time, or the stream is reset.

**`const WRITE_TIMEOUT: Duration = Duration::from_secs(30);`**

The peer must take the response frame within this time, or the stream is reset.

**`const MAX_STREAMS: usize = 256;`**

Streams served at once on one connection.

**`const BAD_REQUEST: VarInt = VarInt::from_u32(1);`**

Stream reset code: the request frame was late, oversized or malformed.

**`const BAD_RESPONSE: VarInt = VarInt::from_u32(2);`**

Stream reset code: the response cannot be framed within the `httpfwd` limits.

**`pub struct HttpFwdHandler`**

The `httpfwd` protocol handler, registered through `NodeConfig::extra_protocols` (so
only effective members reach it) before the node's [`Services`] exist; they are bound
later through the [`HttpFwdSlot`]. Until then, and once they are dropped, every request
is answered `503 Service not yet replicated`.

**`pub struct HttpFwdSlot`**

Binds the [`Services`] that an [`HttpFwdHandler`] serves with.

**`pub enum Activity`**

An inbound stream starting or finishing being served.

`pub enum Activity` › **`Start,`**

A stream was accepted; it is read and answered from now on.

`pub enum Activity` › **`End,`**

That stream is done: its response was written, or it failed, was reset or timed out.
Every `Start` is followed by exactly one `End`.

**`struct ActivityGuard(Option<ActivityFn>);`**

Reports `Start` on creation and `End` on drop, so that every exit path of
[`serve_stream`] is balanced.

`struct SlotInner` › **`services: OnceLock<Weak<Services>>,`**

Weak: the handler lives in the node's router, and `Services` hold the node's
handle; a strong reference would keep both alive forever.

`struct SlotInner` › **`detached: AtomicBool,`**

Set by [`HttpFwdSlot::detach`]: new requests no longer reach the services.

`struct SlotInner` › **`paused: AtomicBool,`**

Set by [`HttpFwdSlot::set_paused`]: new requests are answered like `detached` ones,
except `_ping`.

`struct SlotInner` › **`activity: Mutex<Option<ActivityFn>>,`**

Called when inbound streams start and finish being served.

`struct SlotInner` › **`served: AtomicU64,`**

Requests answered (test hook).

`impl HttpFwdHandler` › **`pub fn new() -> (HttpFwdHandler, HttpFwdSlot)`**

A handler and the slot that later binds its services.

`impl HttpFwdSlot` › **`pub fn attach(&self, services: &Arc<Services>)`**

Serves requests with `services` from now on. The slot keeps only a weak reference:
the caller owns `services`. Only the first call takes effect.

`impl HttpFwdSlot` › **`pub fn detach(&self)`**

Stops handing new requests to the services: they are answered `503 Service not yet
replicated` (which the forwarder retries elsewhere), so that only requests already
in flight still hold the services.

`impl HttpFwdSlot` › **`pub fn set_paused(&self, paused: bool)`**

While paused, new requests are answered `503 Service not yet replicated` (as after
[`detach`](Self::detach), but reversible); `_ping` is still answered.

`impl HttpFwdSlot` › **`pub fn set_activity(&self, f: Arc<dyn Fn(Activity) + Send + Sync>)`**

Calls `f` with [`Activity::Start`] when an inbound stream begins being served and
[`Activity::End`] when it is done, whichever way. Replaces any earlier callback; it
runs on the serving task, so it must not block.

`impl HttpFwdSlot` › **`pub fn served(&self) -> u64`**

Requests this handler has answered, including the `503`s before attach.

**`fn to_request(fr: ForwardRequest) -> Result<Request<Bytes>, FrameConvError>`**

The request a frame describes, without hop-by-hop headers. Header names and values are
checked as `http` checks them (no CR, LF or NUL).

## `crates/mesh-gateway/src/server.rs`

**Module**

The localhost HTTP/1.1 server (spec §4.1): listeners, per-request routing, limits.

**`const MAX_CONNECTIONS: usize = 256;`**

Open connections across all listeners. Past this, accepted connections wait (unserved)
for a free slot.

**`const HEADER_READ_TIMEOUT: Duration = Duration::from_secs(30);`**

Time to receive a request's headers, counted from the end of the previous response (or
the connection's start), so it is also the keep-alive idle timeout.

**`const BODY_READ_TIMEOUT: Duration = Duration::from_secs(60);`**

Time to receive a request's body.

**`const MAX_BODY: u64 = 64 * 1024 * 1024;`**

Request body cap (spec §4.1): 64 MiB.

**`const SHUTDOWN_GRACE: Duration = Duration::from_secs(5);`**

How long shutdown waits for in-flight connections before cutting them off.

**`const LINGER_TIME: Duration = Duration::from_secs(2);`**

Lingering close: how long a finished connection keeps reading (and discarding) after
its FIN. Far above a loopback round trip plus client scheduling, short enough that a
client which never stops sending holds a connection slot only briefly.

**`const LINGER_MAX_BYTES: usize = 4 * 1024 * 1024;`**

Lingering close: the most it discards. Covers the tail a client already has in flight
when it sees the response (socket buffers are a few MiB), while bounding the work a
client that ignores the response can make the gateway do.

**`struct Timeouts`**

The server's time limits; tests shorten them.

**`pub struct Gateway`**

The running gateway. [`Gateway::shutdown`] releases everything it holds.

`impl Gateway` › **`pub async fn start(`**

Binds the main listener (failure is an error) and one per port mapping (failure is
logged and skipped), then serves until [`Gateway::shutdown`].

`impl Gateway` › **`pub async fn start_with_timeouts(`**

[`Gateway::start`] with custom header-read (also keep-alive idle) and body-read
timeouts.

`impl Gateway` › **`pub fn local_addrs(&self) -> Vec<(SocketAddr, Option<String>)>`**

The bound listeners: the main one (`None`) first, then each mapped port with its
service.

`impl Gateway` › **`pub async fn shutdown(mut self)`**

Stops accepting, lets in-flight requests finish (at most a few seconds), and drops
every reference to the forwarder, node handle and services.

**`async fn linger(mut stream: TcpStream)`**

Lingering close (as nginx and Apache do). Closing a socket that still has unread
request data makes the OS send a reset, and a reset can discard a response the client
has received but not yet read (Windows does) -- e.g. a `413` sent while the client is
still uploading. So: send our FIN, then read and discard until the client closes, or
[`LINGER_TIME`] or [`LINGER_MAX_BYTES`] runs out, whichever comes first.

**`fn request_host(req: &Request<Incoming>) -> Option<String>`**

The request's Host: the single Host header, or the authority of an absolute-form
target. `None` (answered `400`) if there is neither, several Host headers, or an
absolute-form authority that differs from the Host header.

## `crates/mesh-gateway/src/status_page.rs`

**Module**

The read-only status page and `/status.json` (spec §4.3).

`impl Snapshot` › **`pub(crate) fn take(`**

`addrs` are the gateway's listeners (main first has no service; mapped have one).

**`fn esc(s: &str) -> String`**

HTML-escapes text for element content and attribute values.

## `crates/mesh-gateway/tests/common/mod.rs`

**Module**

Harness for multi-node gateway tests: loopback only, relay and discovery off, fast
timings; every node runs `Services`, and serves `httpfwd` with an [`HttpFwdHandler`]
(attached or not) or a raw test handler.

**`pub const T: Duration = Duration::from_secs(30);`**

Default timeout for a single await in the tests.

**`pub async fn wait_until<F: FnMut() -> bool>(what: &str, limit: Duration, mut cond: F)`**

Polls `cond` until it holds. Panics after `limit`.

**`pub async fn wait_for<F, Fut>(what: &str, mut cond: F)`**

Polls the async `cond` until it holds. Panics after [`T`].

**`async fn warm_cache() -> CodeCache`**

A code cache shared by every test in this process, filled once with `counter`.

**`pub enum Serve`**

How a node serves `httpfwd`.

`pub enum Serve` › **`Attached,`**

An `HttpFwdHandler` attached to the node's `Services`.

`pub enum Serve` › **`Unattached,`**

An `HttpFwdHandler` never attached.

`pub enum Serve` › **`Raw(Arc<dyn DynProtocolHandler>),`**

A raw test handler.

`pub enum Serve` › **`Nothing,`**

No `httpfwd` at all: dialing it on that ALPN fails.

`pub struct Member` › **`pub slot: Option<HttpFwdSlot>,`**

`None` for a raw handler.

**`pub async fn mesh(nodes: Vec<(Role, Serve)>) -> Mesh`**

A founder (always a host) plus one node per further entry, each with its role and its
way of serving `httpfwd`. Every node sees every other online before this returns.

**`pub async fn mesh_named(founder: &str, nodes: Vec<(Role, Serve)>) -> Mesh`**

[`mesh`] with the founder's member name set to `founder`.

**`pub async fn split(mesh: &Mesh, a: usize, b: usize)`**

Cuts `a` and `b` apart and waits until neither sees the other online.

**`pub async fn wait_kv(node: &Node, ns: &str, key: &str, want: &str)`**

Waits until `node` holds `want` at `ns/key`.

**`pub async fn dispatch(fwd: &Forwarder, name: &str, path: &str) -> (u16, String)`**

`(status, body)` of a dispatch through `fwd`, under [`T`].

## `crates/mesh-gateway/tests/forward.rs`

**Module**

`httpfwd` serving and the forwarder (spec §3.2, §3.3) on small meshes.

**`async fn wait_manifest(mesh: &Mesh, i: usize)`**

Waits until node `i` has the manifest (any state but `NotDeployed`).

**`async fn wait_active(mesh: &Mesh, i: usize)`**

Waits until node `i` serves the service itself.

**`async fn raw_forward(mesh: &Mesh, from: usize, to: usize, req: &ForwardRequest) -> ForwardResponse`**

Sends one raw `httpfwd` request from node `from` to node `to`.

**`enum Answer`** (note)

------------------------------------------------------------------- raw test handlers

**`enum Answer`**

What a [`Raw`] handler answers to every request.

`enum Answer` › **`Oversized,`**

A length prefix just over `HTTPFWD_MAX_FRAME`, then a few bytes.

`enum Answer` › **`Garbage,`**

A short frame of bytes that do not decode.

`enum Answer` › **`Reset,`**

Resets the stream without answering.

`enum Answer` › **`Record(Arc<Mutex<Vec<ForwardRequest>>>),`**

Records the request; answers 200 with hop-by-hop headers and `x-custom`.

`enum Answer` › **`Hang,`**

Reads the request and never answers (the stream stays open for a minute).

**`fn raw_counted(answer: Answer) -> (Serve, Arc<AtomicU64>)`**

A raw handler and the count of requests it has read.

**`async fn set_nodes(mesh: &Mesh, ids: Vec<NodeId>)`**

Places `counter` on `ids` and waits until node 1 sees it.

**`async fn raw_bytes(mesh: &Mesh, bytes: &[u8])`**

Opens a stream to node 0, sends `bytes` raw, and finishes the stream.

**`async fn activity_start_end_balanced_on_success_error_and_timeout()`**

The 30 s read/write timeouts are not exercised in real time here: a timed-out stream
leaves through the same `ActivityGuard` drop as the error and reset paths below, which
are, so `End` follows `Start` there too.

**`async fn partial_store_forwards_although_listed_as_host()`**

Sub-spec 8a §3 / ruling R8 (M3): a host whose store is not a full replica yet (a client
upgrading to host, still Partial or re-bootstrapping) forwards instead of serving from
it, although it is placed and active.

**`async fn forwarder_fails_over_from_a_host_that_is_not_full()`**

Ruling R9: a host whose store is not a full replica (here Partial, as for a client
re-invited as a host before its rebuild) answers forwarded requests with the retryable
`503 Node re-bootstrapping`, not from its store, and the forwarder fails over to the
next host.

## `crates/mesh-gateway/tests/server.rs`

**Module**

The localhost server (spec §4.1-§4.3): routing, port mappings, limits, status page.

**`struct Resp`**

A parsed HTTP/1.1 response.

**`async fn raw(addr: SocketAddr, raw: &str) -> Resp`**

Sends `raw` and reads the response until the server closes.

**`async fn read_one(s: &mut TcpStream) -> Resp`**

Reads one response (head plus `Content-Length` body) without waiting for the close.
