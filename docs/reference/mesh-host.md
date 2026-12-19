# mesh-host: code reference

The source comments of this area, moved here when comments were removed from the code
(2026-12-13). Each entry names the declaration or line the comment was attached to.

## `crates/mesh-host/Cargo.toml`

**`test-hooks = [`** (note)

Test-only helpers: `Daemon::start_with` (fast node timings, loopback binding, quick
deployer rescans).

## `crates/mesh-host/src/config.rs`

**Module**

`<data>/meshd.toml` (spec §6.1): load, save, and `config get` / `config set`.

**`pub const CONFIG_FILE: &str = "meshd.toml";`**

The config file's name inside the data directory.

**`pub const KEYS: [&str; 9] = [`**

Every key `config get` lists and `config set` accepts, in listing order.

**`const MAX_PERIODIC_WAKE_S: u32 = 600;`**

The longest `[android] periodic_wake_s`: 10 min, well inside the 15-min alarm.

**`pub struct HostConfig`**

The contents of `meshd.toml`. Missing fields take their defaults.

`pub struct HostConfig` › **`pub name: String,`**

This node's member name (set by `init` / `join`).

`pub struct HostConfig` › **`pub relay: String,`**

`"default"`, `"disabled"` or an `https://` relay URL.

`pub struct HostConfig` › **`pub log_level: String,`**

`trace` … `error`; `RUST_LOG` overrides it.

`pub struct HostConfig` › **`pub android: AndroidConfig,`**

Android only (spec §5.3); left out of the file while it has the defaults.

`pub struct GatewaySection` › **`pub ports: BTreeMap<u16, String>,`**

Mapped port to the service it serves.

`pub struct ServicesSection` › **`pub max_memory_mb: Option<u32>,`**

The WASM memory budget; unset is half of physical RAM, capped at 4096.

`pub struct AdminSection` › **`pub windows_user_sid: Option<String>,`**

Windows: a user SID also allowed on the admin pipe (set by `service install`).

**`pub struct AndroidConfig`**

`[android]`: the power policy and the optional wake lock on each 15-min alarm.

`pub struct AndroidConfig` › **`pub periodic_wake_s: u32,`**

Seconds to hold a wake lock on each wall-clock alarm (`Balanced`); 0 is off.

**`mod port_map`**

TOML keys are strings: the port map is stored as `{ "7801" = "sync" }`.

`impl HostConfig` › **`pub fn load_or_default(dir: &Path) -> Result<HostConfig, ConfigError>`**

Reads `<dir>/meshd.toml`, or returns the defaults when it does not exist. The
result is validated.

`impl HostConfig` › **`pub fn save(&self, dir: &Path) -> Result<(), ConfigError>`**

Writes `<dir>/meshd.toml` atomically (temp file, fsync, rename).

`impl HostConfig` › **`pub fn validate(&self) -> Result<(), ConfigError>`**

Checks every field against the rules of `config set`.

`impl HostConfig` › **`pub fn entries(&self) -> Vec<(String, String)>`**

Every key and its value as `config set` takes it.

`impl HostConfig` › **`pub fn get(&self, key: &str) -> Option<String>`**

One key's value as `config set` takes it; `None` for an unknown key.

`impl HostConfig` › **`pub fn set(&mut self, key: &str, value: &str) -> Result<bool, ConfigError>`**

Validates and applies one setting. Returns whether it takes effect only after a
restart (`gateway.*`, `relay`, `discovery`, `log_level`, `services.*`, `admin.*`);
`name` and `tags` the daemon applies at once.

`impl HostConfig` › **`pub fn relay_choice(&self) -> RelayChoice`**

The relay setting for the node.

**`fn parse_list(value: &str) -> Vec<String>`**

A comma-separated list; empty entries are dropped.

**`fn member_info(name: &str, tags: &[String]) -> Result<(), String>`**

Checks a name and tags with the member-info limits.

## `crates/mesh-host/src/daemon.rs`

**Module**

The daemon (spec §6.3): a node with its services, the localhost gateway and the admin
API, or, without a mesh yet, the admin API alone. It answers every admin request.

**`const SHUTDOWN_LIMIT: Duration = Duration::from_secs(20);`**

The whole shutdown (spec §6.3).

**`const SERVICES_RELEASE: Duration = Duration::from_secs(3);`**

How long to wait for the last other holders of the services (a WASM blocking thread, an
in-flight `httpfwd` request) to let go.

**`const WAKE_LIMIT: Duration = Duration::from_secs(10);`**

How long [`Daemon::wake`] waits for the catch-up.

**`const POLICY_SAVE: Duration = Duration::from_secs(3);`**

How long shutdown waits for a pending save of the power policy.

**`const KEPT_ON_RESET: [&str; 4] = [CONFIG_FILE, "logs", "admin.sock", LOCK_FILE];`**

Entries of the data directory that `ResetIdentity` keeps.

`impl DaemonError` › **`pub fn is_incompatible(&self) -> bool`**

True when the data (or `meshd.toml`) was written by an incompatible Meshnode
version or is invalid for this one: the daemon must refuse, not retry. In
`meshd.toml` that is an unparsable file or unknown key (`Parse`) and a value this build
does not accept (`Invalid`, e.g. one a newer build added); failing to read it is not.

**`pub fn record_start_failure(data_dir: &Path, err: &DaemonError)`**

After a failed start: when `err` is an incompatible-data refusal, its message goes to
`<data_dir>/start-error.txt` for `meshd status` and the desktop app; any other failure
removes the file, so it never names a stale cause. Hosts that load `meshd.toml`
themselves call this for a load error too.

**`struct StartOptions`**

Settings that only tests change.

**`pub struct TestOptions`**

Test-only start settings for [`Daemon::start_with`].

`pub struct TestOptions` › **`pub wall: Option<mesh_core::DynClock>,`**

The node's wall clock (`None`: the system clock).

`impl TestOptions` › **`pub fn fast() -> TestOptions`**

Fast node timings, the node bound to `127.0.0.1:0`, quick deployer rescans.

**`pub struct HostStatus`**

What an embedding host shows (Android notification, placeholder page).

`pub struct HostStatus` › **`pub node_id: Option<String>,`**

Hex, while a node runs.

`pub struct HostStatus` › **`pub mesh_name: Option<String>,`**

The mesh id in hex (a mesh has no other name), while a node runs.

`pub struct HostStatus` › **`pub services_hosted: u32,`**

The services this node serves itself (ready here).

`pub struct HostStatus` › **`pub peers_online: u32,`**

Other members online.

`pub struct HostStatus` › **`pub gateway_ports: Vec<u16>,`**

The gateway's listening ports: the main one first, then the mapped ones.

**`pub struct Daemon`**

A running daemon. Stop it with [`Daemon::shutdown`] or [`Daemon::run_until`].

`struct Inner` › **`_lock: DataLock,`**

Held for the daemon's lifetime (taken first in `start`).

`struct Inner` › **`cfg: tokio::sync::Mutex<HostConfig>,`**

Serializes changes of `meshd.toml`.

`struct Inner` › **`transition: tokio::sync::Mutex<()>,`**

Serializes Init, Join, ResetIdentity and shutdown.

`struct Inner` › **`handle: Mutex<Option<NodeHandle>>,`**

The running node, for the synchronous [`AdminBackend::state`].

`struct Inner` › **`gateway_addrs: Mutex<Vec<(SocketAddr, Option<String>)>>,`**

The gateway's listeners while it runs: the main one (`None`) first.

`struct Inner` › **`rt: tokio::runtime::Handle,`**

The runtime the daemon started on (for work started from synchronous calls).

`struct Inner` › **`power: Arc<Power>,`**

The power state and wake locks; applied to every node started.

`struct Inner` › **`periodic_wake_s: u32,`**

`[android] periodic_wake_s`, as started.

`struct Inner` › **`policy_save: Mutex<Option<tokio::task::JoinHandle<()>>>,`**

The latest save of `[android] power` started by `set_power`.

**`struct Running`**

The node and what runs on it.

**`enum Stopped`**

How [`Inner::stop_node`] ended.

`enum Stopped` › **`Clean,`**

Nothing runs any more (or nothing ran).

`enum Stopped` › **`ServicesInUse,`**

The node was stopped, but the services were still in use and were not shut down.

`enum Stopped` › **`Busy,`**

The node could not be taken in time: it may still be running.

**`enum How`**

How the node comes up.

`impl Daemon` › **`pub async fn start(data_dir: PathBuf, cfg: HostConfig) -> Result<Daemon, DaemonError>`**

Prepares the data directory (creating it, emptying `tmp/`), then, if it holds a
mesh, starts the node, its services and the gateway; finally serves the admin API.
Without a mesh only the admin API runs (`Uninitialised`) until `Init` or `Join`.

`impl Daemon` › **`pub async fn start_opts(`**

[`Daemon::start`] with host-specific options.

`impl Daemon` › **`pub async fn start_with(`**

[`Daemon::start`] with test timings and bindings.

`impl Daemon` › **`async fn start_inner(`**

[`Daemon::start_serving`], then `start-error.txt` recorded (an incompatible
refusal) or removed (a successful start or any other failure).

`impl Daemon` › **`pub fn endpoint(&self) -> &Endpoint`**

The admin endpoint this daemon serves.

`impl Daemon` › **`pub fn gateway_addr(&self) -> Option<SocketAddr>`**

The gateway's main listener, while it runs.

`impl Daemon` › **`pub async fn run_until(self, shutdown: impl Future<Output = ()>)`**

Waits for `shutdown` (Ctrl-C, SIGTERM, a service stop), then shuts down.

`impl Daemon` › **`pub async fn shutdown(self)`**

Stops accepting admin connections, then stops the gateway, the services and the
node, within 20 s.

`impl Daemon` › **`pub async fn wake(&self, reason: WakeReason) -> WakeOutcome`**

Catches up now (Android: alarm, network change, boot, incoming push): redials and
syncs with every connected peer, for at most 10 s (the rest goes on in the
background). Holds the `"catchup"` wake lock meanwhile and, on an alarm, the
`"alarm"` lock for its timeout, as the power policy says. Without a running node it
does nothing.

`impl Daemon` › **`pub fn network_changed(&self)`**

The device's network changed: rebinds and redials now. Without a running node it
does nothing.

`impl Daemon` › **`pub fn set_power(&self, state: PowerState)`**

Records the power state (policy, charging, screen) and applies it: in Saver with
the screen off, inbound `httpfwd` answers 503 and the incoming-traffic catch-up is
off; the `"always"` / `"charging"` wake lock is taken or let go. The state is kept
across node starts and applies to each. A new policy is saved to `meshd.toml`
(`[android] power`), so that it survives a restart.

`impl Daemon` › **`pub fn power_state(&self) -> PowerState`**

The power state in force.

`impl Daemon` › **`pub fn in_process_admin(&self) -> InProcessAdmin`**

The admin API, called in-process (no socket).

`impl Daemon` › **`pub fn status(&self) -> HostStatus`**

What `Status` reports, summarised. While a node starts or stops, its details may be
missing.

`impl Daemon` › **`pub fn requests_in_flight(&self) -> u32`**

Inbound `httpfwd` streams being served (counted only with a wake-lock sink).

`impl Daemon` › **`pub fn node_handle_for_test(&self) -> Option<NodeHandle>`**

The running node's handle.

`impl Daemon` › **`pub async fn network_changes_for_test(&self) -> u64`**

iroh network-change calls completed by the running node (0 without one).

`impl Daemon` › **`pub async fn httpfwd_served_for_test(&self) -> u64`**

`httpfwd` requests the running node answered (0 without one).

**`pub fn wipe_identity(dir: &Path) -> io::Result<()>`**

Deletes everything in the data directory but `meshd.toml` and the logs (what
`reset-identity` does; the CLI uses it when no daemon runs).

**`fn prepare_dirs(data: &Path) -> io::Result<()>`**

Creates the log and staging directories; empties the staging directory.

**`async fn served(endpoint: &Endpoint) -> bool`**

Whether a daemon already serves `endpoint`.

**`fn access_for(cfg: &HostConfig) -> Access`**

Who may open the admin endpoint (spec §5.2).

`impl Inner` › **`async fn start_node(`**

Starts the node, its services and the gateway, and installs them. A gateway that
cannot start is returned as the error while the rest keeps running.

`impl Inner` › **`async fn stop_node(&self, deadline: Instant) -> Stopped`**

Stops the gateway, the services and the node, if running, by `deadline`.

`impl Inner` › **`fn catch_up_after(&self, state: &PowerState) -> Option<Duration>`**

The incoming-traffic catch-up for `state`: on with `Periodic::Driven`, except while
Saver pauses serving.

`impl Inner` › **`fn apply_power(&self, run: &Running)`**

Applies the current power state to a running node.

`impl Inner` › **`fn with_node(self: &Arc<Self>, f: impl FnOnce(&Inner, &Running) + Send + 'static)`**

Calls `f` with the running node, if any: at once when the node is free, otherwise
on a task once the start or stop in progress ends.
`f` runs inside the daemon's runtime, even when called from a foreign thread
(the node spawns work from it).

`impl Inner` › **`fn save_policy(self: &Arc<Self>)`**

Saves the current power policy to `meshd.toml` if it differs, on a task (the
latest policy wins when calls overlap). Shutdown waits for the last one.

**`async fn release(mut services: Arc<Services>, until: Instant) -> Option<Services>`**

Waits until `services` has no other holder, then takes it.

**`struct Backend(Weak<Inner>);`**

What the admin server holds: a weak reference, so that dropping the [`Daemon`] stops
everything.

`mod tests` › **`async fn reset_refused_while_the_node_is_busy()`**

`reset-identity` must not wipe the data directory when the node could not be taken
(here: a read guard on `run` stands in for a request still using it).

## `crates/mesh-host/src/daemon/requests.rs`

**Module**

Answers to admin requests: the [`AdminBackend`] impl of [`Daemon`].

**`pub(super) struct Fail(pub(super) ErrorCode, pub(super) String);`**

An error answer: its code and message.

`impl Daemon` › **`pub(super) fn status_info(`**

The answer to `Status`, from the running node (if any) and `meshd.toml` (if
available: it is the fallback for this node's name and tags).

`impl Daemon` › **`async fn init(&self, name: String, ticket: Option<InviteTicket>) -> AdminResponse`**

`Init` (no ticket) or `Join`: starts the node in place and records the name.

`impl Daemon` › **`async fn reset_identity(&self) -> AdminResponse`**

Stops the node and deletes everything in the data directory but `meshd.toml` and
the logs (the server allows this only when removed or uninitialised).

`impl Daemon` › **`async fn node_request(`**

A request that needs the running node.

`impl Daemon` › **`async fn node_request(`** › `SetInfo`, `SetTagsOf` (note)

`info/<id>` in the store is the authority for a member's name and tags, since any
member may change another's tags. Only the fields the request carries are handed to
`Node::set_info`, so renaming a device keeps tags another member gave it. `meshd.toml`
still records the values, but a stale copy there is never republished. `config_set`
does the same: `name` publishes only the name and `tags` only the tags.

`impl Daemon` › **`async fn remember_info(`**

Writes this node's own name and tags to `meshd.toml` after the node took them.

`impl Daemon` › **`async fn save_info(&self, cfg: &mut HostConfig, new: HostConfig) -> Result<(), Fail>`**

Saves `new` to `meshd.toml` and installs it into the locked `cfg`.

`impl Daemon` › **`async fn deploy_static(`**

Receives the uploaded files into a fresh directory under `<data>/tmp`, deploys
them, and deletes the directory.

**`pub(super) async fn save_config(cfg: &HostConfig, dir: &Path) -> Result<(), String>`**

Writes `meshd.toml` on a blocking thread.

**`pub(super) fn wipe(dir: &Path) -> io::Result<()>`**

Deletes every entry of `dir` except [`KEPT_ON_RESET`]. Retries briefly: on Windows a
file closed a moment ago may still be in use.

**`fn resolve_member(node: &Node, prefix: &str) -> Result<NodeId, Fail>`**

The one member whose id (lowercase hex) starts with `prefix`; the rule of
`meshd remove`.

**`async fn probe(`**

Answers `Probe`: `count` pings to `peer`, one line each, until the client leaves.

## `crates/mesh-host/src/lib.rs`

**Module**

`mesh-host`: the platform-neutral Meshnode host — data directory and `meshd.toml`,
logging, and the [`Daemon`] that runs a node, its services, the localhost gateway and
the admin API, plus the Android hooks (periodic wake, power policy).

## `crates/mesh-host/src/lock.rs`

**Module**

The data directory's advisory lock `<data>/meshd.lock`: held by the daemon for its whole
lifetime and by each local CLI operation (`init`, `join`, `reset-identity`) for its
duration, so two of them never work on one data directory at once.

**`pub const LOCK_FILE: &str = "meshd.lock";`**

The lock file's name inside the data directory.

**`pub struct DataLock`**

An exclusive lock on a data directory, released when dropped (or when the process ends).

`impl DataLock` › **`pub fn acquire(data_dir: &Path) -> Result<DataLock, LockError>`**

Takes the lock without waiting. The directory must exist.

`impl Drop for DataLock` › **`fn drop(&mut self)`**

Unlocks explicitly: closing the file alone releases the lock only once no copy of
its descriptor is left, and a process spawned meanwhile holds one until it execs.

`mod tests` › **`fn drop_releases_the_lock_while_a_copy_is_open()`**

A process spawned while the lock is held shares its open file description until it
execs; dropping the lock must release it anyway. The clone stands in for that copy.

## `crates/mesh-host/src/logging.rs`

**Module**

Logging (spec §6.5): `tracing` to stdout and to a daily rolling file
`<data>/logs/meshd.log.<date>`, 7 files kept. `RUST_LOG` overrides the level. Also
answers `LogsTail` from those files.

**`pub const LOG_PREFIX: &str = "meshd.log";`**

The log files' name before the date suffix.

**`pub const LOG_FILES_KEPT: usize = 7;`**

Daily files kept.

**`const FOLLOW_POLL: Duration = Duration::from_millis(250);`**

How often a following `LogsTail` looks for new lines.

**`const LINES_PER_FRAME: usize = 1000;`**

Lines per `LogLines` frame.

**`const READ_CHUNK: u64 = 1024 * 1024;`**

Bytes read per look at a log file.

**`const TAIL_CHUNK: u64 = 64 * 1024;`**

Chunk size when reading a log file backwards.

**`const MAX_TAIL_READ: u64 = 64 * 1024 * 1024;`**

Most bytes read backwards for the initial tail.

**`const QUIETED: &[&str] = &["iroh_blobs::store::gc=warn"];`**

Directives added after the `log_level` setting by default. The blob GC callback
(mesh-core `Sweep::on_run`) aborts every run unless a sweep was asked for, and
iroh-blobs logs each abort at INFO: one line every `blob_gc_tick` (30 s), about 2,880
a day. `RUST_LOG` replaces these along with the level.

**`fn default_directives(level: &str) -> String`**

`level` followed by [`QUIETED`], comma-separated: the filter used when `RUST_LOG` is unset.

**`pub struct LoggingGuard`**

Keeps the file writer flushing; drop it last, when the process ends.

**`pub fn init(data_dir: &Path, level: &str) -> LoggingGuard`**

Installs the global subscriber: stdout, plus the rolling file when the log directory
can be created (otherwise stdout only, with a warning). `level` is the `log_level`
setting; `RUST_LOG`, when set, wins. A second call leaves the first subscriber in place.

**`pub type ExtraLayer = Box<dyn Layer<Registry> + Send + Sync + 'static>;`**

A layer added to the global subscriber by [`init_with`] (e.g. Android's logcat).

**`pub fn init_with(data_dir: &Path, level: &str, extra: Option<ExtraLayer>) -> LoggingGuard`**

[`init`], with `extra` also receiving every event that passes the level filter.

**`fn file_layer<S, W>(writer: W) -> impl Layer<S>`**

The log file's `fmt` layer: no ANSI colours, span fields formatted by [`PlainFields`].

**`struct PlainFields(DefaultFields);`**

`DefaultFields` under its own type. `tracing-subscriber` caches a span's formatted fields
in the span's extensions keyed by the field formatter's type, and the first layer to see
the span fills that cache. With `DefaultFields` on both layers the file layer reused the
stdout layer's ANSI-coloured fields, so escape codes landed in the log files. A distinct
type gives the file layer its own uncoloured cache entry.

**`pub(crate) async fn tail(`**

Answers `LogsTail`: the last `lines` lines of the newest log file in `dir`, then, with
`follow`, new lines (also from a newer file once the day rolls over) until the client
disconnects.

**`fn newest_log(dir: &Path) -> io::Result<Option<PathBuf>>`**

The newest `meshd.log.<date>` file in `dir` (dates sort by name).

**`fn last_lines(path: &Path, n: usize) -> io::Result<(Vec<String>, u64)>`**

The last `n` complete lines of `path`, and the offset just after them (a partial last
line is left for following).

**`fn new_lines(`**

Complete lines added to `cur` after `pos`; once `cur` has nothing new and a newer file
exists, that file's lines from its start.

**`fn read_from(path: &Path, pos: u64) -> io::Result<(Vec<String>, u64)>`**

Complete lines of `path` from `pos` (at most [`READ_CHUNK`] bytes; a longer line comes
in pieces), and the offset after them. A file that shrank is read from 0; one that
vanished reads as empty.

## `crates/mesh-host/src/options.rs`

**Module**

Host-specific start options: what differs between a desktop daemon and an embedded host.

**`pub struct HostOptions`**

Options that differ between hosts; the default is the desktop daemon.

`pub struct HostOptions` › **`pub admin_socket: bool,`**

Serve the admin API on `<data>/admin.sock` (or the named pipe).

`pub struct HostOptions` › **`pub power: Option<Arc<dyn WakeLockSink>>,`**

Wake locks for the power policy (Android); `None` takes none.

`pub struct HostOptions` › **`pub product_version: String,`**

The product version the node reports to peers (`NodeConfig::product_version`) and
`Status` reports as the daemon version. A host sets its own package version, which
`scripts/set-version.sh` maintains; empty by default (peers then see no version).

## `crates/mesh-host/src/paths.rs`

**Module**

Where the daemon keeps its data (spec §6.1).

**`pub const DATA_ENV: &str = "MESHD_DATA";`**

The environment variable that overrides the default data directory.

**`pub fn default_data_dir() -> PathBuf`**

`MESHD_DATA` when set, else the OS default: Linux `/var/lib/meshnode`, Windows
`%ProgramData%\meshnode`, macOS `/Library/Application Support/meshnode`.

**`pub fn logs_dir(data: &Path) -> PathBuf`**

`<data>/logs`: the daily rolling log files.

**`pub fn tmp_dir(data: &Path) -> PathBuf`**

`<data>/tmp`: staging for static uploads, emptied at start.

**`pub fn write_start_error(data: &Path, message: &str) -> std::io::Result<()>`**

Records why a start was refused in `<data>/start-error.txt` (atomically), for
`meshd status` and the desktop app while no daemon answers.

**`pub fn clear_start_error(data: &Path) -> std::io::Result<()>`**

Removes `<data>/start-error.txt` (a start succeeded, or failed for another reason); a
missing file is fine.

## `crates/mesh-host/src/power.rs`

**Module**

Android hooks: how periodic work is driven, the power policy and its wake locks
(spec §5.2, §5.3). The policy decision is the pure [`wake_lock_for`]; [`Power`] holds
the locks it decides on through the host's [`WakeLockSink`].

**`pub enum Periodic`**

How periodic work is scheduled.

`pub enum Periodic` › **`Timers,`**

The host runs its own timers.

`pub enum Periodic` › **`Driven,`**

The embedding platform also drives periodic work: catch-up runs on
[`Daemon::wake`](crate::Daemon::wake) and on incoming traffic after
[`CATCH_UP_AFTER`] of silence. The node's own timers keep running.

**`pub const CATCH_UP_AFTER: Duration = Duration::from_secs(60);`**

Silence after which incoming traffic triggers a catch-up (`Periodic::Driven`).

**`pub trait WakeLockSink: Send + Sync`**

Holds and releases the platform's wake locks, as the host tells it. One lock per tag;
`acquire` on a tag already held refreshes its timeout; `release` releases it whatever
the number of `acquire`s. `max_ms == u64::MAX` means no timeout.

Both are called on async tasks and while the host holds an internal lock, so an
implementation must not block and must not call back into the [`Daemon`](crate::Daemon)
(hand the work to another thread instead).

**`pub enum PowerPolicy`**

`meshd.toml` `[android] power`.

**`pub struct PowerState`**

The power state the platform reports.

**`pub enum LockActivity`**

What a wake lock would be taken for.

`pub enum LockActivity` › **`Request,`**

Serving an incoming request.

`pub enum LockActivity` › **`CatchUp,`**

A catch-up ([`Daemon::wake`](crate::Daemon::wake)).

`pub enum LockActivity` › **`Alarm`**

The 15-minute wall-clock alarm.

**`pub enum WakeReason`**

Why the platform calls [`Daemon::wake`](crate::Daemon::wake).

**`pub(crate) const REQUEST_LINGER: Duration = Duration::from_secs(30);`**

How long the request lock is kept after the last request ends.

**`const REQUEST_TIMEOUT_MS: u64 = MAX_TIMEOUT_MS;`**

The longest a service request may run: the request lock's timeout is this plus
[`REQUEST_LINGER`].

**`pub fn wake_lock_for(`**

The wake lock (tag, timeout in ms) to hold for `activity` in `state`, if any.

**`pub fn saver_paused(state: &PowerState) -> bool`**

Whether inbound `httpfwd` and the incoming-traffic catch-up are paused.

**`fn standing_lock(state: &PowerState) -> Option<(&'static str, u64)>`**

The lock held for as long as the host runs, whatever it does: `"always"` or
`"charging"`.

**`pub(crate) struct Power`**

The power state and the wake locks held through the sink. Without a sink it only
keeps the state.

`struct PowerSt` › **`standing: Option<&'static str>,`**

`"always"` / `"charging"`, while held.

`struct PowerSt` › **`in_flight: u32,`**

Inbound streams being served.

`struct PowerSt` › **`catchups: u32,`**

Wakes in progress, and whether they hold `"catchup"`.

`struct PowerSt` › **`linger_gen: u64,`**

Bumped whenever a pending request release is scheduled or cancelled.

`struct PowerSt` › **`closed: bool,`**

After [`Power::close`] nothing is acquired any more.

**`pub(crate) struct CatchUpGuard(Arc<Power>);`**

One wake in progress: the last one to end releases `"catchup"`.

`impl Power` › **`pub(crate) fn set_state(&self, state: PowerState) -> PowerState`**

Records `state` and takes or lets go of the standing lock to match it. Returns the
previous state.

`impl Power` › **`pub(crate) fn apply_standing(&self)`**

Takes the standing lock the current state calls for (after start).

`impl Power` › **`fn take_request(&self, st: &mut PowerSt)`**

Takes (or refreshes) `"request"` if the policy calls for it.

`impl Power` › **`fn take_catchup(&self, st: &mut PowerSt)`**

Takes (or refreshes) `"catchup"` if the policy calls for it.

`impl Power` › **`pub(crate) fn catch_up_lock(self: &Arc<Self>) -> CatchUpGuard`**

Marks a wake in progress for the guard's lifetime, holding `"catchup"` if the
policy calls for it. Overlapping wakes share the lock.

`impl Power` › **`pub(crate) fn alarm(self: &Arc<Self>, periodic_wake_s: u32)`**

The `"alarm"` lock, held for its full timeout from now (a later alarm restarts it).

`impl Power` › **`pub(crate) fn activity(self: &Arc<Self>, a: Activity)`**

An inbound stream started or ended (the `httpfwd` slot's activity callback).

`impl Power` › **`pub(crate) fn in_flight(&self) -> u32`**

Inbound streams being served.

`impl Power` › **`pub(crate) fn close(&self)`**

Cancels pending releases and releases every lock held. Nothing is acquired after.
Idempotent.

`mod tests` › **`fn expected(s: &PowerState, a: LockActivity) -> Option<(&'static str, u64)>`**

The table of spec §5.3, written out row by row.

`mod tests` › **`async fn settle()`**

Lets spawned tasks run at the current (paused) time.

`mod tests` › **`async fn request_lock_released_after_policy_change()`**

A request lock taken before a policy change is still let go after the linger.

`mod tests` › **`async fn request_lock_taken_when_standing_lock_drops()`**

Dropping the standing lock mid-request takes the request lock in its place.

## `crates/mesh-host/tests/android_hooks.rs`

**Module**

The Android hooks on real daemons: wake, the power policy's wake locks and Saver's
pause, the in-process admin API, and the `[android]` config section.

**`const T: Duration = Duration::from_secs(60);`**

Limit for any single await.

**`struct Rec(Mutex<Vec<String>>);`**

Records every acquire (`+tag:max`) and release (`-tag`).

`impl Rec` › **`fn of(&self, tag: &str) -> Vec<String>`**

The events for `tag` only.

**`fn free_port() -> u16`**

A loopback port nobody listens on right now.

**`fn phone() -> (HostOptions, Arc<Rec>)`**

An Android-like host: no admin socket, driven periodic work, wake locks recorded.

**`async fn wait_for<F, Fut>(what: &str, mut cond: F)`**

Polls `cond` until it holds; panics after [`T`].

**`async fn pair() -> (D, D, Arc<Rec>)`**

A desktop daemon `a` (initialised) and a phone daemon `b` (joined), both online.

**`async fn pair_with(wall_b: Option<DynClock>) -> (D, D, Arc<Rec>)`**

[`pair`] with `b`'s node on wall clock `wall_b`.

**`async fn counter_on(a: &D, b: &D)`**

`a` deploys the counter, placed on `b` only; waits until `b` serves it.

**`async fn http_get(addr: SocketAddr, host: &str, path: &str) -> (u16, String)`**

`(status, body)` of a GET through a gateway, with this Host header.

**`async fn incoming_after_silence_takes_catchup_lock()`**

Spec §5.3: Balanced holds the catch-up lock during the incoming-traffic catch-up too.

## `crates/mesh-host/tests/daemon.rs`

**Module**

Real daemons on temporary data directories, driven through their admin endpoints.

**`const T: Duration = Duration::from_secs(60);`**

Limit for any single await.

**`fn free_port() -> u16`**

A loopback port nobody listens on right now.

**`async fn init_with(name: &str, make_cfg: impl Fn() -> HostConfig) -> D`**

Starts a daemon with `make_cfg()` in a fresh data dir and runs Init. Init binds the
gateway itself and, when the port is taken, leaves the node running with an error, so
a `free_port` pick lost to a parallel test cannot be retried in place: stop that daemon
and start over with a fresh config (up to 3 attempts in all).

**`async fn wait_for<F, Fut>(what: &str, mut cond: F)`**

Polls `cond` until it holds; panics after [`T`].

**`async fn http_get(addr: SocketAddr, host: &str, path: &str) -> (u16, String)`**

`(status, body)` of a GET through a gateway, with this Host header.

**`async fn pair() -> (D, D)`**

A initialised, B joined through its daemon; both see each other online.

**`fn entries(dir: &Path) -> Vec<String>`**

Every entry of the data directory, by name.

**`fn unloadable_config_is_incompatible_but_unreadable_is_not()`**

A `meshd.toml` this build cannot take (an unknown key, or a value a newer build may
accept) is a refusal like incompatible data; failing to read it is not.

**`async fn peer_hex(d: &D) -> String`**

The id of `d`'s peer, as hex.

**`async fn probe_stops_when_the_client_leaves()`**

A client that leaves ends the probe: the daemon stops promptly and the probe does not
keep it busy.

**`async fn probe_streams_in_process()`**

`Probe` streams over the in-process transport like `LogsTail`.

**`async fn meshd_client_role_does_not_store_service_data()`**

Sub-spec 8a §3: a `mesh-host` daemon joined with a client ticket replicates only
`_mesh`. Its gateway serves a deployed site by forwarding it to a host, and its store
holds no service data.

**`async fn declare_fresh_through_daemon()`**

Ruling R6: `DeclareFresh` reaches the node (a founder has a full sync, so it is
accepted) and needs a mesh.
