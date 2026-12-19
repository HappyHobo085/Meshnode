# meshd: code reference

The source comments of this area, moved here when comments were removed from the code
(2026-12-13). Each entry names the declaration or line the comment was attached to.

## `apps/meshd/Cargo.toml`

**`test-hooks = ["mesh-host/test-hooks"]`** (note)

Test-only helpers: `Daemon::start_with` (fast node timings, loopback binding, quick
deployer rescans).

## `apps/meshd/src/cli.rs`

**Module**

The command line (spec §6.2), as clap derive types.

`pub struct Cli` › **`pub data: Option<PathBuf>,`**

The data directory (default: MESHD_DATA, else the operating system's default).

`pub enum Command` › **`Run`**

Run the daemon in the foreground.

`pub enum Command` › **`service: bool,`**

Started by the Windows service manager.

`pub enum Command` › **`Init`**

Found a new mesh with this node.

`pub enum Command` › **`Join`**

Join the mesh an invite ticket belongs to.

`pub enum Command` › **`ResetIdentity`**

Delete this node's identity after it was removed from its mesh.

`pub enum Command` › **`yes: bool,`**

Do not ask for confirmation.

`pub enum Command` › **`DeclareFresh`**

Declare this node up to date although it has not synced with a host for over 80
days (for a host left on its own). Deletions that other hosts already cleaned up
may come back.

`pub enum Command` › **`yes: bool,`**

Confirm the risk (required).

`pub enum Command` › **`Status`**

Show the daemon's state.

`pub enum Command` › **`Members`**

List the mesh's members.

`pub enum Command` › **`Invite`**

Print an invite ticket and its QR code.

`pub enum Command` › **`client: bool,`**

Invite a client (default: a host).

`pub enum Command` › **`ttl: u32,`**

How long the ticket stays valid: 30s, 15m, 2h, 1d or plain seconds.

`pub enum Command` › **`Remove { id_prefix: String },`**

Remove a member (a unique prefix of its id).

`pub enum Command` › **`Services`**

List the deployed services.

`pub enum Command` › **`Deploy(Deploy),`**

Deploy a service.

`pub enum Command` › **`SetPlacement`**

Change where a service runs.

`pub enum Command` › **`SetOutbound`**

Replace a WASM service's allowed outbound `host:port` list (none clears it).

`pub enum Command` › **`SetLimits`**

Change a service's limits (the ones not given keep their value).

`pub enum Command` › **`Undeploy { name: String },`**

Remove a service (its data stays until purged).

`pub enum Command` › **`Purge`**

Delete a service's data everywhere.

`pub enum Command` › **`yes: bool,`**

Do not ask for confirmation.

`pub enum Command` › **`Config(ConfigCmd),`**

Read or change meshd.toml.

`pub enum Command` › **`Logs`**

Show the daemon's log.

`pub enum Command` › **`value_parser = clap::value_parser!(u32).range(1..=i64::from(MAX_LOG_LINES)))]`**

How many of the last lines to show.

`pub enum Command` › **`follow: bool,`**

Keep showing new lines.

`pub enum Command` › **`Probe`**

Measure the round-trip time to a member (a unique prefix of its id) with `_ping`
requests sent straight to it.

`pub enum Command` › **`value_parser = clap::value_parser!(u32).range(1..=i64::from(MAX_PROBE_COUNT)))]`**

How many samples to take.

`pub enum Command` › **`interval: u32,`**

Time between samples (such as 100ms, 5s or 1m).

`pub enum Command` › **`timeout: u32,`**

How long one sample may take, connecting included (1s to 2m).

`pub enum Command` › **`Service(ServiceCmd),`**

Install or control meshd as an OS service (needs root / Administrator, except
status).

`pub enum ServiceCmd` › **`Install`**

Install the service for the data directory (--data) and start it.

`pub enum ServiceCmd` › **`from_package: bool,`**

Used only by package scripts: install although a system package owns the service.

`pub enum ServiceCmd` › **`admin_user: Option<String>,`**

Used only by the Windows installer: the account (`DOMAIN\user` or `user`) the
admin pipe admits.

`pub enum ServiceCmd` › **`Uninstall`**

Stop and remove the service; the data directory is kept unless --purge-data.

`pub enum ServiceCmd` › **`purge_data: bool,`**

Also delete the data directory.

`pub enum ServiceCmd` › **`from_package: bool,`**

Used only by package scripts: uninstall although a system package owns the service.

`pub enum ServiceCmd` › **`Start,`**

Start the installed service.

`pub enum ServiceCmd` › **`Stop,`**

Stop the installed service.

`pub enum ServiceCmd` › **`Status`**

Show whether the service is installed and running.

`pub enum ServiceCmd` › **`json: bool,`**

One JSON line: {"status": "running|stopped|starting|stopping|not-installed",
"dataDir": the installed service's data directory, or null}.

`pub enum Deploy` › **`Wasm`**

Deploy a WASM component.

`pub enum Deploy` › **`outbound: Vec<String>,`**

Hosts and ports the service may connect to, as host:port,..

`pub enum Deploy` › **`Static`**

Deploy a directory as a static site.

`pub enum ConfigCmd` › **`Get`**

Print one key, or all of them.

`pub enum ConfigCmd` › **`Set { key: String, value: String },`**

Change a key.

**`pub struct PlacementArgs`**

Where a service runs: on hosts with these tags, on these nodes, or (neither) on all hosts.

`pub struct PlacementArgs` › **`pub tags: Option<Vec<String>>,`**

Hosts with any of these tags, as a,b

`pub struct PlacementArgs` › **`pub nodes: Option<Vec<String>>,`**

These nodes (id prefixes), as id,..

**`pub fn parse_ttl(s: &str) -> Result<u32, String>`**

`30s`, `15m`, `2h`, `1d` or a plain number of seconds.

**`pub fn parse_interval_ms(s: &str) -> Result<u32, String>`**

`100ms`, `5s`, `1m` or a plain number of seconds, as milliseconds.

**`fn parse_probe_timeout_ms(s: &str) -> Result<u32, String>`**

A sample timeout in milliseconds, within what the daemon accepts.

## `apps/meshd/src/commands.rs`

**Module**

What each command does: talk to the daemon (one connection per request, never held
across a prompt), or run the local fallbacks.

**`pub struct CliError`**

A failed command: the message for stderr and the process exit code (1 daemon-reported
or other failure, 2 usage, 3 daemon not running, 4 data from an incompatible Meshnode
version: the systemd unit does not restart on it).

`impl CliError` › **`pub fn incompatible(message: impl Into<String>) -> Self`**

`meshd run` refused data written by an incompatible version (spec 8b §5.2).

**`const DECLARE_FRESH_RISK: &str = concat!(`**

Printed when `declare-fresh` is not confirmed (sub-spec 8a ruling R6).

**`fn service(requested: Option<PathBuf>, cmd: ServiceCmd) -> Result<(), CliError>`**

`meshd service …` (spec §6.4): no daemon involved; may wait for the service manager.
`requested` is an explicitly chosen data directory: install uses it (else the OS
default), uninstall checks it against the installed one.

**`const PACKAGE_MANAGED: &str = "Meshnode is installed by the system package; use your package manager (or th...`**

The refusal for `service install|uninstall` while a system package owns the service.

**`fn service_with(`**

[`service`] with the package marker's path given.

**`fn service_status_json(status: meshd::service::ServiceStatus, data_dir: Option<&Path>) -> String`**

The one line of `service status --json`.

**`fn not_running_reason(e: CliError, data: &Path) -> CliError`**

No daemon answers and its last start was refused (`start-error.txt`): say why.

**`async fn call(data: &Path, req: AdminRequest) -> Result<AdminResponse, CliError>`**

One request on its own connection; an `Error` answer becomes a failure with the
daemon's message.

**`fn print_view<T: Serialize + ?Sized>(json: bool, view: &T, text: impl FnOnce(&T) -> String)`**

`--json`: the view as JSON; otherwise its text form.

**`pub fn confirm(question: &str) -> bool`**

Asks on the terminal; anything but y / yes (or no terminal input) is no.

**`pub fn resolve_member(members: &[MemberInfoView], prefix: &str) -> Result<NodeId, String>`**

The one member whose id (lowercase hex) starts with `prefix`.

**`pub fn collect_files(`**

Walks `root` into upload entries: `/`-separated paths relative to it, sorted. Symbolic
links (to files or directories) are not followed or uploaded; each is reported through
`warn`.

`mod tests` › **`fn deploy_wasm_limit_flags_set_the_documented_sync_limits()`**

The deploy command for the Aegis sync service (spec 7 §5.3; the service now lives in the
Aegis repo, `sync-server/wasm`) sets 64 MB, 30 s and 8 MiB; without the flags the timeout
is the daemon's 10 s default.

## `apps/meshd/src/lib.rs`

**Module**

`meshd`: the Meshnode desktop daemon (spec §6) — the CLI and OS services around the
platform-neutral [`mesh_host`] daemon.

**`pub const PRODUCT_VERSION: &str = env!("CARGO_PKG_VERSION");`**

The Meshnode product version: this crate's, kept by `scripts/set-version.sh`.

**`pub fn host_options() -> mesh_host::HostOptions`**

The daemon's host options: the desktop defaults, reporting [`PRODUCT_VERSION`] to peers.

## `apps/meshd/src/local.rs`

**Module**

`init`, `join` and `reset-identity` on the data directory when no daemon is reachable
(spec §6.2). The node runs only for as long as the command needs it.

**`const FIRST_SYNC_WAIT: Duration = Duration::from_secs(60);`**

How long a local `join` waits for the first sync.

**`const REMOVED_WAIT: Duration = Duration::from_secs(5);`**

How long `reset-identity` waits for an opened node to show that it was removed.

**`fn prepare(data: &Path, name: &str) -> Result<MeshdConfig, CliError>`**

The config with `name` set; the data directory created.

**`fn lock(data: &Path) -> Result<DataLock, CliError>`**

The data directory's lock, held for the whole operation.

**`fn save_or_roll_back(cfg: &MeshdConfig, data: &Path) -> Result<(), CliError>`**

Saves `meshd.toml` after the node was created or joined; when that fails, removes
`mesh.json` again so the directory can be used for a fresh init or join.

**`pub async fn reset_identity(data: &Path, yes: bool) -> Result<(), CliError>`**

Only for a node that was removed from its mesh (or never initialised).

## `apps/meshd/src/main.rs`

**Module**

`meshd`: the Meshnode daemon and its command line (spec §6).

**`pub async fn run_daemon(data: &Path, service: bool) -> Result<(), CliError>`**

`meshd run [--service]`: the daemon in the foreground until Ctrl-C or SIGTERM.

**`async fn run_service(data: &Path) -> Result<(), CliError>`**

`run --service` on Windows: started by the service control manager, it reports its
state to it and stops on a service stop instead of Ctrl-C (spec §6.4). systemd and
launchd run plain `run`, so elsewhere it is the same as `run`.

**`fn start_error(e: DaemonError) -> CliError`**

A failed start: exit status 4 for incompatible data (systemd's
`RestartPreventExitStatus=4` keeps it from restarting), else 1.

**`async fn shutdown_signal()`**

Ctrl-C, or SIGTERM on Unix.

## `apps/meshd/src/output.rs`

**Module**

Plain-text output: aligned tables and the views' one-line forms.

**`pub fn write_stdout(args: fmt::Arguments<'_>, newline: bool)`**

Writes to stdout; a closed pipe (`meshd members | head -0`) ends the process quietly
instead of panicking.

**`macro_rules! say`**

`println!` that survives a closed pipe.

**`macro_rules! say_raw`**

`print!` that survives a closed pipe.

**`pub fn node_hex(id: &NodeId) -> String`**

Full lowercase hex of a node id (what `remove` and `--nodes` match prefixes of).

**`pub fn table(header: &[&str], rows: &[Vec<String>]) -> String`**

Rows under a header, columns padded to their widest cell and separated by two spaces.
The last column is not padded.

**`pub fn qr_text(text: &str) -> Option<String>`**

A QR code as dense unicode blocks (two module rows per text row), or `None` when the
text does not fit in one.

**`pub fn probe_sample(line: &str) -> Option<f64>`**

The round-trip time of a probe line `seq=<n> ms=<rtt>`; `None` for an error line.

**`fn percentile(sorted: &[f64], pct: f64) -> f64`**

The nearest-rank `pct`th percentile of `sorted` (ascending, not empty).

**`pub fn probe_summary(ms: &[f64], total: usize) -> String`**

`p50=<ms> p95=<ms> max=<ms> failed=<k>/<total>` over the successful samples `ms`.

## `apps/meshd/src/service/eventlog.rs`

**Module**

The Windows Event Log source `Meshnode` (spec §6.5): registered by `service install`,
written to by the service for its start, stop and a fatal startup error.

The source has no message table of its own. It names `EventCreate.exe` as its message
file, whose table maps every event id from 1 to 1000 to the message `%1` — the
approach `eventcreate.exe` itself uses for the sources it creates — so each entry shows
its single text string as written, without a "description cannot be found" preamble.

**`pub const SOURCE: &str = "Meshnode";`**

The event source's name.

**`pub const REGISTRY_KEY: &str = r"SYSTEM\CurrentControlSet\Services\EventLog\Application\Meshnode";`**

The source's registry key under `HKEY_LOCAL_MACHINE`.

**`pub const MESSAGE_FILE: &str = r"%SystemRoot%\System32\EventCreate.exe";`**

The message file: event ids 1–1000, each formatted as its first string.

**`const TYPES_SUPPORTED: u32 = 0x7;`**

Error, warning and information entries.

**`pub enum Event`**

What an entry reports.

`pub enum Event` › **`Crashed,`**

The running service ended on an internal error (a panic).

`impl Event` › **`pub fn id(self) -> u32`**

The entry's event id, within `EventCreate.exe`'s 1–1000.

**`pub fn register() -> io::Result<()>`**

Creates (or updates) the source's registry key. Needs Administrator.

**`pub fn unregister() -> io::Result<()>`**

Deletes the source's registry key; a missing key is fine. Needs Administrator.

**`pub struct EventLog(HANDLE);`**

A handle for writing entries under the source.

`impl EventLog` › **`pub fn open() -> Option<EventLog>`**

Opens the source; `None` when the Event Log refuses (entries are then skipped).

`impl EventLog` › **`pub fn report(&self, event: Event, message: &str)`**

Writes one entry with `message` as its text; failures are ignored (the same text
also goes to the log file).

## `apps/meshd/src/service/linux.rs`

**Module**

systemd (spec §6.4): the binary in `/usr/local/bin/meshd`, a system user and group
`meshnode` (the installing user, `$SUDO_USER` or pkexec's `$PKEXEC_UID`, joins the group,
which opens the admin socket to them), and the unit `/etc/systemd/system/meshnode.service`.

[`unit_file`] is pure and compiled everywhere; the installer is Linux-only.

**`pub fn unit_file(binary: &Path, data: &Path) -> String`**

The unit's text for the binary `binary` and the data directory `data`.

**`fn exec_arg(arg: &str) -> String`**

One `ExecStart=` word: `%` specifiers and `$` variables escaped, double-quoted when it
holds anything systemd would split or interpret.

**`pub fn data_dir_from_unit(unit: &str) -> Option<PathBuf>`**

The data directory in a unit's `ExecStart=` (`… --data <dir>`), as [`unit_file`] wrote
it; `None` when there is none.

**`fn exec_words(line: &str) -> Option<Vec<String>>`**

Splits an `ExecStart=` value into words, undoing [`exec_arg`]: double or single quotes
with backslash escapes, then `%%` and `$$`. `None` on an unterminated quote.

**`pub fn valid_user_name(name: &str) -> bool`**

A POSIX portable user name (`[a-z_][a-z0-9_-]*[$]?`, at most 32 bytes): what
`$SUDO_USER` must be before it is passed to `usermod`.

**`pub fn installing_user(`**

The account that joins the `meshnode` group: `$SUDO_USER`, else the user `$PKEXEC_UID`
names (resolved by `name_of`; pkexec is how the desktop app installs). `None` for root or
when neither is set; an error, before anything changes, for a name unsafe for `usermod`.

`mod installer` › **`const PACKAGE_UNIT_PATH: &str = "/usr/lib/systemd/system/meshnode.service";`**

Where the deb/rpm installs its unit.

`mod installer` › **`const STATE_DIRECTORY: &str = "/var/lib/meshnode";`**

The data directory systemd creates through `StateDirectory=meshnode`.

`mod installer` › **`pub(in super::super) fn installed_from(units: &[&Path]) -> Result<Installed, ServiceError>`**

The first of `units` that exists, read back.

`mod installer` › **`fn user_name_of(uid: u32) -> Option<String>`**

The name of the account `uid` (`getent passwd`), if there is one.

`mod installer` › **`fn ensure_account() -> Result<(), ServiceError>`**

The system user `meshnode` with its own group (reusing a group of that name).

`mod tests` › **`fn committed_unit_matches_unit_file()`**

The deb/rpm ship this committed unit (spec §3.2); it must stay what `unit_file` writes.

## `apps/meshd/src/service/macos.rs`

**Module**

launchd (spec §6.4, best-effort): the binary in `/usr/local/bin/meshd` and the daemon
`/Library/LaunchDaemons/net.meshnode.meshd.plist`, run as root in this version.

[`plist`] is pure and compiled everywhere; the installer is macOS-only.

**`pub const LABEL: &str = "net.meshnode.meshd";`**

The launchd label.

**`pub fn plist(binary: &Path, data: &Path) -> String`**

The property list's text for the binary `binary` and the data directory `data`.

**`pub fn data_dir_from_plist(text: &str) -> Option<PathBuf>`**

The data directory in a plist's `ProgramArguments` (`… --data <dir>`), as [`plist`]
wrote it; `None` when there is none.

`mod installer` › **`fn loaded() -> Result<bool, ServiceError>`**

Whether launchd has the daemon loaded.

`mod installer` › **`pub fn start() -> Result<(), ServiceError>`**

Loading the daemon starts it (`RunAtLoad`).

`mod installer` › **`pub fn stop() -> Result<(), ServiceError>`**

`KeepAlive` restarts a killed daemon, so stopping unloads it.

## `apps/meshd/src/service/mod.rs`

**Module**

`meshd service install | uninstall | start | stop | status` (spec §6.4): the daemon as an
OS service — systemd on Linux, the service control manager on Windows, launchd on macOS
(best-effort). Every command that changes the machine checks for root / Administrator
first and refuses with the spec's message (§7) before touching anything.

The unit file and the plist are generated by pure functions ([`linux::unit_file`],
[`macos::plist`]) compiled everywhere, so they are golden-tested on every platform.

**`pub const SERVICE_NAME: &str = "meshnode";`**

The service's name in systemd, the SCM and (as the account and group) on Linux.

**`pub enum ServiceStatus`**

Whether the service is installed and running.

`pub enum ServiceError` › **`NeedsPrivileges { action: &'static str },`**

Not root / not elevated (spec §7).

`pub enum ServiceError` › **`Failed(String),`**

A system call or helper command failed; the message says which and why.

**`pub enum ServiceExit`**

The exit code a Windows service reports to the SCM when it stops; the cross-platform
mirror of `windows_service::service::ServiceExitCode`, so [`service_exit`] is tested on
every platform.

`pub enum ServiceExit` › **`NoError,`**

`NO_ERROR`.

`pub enum ServiceExit` › **`ServiceSpecific(u32),`**

`ERROR_SERVICE_SPECIFIC_ERROR` with this service-specific code.

**`pub fn service_exit(err: &DaemonError) -> (ServiceExit, bool)`**

How the Windows service ends after its start failed with `err`: the exit code reported
with `SERVICE_STOPPED`, and whether the message goes to the Event Log.

Incompatible data (spec 8b §5.2) must not be retried. The service's failure actions
(restart 3 times) are set with `set_failure_actions_on_non_crash_failures(true)`, and
with that flag "the failure actions are queued if the service process terminates
without reporting a status of SERVICE_STOPPED or if it enters the SERVICE_STOPPED state
but the dwWin32ExitCode member of the SERVICE_STATUS structure is not ERROR_SUCCESS
(0)" (<https://learn.microsoft.com/en-us/windows/win32/api/winsvc/ns-winsvc-service_failure_actions_flag>).
A service-specific code sets `dwWin32ExitCode` to `ERROR_SERVICE_SPECIFIC_ERROR`
(1066, <https://learn.microsoft.com/en-us/windows/win32/api/winsvc/ns-winsvc-service_status>),
so `ServiceSpecific(4)` would be restarted. The incompatible refusal therefore stops
with `NO_ERROR` after logging the reason to the Event Log (and `start-error.txt`, which
`meshd status` shows); every other start failure keeps `ServiceSpecific(1)`, which the
failure actions restart.

**`pub enum PackageGate`**

Whether `service install|uninstall` may proceed.

`pub enum PackageGate` › **`Refuse,`**

The system package owns the service; use the package manager.

**`pub fn is_package_managed(marker_exists: bool, from_package: bool) -> PackageGate`**

Package-managed installs (the deb/rpm, the MSI) own the service: `meshd service
install|uninstall` is refused while the package's marker file exists, unless a package
script passes the hidden `--from-package`.

**`pub fn package_marker() -> Option<PathBuf>`**

The file the package drops to mark the install as package-managed: Linux
`/usr/share/meshnode/packaged`, Windows `<install_dir>\packaged`; `None` elsewhere.

**`pub fn apply_admin_sid(`**

Records `admin.windows_user_sid` for the pipe's admin user: an SID already in `cfg`
stays (an upgrade never overwrites it), otherwise `resolve` supplies one. Returns
whether `cfg` changed.

**`const PRIVILEGED: &str = "Administrator";`**

Who may change services, as §7's messages name them.

**`pub(crate) fn io_err(what: impl Into<String>) -> impl FnOnce(io::Error) -> ServiceError`**

Wraps an I/O error with what was being done.

**`pub fn is_elevated() -> bool`**

True when this process runs as root (Unix) or with an elevated token (Windows).

**`fn require_privileges(action: &'static str) -> Result<(), ServiceError>`**

The privilege check every changing command starts with.

**`mod platform`**

Elsewhere (Android, other Unixes) there is no service support.

**`pub fn default_data_dir() -> PathBuf`**

The data directory `service install` uses when none is given (`--data` or
`MESHD_DATA`). On Windows it comes from the known folder, not the environment.

**`pub fn install(data: &Path, admin_user: Option<&str>) -> Result<(), ServiceError>`**

Installs the service for the data directory `data` and starts it. On Windows
`admin_user` (an account name, as the MSI passes `[LogonUser]`) is the user the admin
pipe admits; without it that is the installing user.

**`pub enum Installed`**

What is installed, as read back from the service's registration (the systemd unit, the
launchd plist, the SCM's command line).

`pub enum Installed` › **`DataDir(PathBuf),`**

Installed for this data directory.

`pub enum Installed` › **`UnknownDataDir,`**

Installed, but the registration names no data directory meshd can read.

`impl Installed` › **`pub fn from_registration(text: Option<&str>, parse: fn(&str) -> Option<PathBuf>) -> Self`**

From a registration's text (`None`: no registration) and its parser.

**`pub fn purge_target(`**

The directory `uninstall --purge-data` deletes: the installed service's own data
directory. Refuses when nothing is installed, when the registration names none, and
when `requested` (an explicit `--data` / `MESHD_DATA`) is a different directory.

**`pub fn same_dir(a: &Path, b: &Path) -> bool`**

Whether two paths name the same directory: compared as absolute paths, ignoring case
on Windows.

**`pub fn uninstall(`**

Stops and removes the service. With `purge_data` also deletes the installed service's
data directory (see [`purge_target`]) and returns it; otherwise the data is kept.
Nothing installed is [`ServiceError::NotInstalled`], and nothing is removed.

**`pub fn start() -> Result<(), ServiceError>`**

Starts the installed service.

**`pub fn stop() -> Result<(), ServiceError>`**

Stops the installed service and waits until it has stopped.

**`pub fn installed() -> Result<Installed, ServiceError>`**

What is installed, read back from the service's registration. Needs no privileges.

**`pub fn status() -> Result<ServiceStatus, ServiceError>`**

Whether the service is installed, and its state. Needs no privileges.

**`mod unix`**

Helpers shared by the systemd and launchd installers.

`mod unix` › **`pub const INSTALLED_BINARY: &str = "/usr/local/bin/meshd";`**

Where both installers put the binary.

`mod unix` › **`pub fn run(program: &str, args: &[&str]) -> Result<(), ServiceError>`**

Runs a helper command; a non-zero exit is an error carrying its stderr.

`mod unix` › **`pub fn output(program: &str, args: &[&str]) -> Result<Output, ServiceError>`**

Runs a helper command and returns what it did, whatever its exit status.

`mod unix` › **`pub fn install_binary() -> Result<(), ServiceError>`**

Copies the running executable to [`INSTALLED_BINARY`] (mode 0755), unless it is
that file already. Writes a temporary file and renames it, so a running copy is
replaced rather than overwritten.

`mod unix` › **`pub fn write_file(path: &Path, text: &str) -> Result<(), ServiceError>`**

Writes a root-owned configuration file with mode 0644.

`mod unix` › **`pub fn read_registration(path: &Path) -> Result<Option<String>, ServiceError>`**

Reads a registration file; `None` when it does not exist.

`mod unix` › **`pub fn remove_file(path: &Path) -> Result<(), ServiceError>`**

Removes a file; a missing one is fine.

## `apps/meshd/src/service/windows.rs`

**Module**

The Windows service (spec §6.4): installed with the service control manager (SCM) as
`meshnode`, running `%ProgramFiles%\Meshnode\meshd.exe run --service --data <data>` as
`NT AUTHORITY\LocalService`; and the service side of `meshd run --service`, which enters
the service dispatcher, reports its state to the SCM and maps a service stop to the
daemon's orderly shutdown.

**`pub const DISPLAY_NAME: &str = "Meshnode";`**

The service's display name.

**`pub const ACCOUNT: &str = r"NT AUTHORITY\LocalService";`**

The account the service runs as.

**`pub const DATA_DIR_SDDL: &str = "O:BAD:P(A;OICI;FA;;;LS)(A;OICI;FA;;;BA)";`**

The data directory's owner (Administrators) and DACL: full control for LocalService and
Administrators only, not inherited from `%ProgramData%`.

**`pub const RESTARTS: usize = 3;`**

Restarts after a failure, and the delay before each.

**`const FAILURE_RESET: Duration = Duration::from_secs(24 * 3600);`**

When the failure count goes back to zero.

**`const START_WAIT_HINT: Duration = Duration::from_secs(15);`**

How long the SCM should wait for a start (opening the node) and for a stop (the
daemon's shutdown takes at most 20 s).

**`const START_CHECKPOINT_EVERY: Duration = Duration::from_secs(5);`**

While the daemon starts, the start checkpoint advances this often.

**`const STOP_TIMEOUT: Duration = Duration::from_secs(30);`**

How long `stop` and `uninstall` wait for the service to stop.

**`pub fn install_dir() -> io::Result<PathBuf>`**

`<Program Files>\Meshnode`, where the binary is installed (from the known folder, not
the environment).

**`pub fn default_data_dir() -> io::Result<PathBuf>`**

`<ProgramData>\meshnode`, the default data directory (from the known folder).

**`pub fn data_dir_from_command_line(command_line: &str) -> Option<PathBuf>`**

The data directory in the service's command line (`… --data <dir>`, quoted as the SCM
stores it); `None` when there is none.

**`fn split_command_line(line: &str) -> Vec<String>`**

Splits a command line by the Microsoft C runtime's rules: whitespace separates
arguments outside double quotes; `2n` backslashes before a quote are `n` backslashes
and the quote toggles quoting, `2n + 1` are `n` backslashes and a literal quote;
other backslashes are literal.

**`pub fn service_info(exe: &Path, data: &Path) -> ServiceInfo`**

The service's registration for the installed binary `exe` and the data directory
`data`.

**`pub fn failure_actions() -> ServiceFailureActions`**

Restart three times, 5 s after each failure.

**`pub fn status_of(state: ServiceState) -> ServiceStatus`**

The SCM's state of an installed service, as `service status` reports it.

**`fn open(manager: &ServiceManager, access: ServiceAccess) -> Result<Option<Service>, ServiceError>`**

The installed service, or `None` when there is none.

**`fn install_binary() -> Result<PathBuf, ServiceError>`**

Copies the running executable to `<Program Files>\Meshnode\meshd.exe`, unless it is
that file, and returns the installed path.

**`fn protect_data_dir(data: &Path) -> Result<(), ServiceError>`**

Prepares the data directory with [`DATA_DIR_SDDL`].

**`fn prepare_data_dir(data: &Path, sddl: &str) -> Result<(), ServiceError>`**

Creates the data directory if needed and secures it before anything is written there:
- a junction or symbolic link at its path is refused (it could point the service, and
  the DACL change, at another directory);
- its owner and protected DACL are set from `sddl`, so `%ProgramData%`'s inherited
  entries are dropped;
- everything already inside is reset to the owner and to only the directory's
  inherited entries (`TreeSetNamedSecurityInfoW` with `TREE_SEC_INFO_RESET`), so explicit
  entries placed there beforehand are removed.

**`fn refuse_link(path: &Path) -> Result<(), ServiceError>`**

Refuses a reparse point (junction, symbolic link) or a non-directory at `path`; a
missing path is fine.

**`fn set_tree_security(path: &Path, sddl: &str) -> io::Result<()>`**

Sets the owner and the protected DACL of `sddl` on `path` and resets everything inside.

**`pub fn installed() -> Result<Installed, ServiceError>`**

What is installed, read back from the SCM's command line for the service.

**`fn remove_binary() -> Result<(), ServiceError>`**

Removes the installed binary and its directory — unless this process runs from it
(Windows cannot delete a running executable); it is then left in place.

**`fn stop_and_wait(service: &Service) -> Result<(), ServiceError>`**

Asks the service to stop (unless it is stopped) and waits until it is.

**`pub enum ControlReply`**

What the service does with a control from the SCM.

`pub enum ControlReply` › **`Stop,`**

Begin the daemon's orderly shutdown.

`pub enum ControlReply` › **`Acknowledge,`**

Acknowledge (the SCM asks for the current status).

**`pub fn reported_status(`**

The status reported to the SCM in `state`: while running it accepts stop and system
shutdown; pending states carry a wait hint and `checkpoint` (at least 1; it must grow
while a long start goes on). Other states report checkpoint 0.

**`struct ServiceContext`**

What `service_main` needs, set before entering the dispatcher.

**`pub fn run_dispatcher(data: PathBuf, runtime: tokio::runtime::Handle) -> Result<(), ServiceError>`**

`meshd run --service`: hands this thread to the SCM's service dispatcher, which runs
the service on its own thread (driving the daemon on `runtime`) and returns when the
service has stopped. Fails when the process was not started by the SCM.

**`pub fn panic_message(payload: &(dyn std::any::Any + Send)) -> String`**

The text of a panic's payload.

**`pub fn token_is_elevated() -> bool`**

Whether this process's token is elevated (an Administrator past UAC).

**`pub fn current_user_sid() -> io::Result<String>`**

The string SID of the user this process runs as. Under an elevated prompt this is the
account that elevated (the same user after a UAC consent prompt; another
administrator's account when that one's credentials were entered).

**`pub fn account_sid(account: &str) -> io::Result<String>`**

The string SID of the user account `account` (`DOMAIN\\user`, `user` or a UPN), by
`LookupAccountNameW`. Only a user account resolves; a group or alias is an error.

**`fn with_token<T>(f: impl FnOnce(HANDLE) -> io::Result<T>) -> io::Result<T>`**

Runs `f` with this process's token, open for querying.

**`pub(crate) fn wide(s: &str) -> Vec<u16>`**

A NUL-terminated UTF-16 string.

`mod tests` › **`fn test_sddl() -> (String, String)`**

[`DATA_DIR_SDDL`]'s entries plus this test's own user (as owner too, which a
non-elevated process may set), so the test can work in and clean up its temp dir.

`mod tests` › **`fn sddl_token(sid: &str) -> &str`**

How SDDL writes a local account's SID: the machine's built-in Administrator (RID 500,
the account CI runners use) and Guest (RID 501) print as the aliases `LA` and `LG`.

`mod tests` › **`fn set_file_dacl(path: &Path, sddl: &str)`**

Replaces a file's DACL (protected) without touching anything else.

`mod tests` › **`fn security_sddl(path: &Path) -> String`**

A file's owner and DACL as SDDL.

## `apps/meshd/tests/cli.rs`

**Module**

The `meshd` binary, run as a child process on temporary data directories.

**`fn offline_dir() -> TempDir`**

A data directory whose config keeps the node off the network and the gateway on a free
loopback port.

**`struct Running(Child);`**

A `meshd run` child, killed on drop.

**`fn start_daemon(dir: &Path) -> Running`**

Initialises `dir` locally and starts a daemon on it, waiting for its admin endpoint.

**`fn local_join_success_and_failure_leave_a_reusable_dir()`**

A node that joins a running daemon's mesh through a local `join`; a bad join leaves the
directory reusable.

**`fn probe_all_failed_exits_2()`**

Probing a member that never answers fails every sample: the summary says so and the
exit code is 2.

**`fn service_status_json_shape()`**

`service status --json` is one JSON line with the state and the installed data directory.
Read-only: it never installs or changes the service.

**`fn declare_fresh_needs_yes()`**

Ruling R6: `declare-fresh` refuses without `--yes` (printing the risk, the daemon is not
asked), and with it the daemon declares the node up to date.

## `apps/meshd/tests/e2e.rs`

**Module**

End to end through the real `meshd` binary: two daemons on temporary data directories,
driven only by the command line and plain HTTP on loopback.

**`struct Running(Child);`**

A `meshd run` child, killed on drop (so also when the test panics).

`impl Running` › **`fn stop(&mut self) -> std::process::ExitStatus`**

Asks the daemon to stop (Ctrl-C equivalent on Unix; killed on Windows, where a console
child cannot be signalled from here) and waits for it to exit.

**`fn start() -> Node`**

Starts an uninitialised daemon (offline, gateway on a free loopback port) and waits for
its admin endpoint.

**`fn http_get(port: u16, host: &str, path: &str) -> Option<(u16, String)>`**

`(status, body)` of a GET with an explicit Host header, or `None` while the gateway is
not answering yet.

## `apps/meshd/tests/incompatible.rs`

**Module**

A data directory written by an incompatible Meshnode version: `meshd run` refuses with
its own exit status (so systemd does not restart it) and `meshd status` says why.

**`fn run_with_timeout(data: &Path, limit: Duration) -> Output`**

`meshd run` as a child, killed if it is still running after `limit`.

**`fn incompatible_dir() -> TempDir`**

An initialised node kept off the network, its store then bumped to a newer schema.

## `apps/meshd/tests/service.rs`

**Module**

OS service installation (spec §6.4): the generated systemd unit and launchd plist
(golden files), the refusal without privileges, and — needing Administrator, so ignored —
a real Windows install round trip.

**`fn golden(name: &str) -> String`**

The golden file's text; git may have checked it out with CRLF line ends.

**`fn windows_install_roundtrip()`**

Installs the real service, checks it runs, stops and removes it. Needs an elevated
prompt and changes the machine (Program Files, the registry, the SCM), so it only runs
when asked for: `cargo test -p meshd --test service -- --ignored`.
