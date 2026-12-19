# mesh-admin: code reference

The source comments of this area, moved here when comments were removed from the code
(2026-12-13). Each entry names the declaration or line the comment was attached to.

## `crates/mesh-admin/Cargo.toml`

**`test-hooks = []`** (note)

Test-only helpers: short server timeouts.

## `crates/mesh-admin/src/client.rs`

**Module**

The admin client used by the `meshd` CLI.

**`pub struct AdminClient`**

One connection to the daemon. Requests run one at a time.

`pub struct AdminClient` › **`broken: bool,`**

An exchange did not finish (an error, a dropped future or stream, or a refused
upload after which the daemon closes): the connection can no longer be used.

`impl AdminClient` › **`pub async fn connect(endpoint: &Endpoint) -> Result<AdminClient, AdminError>`**

Connects and exchanges `Hello`. [`AdminError::NotRunning`] when no daemon listens;
[`AdminError::VersionMismatch`] when it speaks another protocol version.

`impl AdminClient` › **`pub fn daemon_state(&self) -> DaemonState`**

The daemon's state as of the `Hello` exchange.

`impl AdminClient` › **`pub async fn request(&mut self, req: AdminRequest) -> Result<AdminResponse, AdminError>`**

Sends one request and returns the daemon's response (which may be
[`AdminResponse::Error`]). `DeployStatic`, `LogsTail` and `Probe` have their own methods.

`impl AdminClient` › **`pub async fn deploy_static(`**

Deploys a static site, streaming each file from disk (`files` pairs the uploaded
path and size with the local file). Paths and sizes are checked before anything is
sent. After an `Error` response the connection is not reused.

`impl AdminClient` › **`pub async fn deploy_static_from(`**

Deploys a static site whose file contents come from `read`, called once per entry of
`files`, in order. Paths and declared sizes are checked before anything is sent, and
each read must return exactly the declared size. After an `Error` response the
connection is not reused.

`impl AdminClient` › **`pub fn logs_tail(`**

The last `lines` lines of the daemon's log, then, with `follow`, new lines as they
are written. Dropping a stream before it ends leaves the connection unusable.

`impl AdminClient` › **`pub fn probe(`**

The lines of a line-streaming request (`Probe`), until the daemon ends it. Dropping
a stream before it ends leaves the connection unusable.

`impl AdminClient` › **`async fn start(&mut self, req: &AdminRequest) -> Result<(), AdminError>`**

Sends a request frame, marking the connection busy until its exchange completes.

**`async fn handshake<S: AsyncRead + AsyncWrite + Unpin>(`**

Sends our `Hello` and checks the daemon's.

## `crates/mesh-admin/src/in_process.rs`

**Module**

The in-process transport: the same [`AdminBackend`] dispatch as the socket server
(state gating, upload validation), called directly, with no socket involved.

**`const LINE_BUFFER: usize = 64;`**

Lines buffered between the backend and the consumer of a stream.

**`pub struct InProcessAdmin`**

A handle that calls an [`AdminBackend`] directly. Cheap to clone.

**`fn into_response(outcome: Outcome) -> AdminResponse`**

`Outcome::Close` means the connection went away mid-request, so no reply is wanted. For
the in-process transport that is only reachable in `logs_tail`, after the consumer
dropped its stream; the response is then never read.

`impl InProcessAdmin` › **`pub async fn request(&self, req: AdminRequest) -> AdminResponse`**

Answers one request (which may be `AdminResponse::Error`). `DeployStatic`,
`LogsTail` and `Probe` have their own methods.

`impl InProcessAdmin` › **`pub async fn deploy_static(`**

Deploys a static site from files held in memory. Upload limits and paths are
checked exactly as for the socket server.

`impl InProcessAdmin` › **`pub fn logs_tail(`**

Streams the lines of a line-streaming request (`LogsTail` and `Probe`) until the ending response: an `Ok` end yields nothing more,
an error end yields `Err(resp)`. The backend starts on the first poll; dropping the
stream ends the request: the backend sees its line sends fail (or `client_gone` resolve) and
finishes by itself, as when a socket client leaves.

## `crates/mesh-admin/src/lib.rs`

**Module**

The local admin API of `meshd` (spec §5): wire types, the Unix-socket / Windows
named-pipe transports with operating-system access control, a server driven by an
[`AdminBackend`], and a client.

## `crates/mesh-admin/src/proto.rs`

**Module**

Admin wire types (spec §5.1). Every message is one `mesh_core::frame` frame.

**`pub const PROTOCOL_VERSION: u32 = 1;`**

The admin protocol version both sides send in [`Hello`].

**`pub const DAEMON_STOPPING: &str = "meshd is stopping";`**

The message of the `NotRunning` error a daemon in shutdown answers with (its node may
be fine; the daemon is going away). Clients that talk to a separate daemon process treat
it as the daemon being unreachable.

**`pub const MAX_UPLOAD_FILE: u64 = 64 * 1024 * 1024;`**

Largest file in a static upload (one [`FileData`] frame).

**`pub const MAX_UPLOAD_FILES: usize = 100_000;`**

Most files in a static upload.

**`pub const MAX_UPLOAD_TOTAL: u64 = 1024 * 1024 * 1024;`**

Largest total of a static upload.

**`pub const MAX_FRAME: usize = MAX_UPLOAD_FILE as usize + 1024;`**

Largest frame: a 64 MiB file plus its envelope.

**`pub const MAX_PROBE_COUNT: u32 = 1000;`**

Most samples one `Probe` may ask for.

**`pub const MIN_PROBE_TIMEOUT_MS: u32 = 1_000;`**

Shortest and longest sample timeout a `Probe` may ask for, in milliseconds.

**`pub const MAX_LOG_LINES: u32 = 10_000;`**

Most lines `LogsTail` may ask for.

**`pub struct Hello`**

The first frame in each direction. The client sends `state: None`; the daemon answers
with its version and `state: Some(..)`. Its shape must never change, so that any two
versions can tell they differ.

`pub enum DaemonState` › **`Uninitialised,`**

No mesh yet (`mesh.json` missing): only `Init`, `Join` and a few local requests.

**`pub struct DeployOpts`**

What a deploy sets on a new manifest: the serializable form of
`mesh_services::DeployOpts` (which is not serde). `Default` is the spec defaults.

`pub enum AdminRequest` › **`DeclareFresh,`**

The owner declares this node up to date (sub-spec 8a ruling R6): a full sync is
recorded now for the staleness clock only. Deletions that other hosts already
cleaned up may come back through this node. Refused while it re-bootstraps.

`pub enum AdminRequest` › **`DeployStatic`**

Followed by one [`FileData`] frame per entry of `files`, in order.

`pub enum AdminRequest` › **`LogsTail`**

Answered by `LogLines` frames, then `Ok` (or `Error`).

`pub enum AdminRequest` › **`Probe`**

Sends `count` `_ping` requests to the member whose id starts with `node`, one every
`interval_ms`. Answered by one `LogLines` frame per sample (`seq=<n> ms=<total>
connect=<connect_ms>` or `seq=<n> error=<reason>`), then `Ok` (or `Error`). Only while running.

`pub enum AdminRequest` › **`timeout_ms: u32,`**

How long one sample may take, connecting included.

**`pub struct FileMeta`**

One file of a static upload: a relative `/`-separated path and its size in bytes.

**`pub struct FileData`**

The contents of one uploaded file.

**`pub struct StatusInfo`**

`meshd status`.

`pub struct StatusInfo` › **`pub node_id: Option<NodeId>,`**

`None` while uninitialised.

`pub struct StatusInfo` › **`pub gateway: Option<String>,`**

The gateway's listen address, when it runs.

`pub struct StatusInfo` › **`pub ports: Vec<(u16, String)>,`**

The gateway's mapped ports that are listening, with the service each serves.

**`pub struct MemberInfoView`**

One row of `meshd members`.

`pub struct MemberInfoView` › **`pub version: Option<String>,`**

The member's product version, once known (8b spec §5.4).

`pub struct MemberInfoView` › **`pub incompatible: bool,`**

The member runs a version this node cannot sync with.

**`pub struct ServiceInfoView`**

One row of `meshd services`.

**`pub enum LocalStateView`**

The service on the daemon's node.

**`pub fn valid_upload_path(path: &str) -> bool`**

A static-upload path: relative and `/`-separated, with no empty, `.` or `..` segments,
no backslash, NUL or `:` (drives, NTFS streams), not absolute — the rules of
mesh-core's blob paths.

**`pub fn validate_upload(files: &[FileMeta]) -> Result<(), String>`**

Checks a `DeployStatic` file list: at most 100 000 files with valid, distinct paths,
each ≤ 64 MiB and together ≤ 1 GiB. The error is a readable message.

## `crates/mesh-admin/src/server.rs`

**Module**

The admin server: accepts connections, runs the `Hello` exchange and passes requests,
in order, to an [`AdminBackend`]. Rules that hold for every backend are enforced here:
which requests each [`DaemonState`] accepts, `LogsTail` and `ResetIdentity` arguments,
and the static-upload checks (paths, sizes, declared vs received).

**`pub const MAX_CONNECTIONS: usize = 16;`**

At most this many admin connections are served at once; more wait for a free slot.

**`const HELLO_TIMEOUT: Duration = Duration::from_secs(10);`**

A client must send its `Hello` within this time.

**`const ACCEPT_RETRY: Duration = Duration::from_millis(100);`**

Pause after a failed accept, so a persistent failure does not spin.

**`const IDLE_TIMEOUT: Duration = Duration::from_secs(5 * 60);`**

A connection with no request for this long is closed (a following `LogsTail` is not
idle: it ends when the client leaves).

**`const UPLOAD_FRAME_TIMEOUT: Duration = Duration::from_secs(60);`**

While a static upload is received, each `FileData` frame must arrive within this time.

**`const FILE_FRAME_ENVELOPE: usize = 16;`**

A `FileData` frame's bytes beyond the file itself (version byte and length varint).

**`pub struct ServerTimeouts`**

How long a connection may sit idle between requests, and how long each upload frame
may take. Only the test-hooks constructor changes them.

**`pub trait AdminBackend: Send + Sync`**

What the daemon does with each request.

`pub trait AdminBackend: Send + Sync` › **`async fn handle(&self, req: AdminRequest, io: &mut RequestIo<'_>) -> AdminResponse;`**

Answers one request. For `DeployStatic` the files are read through `io` (files the
backend leaves unread are read and discarded afterwards); for `LogsTail` lines are
sent through `io` and the returned response (`Ok` or an error) ends the stream.

**`pub enum UploadError`**

A static upload that cannot be completed.

`pub enum UploadError` › **`Invalid(String),`**

The upload is not acceptable (the client sent something other than it declared, or
a path this system cannot store). The client gets `InvalidArgument`.

`pub enum UploadError` › **`Connection(String),`**

The connection failed while reading the upload.

`pub enum UploadError` › **`Write(String),`**

Writing a received file to disk failed.

**`pub struct RequestIo<'a>`**

The connection as seen by [`AdminBackend::handle`] during one request.

`pub struct RequestIo<'a>` › **`files: VecDeque<FileMeta>,`**

Declared files of a `DeployStatic` not read yet.

`pub struct RequestIo<'a>` › **`failed: Option<UploadError>,`**

Set once the upload broke; the connection then closes after this request.

`pub struct RequestIo<'a>` › **`gone: bool,`**

The client left, or sent bytes it should not have: close without answering.

**`enum Source<'a>`**

Where a request's uploaded files come from and its log lines go.

`enum Source<'a>` › **`Conn(&'a mut dyn AdminIo),`**

A socket / named-pipe connection.

`enum Source<'a>` › **`Memory`**

The in-process transport: file bytes already in memory, lines to a channel.

**`fn declared_files(req: &AdminRequest) -> VecDeque<FileMeta>`**

Declared files of a `DeployStatic`; empty for any other request.

`impl RequestIo<'_>` › **`pub async fn next_file(&mut self) -> Result<Option<(FileMeta, Vec<u8>)>, UploadError>`**

The next uploaded file of a `DeployStatic`, checked against its declared size;
`None` once all are read, and for any other request.

`impl RequestIo<'_>` › **`pub async fn save_files(&mut self, dir: &Path) -> Result<(), UploadError>`**

Reads every remaining uploaded file and writes it under `dir`, creating
subdirectories as needed.

`impl RequestIo<'_>` › **`pub async fn send_lines(&mut self, lines: Vec<String>) -> io::Result<()>`**

Sends one `LogLines` frame. An error means the client is gone.

`impl RequestIo<'_>` › **`pub async fn client_gone(&mut self)`**

Resolves once the client has disconnected; meant for a following `LogsTail`, while
the client sends nothing. Cancel-safe.

`impl RequestIo<'_>` › **`async fn finish(mut self, resp: AdminResponse) -> Outcome`**

After the backend answered: reads files it left unread, and decides how the
connection goes on.

**`fn storable_path(dir: &Path, rel: &str) -> Result<PathBuf, UploadError>`**

`dir` joined with an upload path, refusing segments this system would not store as a
plain file name (on Windows: drive or stream colons, wildcard characters, trailing dots
or spaces, device names).

`pub(…)` › **`ReplyAndClose(AdminResponse),`**

The response, then close: the rest of the request's frames cannot be trusted.

**`pub struct AdminServer`**

A running admin server. Dropping it stops it without waiting; prefer
[`AdminServer::shutdown`].

`impl AdminServer` › **`pub fn bind(`**

Binds the endpoint with `access` applied and starts serving. Refuses with
[`AdminError::InUse`] when another server is live there. Must be called inside a
tokio runtime.

`impl AdminServer` › **`pub fn bind_with_timeouts(`**

[`AdminServer::bind`] with other timeouts.

`impl AdminServer` › **`pub async fn shutdown(mut self)`**

Stops accepting, closes every connection and waits for their tasks.

**`async fn serve(mut conn: AdminStream, backend: &dyn AdminBackend, timeouts: ServerTimeouts)`**

One connection: `Hello`, then requests in order until the client leaves or breaks the
protocol. Nothing here affects other connections.

**`pub(crate) fn needs_own_method(req: &AdminRequest) -> bool`**

Requests that carry an upload or stream lines, so a plain `request` call cannot serve
them. Both clients refuse them through this one predicate; `Probe` streams lines
like `LogsTail`.

**`pub(crate) async fn dispatch(`**

The one dispatch both transports use: state gating and argument checks, then the
backend, then whatever the upload still owes. `io` must have been built from `req`.

**`fn check(state: DaemonState, req: &AdminRequest) -> Result<(), (ErrorCode, String)>`**

The rules every backend gets (spec §5.1): `Init`/`Join` only while uninitialised;
`ResetIdentity` only when removed or uninitialised, and confirmed; while uninitialised
only those, `Status`, config and logs; argument limits.

## `crates/mesh-admin/src/transport.rs`

**Module**

Where the admin endpoint lives and who may open it (spec §5.2).

**`pub trait AdminIo: AsyncRead + AsyncWrite + Unpin + Send {}`**

A byte stream to or from the admin endpoint.

`pub enum Endpoint` › **`Socket(PathBuf),`**

A Unix domain socket at this path.

`pub enum Endpoint` › **`Pipe(String),`**

A named pipe with this full name (`\\.\pipe\...`).

**`pub enum Access`**

Who besides the daemon's own account may open the endpoint.

`pub enum Access` › **`CurrentUserOnly,`**

Unix: mode `0600`. Windows: the daemon's account and Administrators.

`pub enum Access` › **`UnixGroup { group: String },`**

Unix: mode `0660`, group set to this group (`meshnode` on Linux, `admin` on macOS).

`pub enum Access` › **`WindowsUser { sid: String },`**

Windows: the daemon's account, Administrators, and this user SID
(`[admin] windows_user_sid`).

**`pub fn default_data_dir() -> PathBuf`**

The OS default data directory: Linux `/var/lib/meshnode`, Windows
`%ProgramData%\meshnode`, macOS `/Library/Application Support/meshnode`.

**`pub const START_ERROR_FILE: &str = "start-error.txt";`**

The file in the data directory that holds why the last start was refused for
incompatible data (written by the daemon, removed by its next successful start), so that
clients can say why no daemon answers.

**`pub fn start_error(data_dir: &Path) -> Option<String>`**

The first line of `<data_dir>/start-error.txt`, when there is one. A file that exists
but cannot be read is reported as `(start error unreadable: <error>)` rather than
hidden, except on Unix when permission is denied: there that is what a user outside the
data directory's group always gets, file or not, so whether the daemon refused is
unknown and nothing is reported (see [`access_denied`]).

**`pub fn access_denied(data_dir: &Path) -> bool`**

Whether this user is denied access to the data directory's admin endpoint (Linux: the
service's directory is `0750 meshnode:meshnode` and the user is not, or not yet, in the
group). Always `false` on Windows.

**`pub fn endpoint_for(data_dir: &Path) -> Endpoint`**

The admin endpoint for a data directory. Unix: `<data>/admin.sock`. Windows:
`\\.\pipe\meshnode-admin` for the default data directory, else
`\\.\pipe\meshnode-admin-<first 8 hex of blake3(canonical data dir)>`.

**`fn canonical(dir: &Path) -> String`**

The canonical form of a directory, for naming its pipe: the resolved path when it
exists, else the absolute path; without the `\\?\` prefix of a drive path, and
lowercase, since Windows paths ignore case.

**`pub async fn connect_raw(endpoint: &Endpoint) -> Result<AdminStream, AdminError>`**

Opens a raw stream to the endpoint, without the `Hello` exchange.
[`AdminError::NotRunning`] when nothing listens there.

**`pub(crate) fn bind(endpoint: &Endpoint, access: &Access) -> Result<Listener, AdminError>`**

Binds the platform listener for an endpoint, with its access control applied.

`mod start_error_tests` › **`fn start_error_in_a_directory_without_access_is_unknown()`**

A data directory this user may not search (Linux: not in the `meshnode` group):
whether the daemon refused is unknown, so nothing is reported.

## `crates/mesh-admin/src/transport_unix.rs`

**Module**

The admin endpoint as a Unix domain socket, protected by its file mode and group.

**`static BIND_SEQ: AtomicU32 = AtomicU32::new(0);`**

Distinguishes concurrent binds in one process.

`impl Listener` › **`pub(crate) fn bind(path: &Path, access: &Access) -> Result<Listener, AdminError>`**

Binds the socket, replacing a stale socket file nobody answers on;
[`AdminError::InUse`] if another server answers there or wins a race for the path.

The socket is bound inside a fresh `0700` directory, given its mode and group
there, and only then linked to `path`, so it is never reachable with looser
permissions. The link does not replace an existing file.

**`fn probe_live(path: &Path) -> io::Result<bool>`**

Whether a server listens on the socket at `path`. The probe connects without
blocking: a Unix-socket connect either completes, is refused (nobody listens: a stale
file), or would block only because a live listener's backlog is full.

**`fn restrict(path: &Path, access: &Access) -> Result<(), AdminError>`**

Mode `0600`, or `0660` with the socket's group set to `group`.

**`pub(crate) async fn connect(path: &Path) -> Result<AdminStream, AdminError>`**

Connects to the socket; a missing socket or one nobody listens on is
[`AdminError::NotRunning`].

## `crates/mesh-admin/src/transport_windows.rs`

**Module**

The admin endpoint as a Windows named pipe. Its DACL, built from SDDL, grants access to
the daemon's own account (read from the process token), Administrators and, with
[`Access::WindowsUser`], one more user; its owner is the daemon's account. Remote
clients are refused. Before talking to a pipe, the client checks which account serves
it, so a pipe squatted by another user is not trusted.

**`const BUSY_RETRY: Duration = Duration::from_millis(50);`**

While every pipe instance is taken, the client retries this often, for this long.

**`const LOCAL_SERVICE: &str = "S-1-5-19";`**

Accounts a daemon may run as besides the client's own user.

`pub(…)` › **`next: Option<NamedPipeServer>,`**

The instance waiting for the next client. One always exists while serving, so a
client finds the pipe (and waits for a slot) rather than seeing it missing.

`impl Listener` › **`pub(crate) fn bind(name: &str, access: &Access) -> Result<Listener, AdminError>`**

Creates the first instance of the pipe; [`AdminError::InUse`] if the pipe exists.

**`pub(crate) async fn connect(name: &str) -> Result<AdminStream, AdminError>`**

Opens the pipe and checks who serves it. A missing pipe is [`AdminError::NotRunning`];
a busy one is retried for a while, then [`AdminError::Busy`]; one served by an account
other than LocalService, LocalSystem or the current user is [`AdminError::Untrusted`].

**`fn trusted_server(account: &str, current: &str) -> bool`**

Whether a pipe served by `account` may be trusted by a client running as `current`.

**`fn server_account(pipe: HANDLE) -> io::Result<String>`**

The account serving a pipe: the user of the server process's token, or, when this
client may not open that process or its token (a service account's process), the
pipe's owner, which the daemon sets to its own account and which another user cannot
set to one of the trusted accounts.

**`fn pipe_sddl(own_sid: &str, access: &Access) -> Result<String, AdminError>`**

`O:<daemon>D:P(A;;GA;;;<daemon>)(A;;GA;;;BA)[(A;;GA;;;<user>)]`: owned by the daemon's
account, with a protected DACL giving full access to it, Administrators and the
optional extra user.

**`fn valid_sid(s: &str) -> bool`**

`S-1-<digits>(-<digits>)*`, so nothing else can reach the SDDL string.

**`fn valid_account_sid(s: &str) -> bool`**

A SID of an individual account: `S-1-5-21-…` (local or domain user) or `S-1-12-1-…`
(Entra ID user). Groups and well-known SIDs (Everyone, Users, …) are refused: the extra
pipe user must be one person.

**`struct SecurityDescriptor(PSECURITY_DESCRIPTOR);`**

A self-relative security descriptor allocated by
`ConvertStringSecurityDescriptorToSecurityDescriptorW`.

**`unsafe fn take_local_wide(p: *mut u16) -> String`**

Takes ownership of a `LocalAlloc`ed, NUL-terminated wide string.

# Safety
`p` must be such a string, not used afterwards.

**`fn current_user_sid() -> io::Result<String>`**

The string SID of the account this process runs as (S-1-5-19 under LocalService).

**`fn token_user_sid(process: HANDLE) -> io::Result<String>`**

The user SID of a process's token.

`mod tests` › **`fn dacl_of(client: &tokio::net::windows::named_pipe::NamedPipeClient) -> String`**

The pipe's DACL as SDDL, read through a client handle.

`mod tests` › **`fn sddl_token(sid: &str) -> &str`**

How SDDL writes a local account's SID: the machine's built-in Administrator (RID 500,
the account CI runners use) and Guest (RID 501) print as the aliases `LA` and `LG`.

## `crates/mesh-admin/tests/admin.rs`

**Module**

`mesh-admin` over a real socket / named pipe with a fake backend.

**`type Upload = (String, Vec<(FileMeta, Vec<u8>)>);`**

An upload the fake received: service name and files in order.

`struct Fake` › **`save_dir: PathBuf,`**

`DeployStatic` named `saved` is written here with `save_files`.

**`fn expected_response(req: &AdminRequest) -> AdminResponse`**

A distinct typed answer per request, covering every response variant.

**`async fn raw_hello(d: &Daemon) -> AdminStream`**

A raw connection that has done the `Hello` exchange.

**`async fn next_response(s: &mut AdminStream) -> Option<AdminResponse>`**

The next frame, `None` once the daemon closed the connection (EOF or reset).

**`async fn expect_rejected(d: &Daemon, files: Vec<FileMeta>, data: Vec<Vec<u8>>)`**

Sends a `DeployStatic` on a raw connection and expects `InvalidArgument`, then the
connection closed.
