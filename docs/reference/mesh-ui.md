# mesh-ui: code reference

The source comments of this area, moved here when comments were removed from the code
(2026-12-13). Each entry names the declaration or line the comment was attached to.

## `crates/mesh-ui/src/commands.rs`

**Module**

The request/response commands, shared by the desktop and Android shells.

**`fn manifest_dto(m: mesh_proto::ServiceManifest) -> ServiceDto`**

A just-deployed service the daemon hasn't listed yet.

`impl Ui` › **`async fn call_applied(&self, what: &str, req: AdminRequest) -> Result<(), UiError>`**

For `set_placement`, `set_outbound` and `set_limits`: the daemon answers these with the
new `Manifest`, so either `Manifest` or `Ok` counts as success. `call_ok` would report
the manifest as an unexpected reply.

`impl Ui` › **`pub async fn deploy_wasm_file(`**

Deploys the file at `path` as a wasm service (at most 64 MiB).

`impl Ui` › **`pub async fn deploy_static(`**

Deploys a static site from `src`, sending cumulative bytes read to `progress`.

`impl Ui` › **`async fn deployed_service(`**

The service just deployed. The daemon lists services "as of the deployer's last scan",
which runs after the deploy returns, so this waits (every 100 ms, up to 3 s) for an
entry at least as new as `manifest`. On timeout it answers from the manifest (not yet
fetched) rather than reporting a failure for a deploy that succeeded.

`impl Ui` › **`pub async fn declare_fresh(&self) -> Result<(), UiError>`**

The owner declares this node up to date (sub-spec 8a ruling R6): deletions that
other hosts already cleaned up may come back. Refused while it re-bootstraps.

`impl Ui` › **`pub async fn logs_follow(&self, lines: u32, tx: mpsc::Sender<String>) -> Result<(), UiError>`**

Follows the daemon log: the last `lines` lines, then new ones, until `tx` closes.

`impl Ui` › **`pub async fn probe(`**

Pings a member `count` times; each sample goes to `tx` as it arrives.

## `crates/mesh-ui/src/dto.rs`

**Module**

UI-shaped data (camelCase JSON, ids as lowercase hex), exported to TypeScript.

**`pub fn accent_hue(id: &NodeId) -> u16`**

A stable colour for a node: the first two id bytes modulo 360.

`pub struct MemberDto` › **`pub version: Option<String>,`**

The member's product version, once known.

`pub struct MemberDto` › **`pub incompatible: bool,`**

The member runs a version this node cannot sync with.

**`pub struct DeployOptsDto`**

What a deploy sets on the new manifest.

**`pub struct InviteDto`**

An invite for another device (filled in by the pairing commands).

**`pub struct ProbeSampleDto`**

One latency probe sample: either timings or an error. `ms` and `connect_ms` are `f64`
because the daemon writes them with one decimal (`ms=41.2`); an integer parse dropped
every answered sample.

**`pub fn parse_probe_line(line: &str) -> Option<ProbeSampleDto>`**

Parses `seq=<n> ms=<total> connect=<connect_ms>` or `seq=<n> error=<reason>`.

**`pub enum StreamEvent<T>`**

One message on a live view's channel (log follow, probe): an item, the end, or the
error that ended it.

**`pub enum ConnectionKindDto`**

Which daemon the desktop app talks to.

`pub enum ConnectionKindDto` › **`System,`**

The installed system service.

`pub enum ConnectionKindDto` › **`User,`**

A daemon running as the user.

**`pub struct ConnectionDto`**

The desktop app's connection: which daemon, and whether a second, separate one runs
too (both the service and a per-user daemon answer).

`pub struct ConnectionDto` › **`pub start_error: Option<String>,`**

With no daemon (`None`): why its last start was refused, from a candidate data
directory's `start-error.txt` (incompatible data, spec 8b §5.2).

`pub struct ConnectionDto` › **`pub no_access: bool,`**

With no daemon (`None`): the system service's data directory is there but this user
may not reach its admin endpoint (Linux: not in the `meshnode` group, or not logged in
again since joining it).

## `crates/mesh-ui/src/error.rs`

**Module**

`UiError`: what every command returns on failure.

**`pub enum JoinRefusalDto`**

Why an invite was refused (the admin `RefuseReason`).

**`pub fn hint_for(code: UiErrorCode, reason: Option<JoinRefusalDto>) -> Option<&'static str>`**

English hint text for an error, written once here.

**`impl From<(ErrorCode, String)> for UiError`**

The `Error { code, message }` of an admin response.

## `crates/mesh-ui/src/lib.rs`

**Module**

Shared core of the Meshnode management UI: UI-shaped DTOs (exported to TypeScript), the
error type with its hints, the transport to a daemon and the request/response commands.

## `crates/mesh-ui/src/pipe.rs`

**Module**

The desktop transport: the daemon's admin pipe (Windows) or socket (Unix).

## `crates/mesh-ui/src/qr.rs`

**Module**

Inline-SVG QR codes: one `<path>`, no scripts, no external references.

**`pub fn qr_svg(text: &str) -> String`**

Render `text` as an SVG QR code (error correction M, quiet zone 4 modules).
Returns an empty string if the text cannot be encoded.

## `crates/mesh-ui/src/source.rs`

**Module**

Where the files of a static deploy come from: a desktop folder, or (on Android) a
picked document tree implemented by the shell.

`pub trait FileSource: Send` › **`fn list(&mut self) -> Result<Vec<FileMeta>, UiError>;`**

Every file to upload, sorted by path, with `/`-separated relative paths.

`pub trait FileSource: Send` › **`fn read(&mut self, path: &str) -> Result<Vec<u8>, UiError>;`**

The contents of one file listed by `list`.

**`pub struct DirSource`**

Files of a desktop folder, walked recursively.

**`pub fn is_os_file(name: &str) -> bool`**

A file the OS leaves in folders (`.DS_Store`, `Thumbs.db`, `desktop.ini`): never uploaded.

**`pub fn check_listing(files: Vec<FileMeta>) -> Result<Vec<FileMeta>, UiError>`**

The upload rules every source applies to its listing, from the listed sizes and before
any file is read: drops OS files, refuses an empty listing, sorts by path, and enforces
mesh-admin's limits (files, bytes per file and in total) and path rules, naming the
offending path.

**`pub fn read_sized(`**

Reads the file `path`, listed with `size` bytes, through `read_at(offset, len)` (which
returns at most `len` bytes, fewer only at the end) in chunks of at most `chunk` bytes.
The result is allocated once at `size`; a file that is shorter or longer than listed (it
changed since the listing) is refused, so no more than the listed bytes are ever held.

**`fn io_err(path: &Path, e: std::io::Error) -> UiError`**

An I/O failure on `path` (a folder or file of the deploy), naming it.

## `crates/mesh-ui/src/streams.rs`

**Module**

Live views (log follow, probe): a cap on how many run at once.

**`pub const MAX_STREAMS: usize = 4;`**

Most live views open at once.

**`pub struct StreamGuard`**

Holds one stream slot until dropped.

`impl Streams` › **`pub fn begin(&self) -> Result<StreamGuard, UiError>`**

Claims a slot, or refuses with `Busy` when [`MAX_STREAMS`] are already live.

## `crates/mesh-ui/src/transport.rs`

**Module**

How the UI reaches a daemon.

`pub trait AdminTransport: Send + Sync + 'static` › **`async fn stream(&self, req: AdminRequest, tx: mpsc::Sender<String>) -> Result<(), UiError>;`**

Runs a line-streaming request (`LogsTail`, `Probe`), sending each line to `tx`.
Returns when the daemon ends the request, or when `tx` is closed (the connection
is then dropped).

`pub trait AdminTransport: Send + Sync + 'static` › **`async fn deploy_static(`**

Deploys a static site read from `src`. `progress` gets the cumulative bytes read.

**`pub(crate) fn report(progress: &mpsc::Sender<u64>, done: u64)`**

Reports `done` bytes without waiting; a full channel just skips this update.

**`fn read_all(`**

Reads every listed file through `src` (blocking), reporting progress.

**`pub type TransportFn = Arc<dyn Fn() -> Arc<dyn AdminTransport> + Send + Sync>;`**

Android picks a transport per call (the node may be stopped).

**`pub struct InProcessTransport(pub InProcessAdmin);`**

A daemon living in this process.

**`pub struct OnRuntime`**

Runs every call of `inner` on the runtime of `handle`, and awaits it from wherever it is
called: an in-process daemon's requests spawn tasks that must live on the daemon's own
runtime, not on the caller's (the Android webview's commands run on Tauri's). Dropping a
call aborts it there, as dropping it in place would.

**`pub struct NoNode;`**

No node is running: every request fails with `NotRunning`.

## `crates/mesh-ui/tests/commands.rs`

**`async fn declare_fresh_round_trip()`**

Ruling R6: the owner's "declare up to date" reaches the node (a founder has a full sync);
without a mesh it is a wrong-state error.

## `crates/mesh-ui/tests/deploy.rs`

**`struct Lagging`**

Wraps a transport so the daemon's service list lags behind a deploy, as it does while the
deployer's scan hasn't run yet: for the first `lag` listings every service shows its
previous version (a brand-new one is missing).

## `crates/mesh-ui/tests/listing.rs`

**Module**

The listing and reading rules shared by every `FileSource` (the Android `SafSource` uses
them on what the document provider reports), and `OnRuntime`.

**`fn reader(data: Vec<u8>, extra: usize) -> impl FnMut(u64, usize) -> Result<Vec<u8>, UiError>`**

A provider that serves `data` and then `extra` more bytes (a file that grew).

**`struct Where(std::sync::Mutex<Vec<String>>);`**

Records the name of the thread each call runs on.
