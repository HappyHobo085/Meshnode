# desktop: code reference

The source comments of this area, moved here when comments were removed from the code
(2026-12-13). Each entry names the declaration or line the comment was attached to.

## `apps/desktop/src-tauri/Cargo.toml`

**`[workspace]`** (note)

Its own workspace (the root workspace excludes apps/desktop): the Tauri and webview
dependency tree stays out of the root builds.

**`[patch.crates-io]`** (note)

Repeats the root workspace's patch (mesh-host's dependency tree is shared).

## `apps/desktop/src-tauri/build.rs`

**`const DESKTOP_COMMANDS: &[&str] = &[`**

This app's own commands, besides the shared ones.

## `apps/desktop/src-tauri/packaging/windows/service.wxs`

**`<Wix xmlns="http://schemas.microsoft.com/wix/2006/wi">`** (note)

```text
The meshnode service in the MSI (spec §3.3), added to Tauri's WiX template as a fragment
  (bundle.windows.wix.fragmentPaths; the component reference pulls in the whole fragment).
  The MSI's own lifecycle matches the deb/rpm (packaging/linux/scripts):
    install    meshd service install -from-package -admin-user DOMAIN\user: registers the
               installed meshd.exe in place, secures %ProgramData%\meshnode, starts it
    upgrade    the old package's removal stops the service before its files go; the new
               package starts it again once its files are in place (data kept)
    downgrade  refused by the template's MajorUpgrade (allowDowngrades: false)
    uninstall  meshd service uninstall -from-package (stops and removes the service and
               keeps %ProgramData%\meshnode)
  Tauri's MajorUpgrade is scheduled afterInstallInitialize: an upgrade first runs the old
  product's complete removal (with UPGRADINGPRODUCTCODE set), then installs the new files.
  Every service action is deferred and not impersonated (LocalSystem), and runs meshd through
  WixQuietExec64 (WixUtilExtension, linked by Tauri), which logs meshd's output in the MSI
  log; its command line is the action's CustomActionData, formatted by a SetProperty in the
  immediate phase. (Double dashes cannot appear in an XML comment, so the flags above are
  written with one.)
```

**`<DirectoryRef Id="INSTALLDIR">`** (note)

```text
The marker that makes `meshd service install|uninstall` refuse without -from-package
         (meshd::service::package_marker: <Program Files>\Meshnode\packaged).
```

**`<SetDirectory Id="INSTALLDIR" Value="[ProgramFiles64Folder]Meshnode\" Sequence="both" />`** (note)

```text
The install directory is fixed: the marker path and the service's binary path are
         <Program Files>\Meshnode. This overrides the template's remembered INSTALLDIR and one
         given on the command line, in both sequences; the UI skips the directory dialog.
```

**`<Property Id="MESHNODE_SERVICE" Secure="yes">`** (note)

```text
Set when the service is registered, read before anything is removed (AppSearch runs
         before RemoveExistingProducts): an upgrade then starts the existing service instead
         of installing it.
```

**`<Property Id="MESHNODE_ADMIN_USER" Secure="yes" />`** (note)

```text
The user who launched the installer (not the LocalSystem the deferred actions run as),
         domain-qualified so that the lookup cannot pick a same-named domain account. Set in
         the UI sequence (the client, as that user) and again in the execute sequence when the
         UI did not run (/qn); an administrator can pass MESHNODE_ADMIN_USER instead.
```

**`<SetProperty Id="MeshnodeServiceStopRollback" Value="&quot;[INSTALLDIR]meshd.exe&quot; service start" Befor...`** (note)

```text
Stop before the files are replaced (the old product's removal during an upgrade); a
         rollback starts it again.
```

**`<SetProperty Id="MeshnodeServiceUninstall" Value="&quot;[INSTALLDIR]meshd.exe&quot; service uninstall --fro...`** (note)

Uninstall (not an upgrade): remove the service; the data directory stays.

**`<SetProperty Id="MeshnodeServiceInstallRollback" Value="&quot;[INSTALLDIR]meshd.exe&quot; service uninstall...`** (note)

Install (no service yet): register and start it; a rollback removes it again.

**`<SetProperty Id="MeshnodeServiceStartRollback" Value="&quot;[INSTALLDIR]meshd.exe&quot; service stop" Befor...`** (note)

```text
Upgrade (the service exists): start it with the new files, as the last step before
         InstallFinalize, so that as little as possible can fail after it. A failed start does
         not undo the upgrade, as the deb/rpm postinst's `systemctl restart || true`. If the
         upgrade fails or is cancelled after it, the rollback stops the new binary first; the
         old product's StopRollback then starts the service on the restored old files.
```

## `apps/desktop/src-tauri/src/hostname.rs`

**Module**

The machine's name, offered as this device's name on First run (spec §6.2).

**`const FALLBACK: &str = "Windows PC";`**

The word used when the host name can't be read; matches the page's own fallback.

**`const MAX_CHARS: usize = 64;`**

Longest name offered (the name field's own limit).

**`pub fn default_device_name() -> String`**

This machine's host name, or the platform's word when it can't be read. Never empty.

**`pub fn clean(raw: Option<String>) -> Option<String>`**

A raw host name made presentable: trimmed, without a DNS domain ("desk.lan" → "desk"),
at most [`MAX_CHARS`] characters; `None` when nothing usable is left.

## `apps/desktop/src-tauri/src/launch.rs`

**Module**

Finding `meshd`, starting a daemon as the user, and installing the system service.

[`install_command`] is pure and tested; [`run_elevated`] (UAC, pkexec, osascript) is
only ever run by the user's own click in the app, never by tests.

**`pub enum Os`**

The operating systems whose elevation commands differ.

`pub enum Os` › **`Linux,`**

Linux and the other Unixes: `pkexec`.

**`pub fn is_meshd_name(name: &OsStr) -> bool`**

Whether `name` is the daemon's file name: `meshd.exe` (ignoring case) on Windows,
`meshd` elsewhere. On Windows an extensionless `meshd` is refused: `Command::new` would
run an unchecked `meshd.exe` next to it.

**`pub fn accept_meshd(path: &Path) -> Result<PathBuf, UiError>`**

A `meshd` the app may run: `path` must be absolute and name an existing file called
`meshd` (`meshd.exe` on Windows) (see [`is_meshd_name`]); the result is its canonical path, whose
file name is checked again (a link named `meshd` to another program is refused).

**`fn without_verbatim_prefix(p: PathBuf) -> PathBuf`**

`canonicalize` on Windows gives `\\?\C:\…` / `\\?\UNC\server\…`; the plain form is what
the user expects to see and what `ShellExecuteExW` handles best.

**`pub fn locate_meshd(remembered: Option<PathBuf>) -> Option<PathBuf>`**

The `meshd` to run: the remembered choice (Locate meshd…) if it is still an acceptable
`meshd`, else `meshd` next to this app's executable, else the first one on `PATH`.

**`pub fn locate_meshd_in(`**

[`locate_meshd`] with its inputs given: every candidate goes through [`accept_meshd`],
so relative `PATH` entries are skipped and the result is canonical.

**`pub fn user_data_dir() -> PathBuf`**

The data directory of a daemon run as the user: `%LOCALAPPDATA%\Meshnode`,
`$XDG_DATA_HOME/meshnode` (else `~/.local/share/meshnode`) or
`~/Library/Application Support/Meshnode`.

**`pub fn run_user_command(meshd: &Path, data: &Path) -> (PathBuf, Vec<OsString>)`**

`meshd --data <data> run`: a daemon as the user.

**`pub fn install_command(meshd: &Path, data: Option<&Path>) -> (PathBuf, Vec<OsString>)`**

`meshd service install` (with `--data` when given), through this platform's elevation.

**`pub fn install_command_for(os: Os, meshd: &Path, data: Option<&Path>) -> (PathBuf, Vec<OsString>)`**

[`install_command`] for any platform: Windows runs `meshd` itself (elevated by
[`run_elevated`]), Linux `pkexec meshd …`, macOS an `osascript` shell script with
administrator privileges, its paths shell-quoted.

**`fn sh_quote(s: &str) -> String`**

One shell word: single-quoted, each `'` written as `'\''`.

**`fn applescript_escape(s: &str) -> String`**

The inside of an AppleScript string literal.

**`pub fn spawn_detached(cmd: &(PathBuf, Vec<OsString>), log: &Path) -> io::Result<Child>`**

Starts `cmd` detached from this app (it outlives it), its output appended to `log`.
Windows: no console, its own process group; Unix: its own session. The caller may
drop the returned handle; that does not stop the process.

**`pub fn windows_args(args: &[OsString]) -> String`**

A Windows command line from separate arguments (the `CommandLineToArgvW` rules):
arguments with spaces, tabs or quotes, and empty ones, are quoted; backslashes are
doubled only before a quote.

**`pub fn run_elevated(program: &Path, args: &[OsString]) -> Result<(), UiError>`**

Runs `program args` with administrator rights and waits for it: UAC (`ShellExecuteExW`,
verb `runas`) on Windows; elsewhere `program` is already the elevating command from
[`install_command`]. A declined prompt is `Cancelled`.

Never called by tests: it changes the machine.

**`pub fn run_elevated(program: &Path, args: &[OsString]) -> Result<(), UiError>`**

See the Windows version: here `program` is `pkexec` or `osascript`.

## `apps/desktop/src-tauri/src/lib.rs`

**Module**

Meshnode for desktop: the management app for a `meshd` daemon. The page talks to the
daemon through the shared commands of `mesh-ui-tauri` (over a [`RelocatingTransport`]);
the commands here find, start or install that daemon, open dialogs and the browser.

**`const RUN_USER_WAIT: Duration = Duration::from_secs(10);`**

How long a started daemon has to answer.

**`const INSTALL_WAIT: Duration = Duration::from_secs(30);`**

How long an installed service has to answer.

**`struct Settings`**

What the app remembers between runs (`settings.json` in its config directory).

`struct Settings` › **`meshd_path: Option<PathBuf>,`**

The `meshd` chosen with Locate meshd…

**`pub struct Desktop`**

The desktop app's state, besides the `Ui`.

`impl Desktop` › **`fn remember_meshd(&self, path: &Path) -> Result<PathBuf, UiError>`**

Remembers `path` as the `meshd` to run, if [`launch::accept_meshd`] accepts it; the
canonical path is what is saved and returned.

`impl Desktop` › **`async fn refresh_candidates(&self)`**

Reads the installed service's data directory (through `meshd`, read-only) and
makes it the system candidate.

`impl Desktop` › **`async fn wait_for(`**

Locates until `kind` answers, for at most `wait`.

**`pub fn open_url_allowed(url: &str) -> bool`**

Whether `open_url` may open `url`: only `http://<name>.localhost:<port>` (the gateway's
service addresses) and `http://127.0.0.1:<port>`, with an optional path.

**`async fn connection(desktop: State<'_, Desktop>) -> Result<ConnectionDto, UiError>`**

The daemon in use: locates again (the page polls this while no daemon answers).

**`fn locate_meshd(desktop: State<'_, Desktop>) -> Option<String>`**

The `meshd` the app would run, if one is found.

**`async fn locate_meshd_dialog(`**

Locate meshd…: the user chooses `meshd` in the system dialog, opened here (the page
never names the path). Only a file named `meshd` (`meshd.exe` on Windows) is accepted; its
canonical path is remembered and returned.

**`async fn daemon_run_user(desktop: State<'_, Desktop>) -> Result<ConnectionDto, UiError>`**

Run without installing: starts `meshd run` as the user, detached (it outlives the app),
and waits up to 10 s for it to answer.

**`async fn daemon_install(desktop: State<'_, Desktop>) -> Result<ConnectionDto, UiError>`**

Install as a system service: `meshd service install` with administrator rights (UAC,
pkexec or osascript), then waits up to 30 s for the service to answer.

**`async fn pick_folder(app: AppHandle) -> Result<String, UiError>`**

A folder chosen in the system dialog.

**`async fn pick_file(app: AppHandle, ext: String) -> Result<String, UiError>`**

A file chosen in the system dialog, filtered to the extension `ext` (e.g. `wasm`).

**`fn open_url(app: AppHandle, url: String) -> Result<(), UiError>`**

Opens a gateway address in the default browser (see [`open_url_allowed`]).

**`fn default_device_name() -> String`**

This machine's host name, offered as the device name on First run.

## `apps/desktop/src-tauri/src/locator.rs`

**Module**

Finding the daemon to talk to (spec §4.1): the system service, else a daemon running as
the user. Each candidate is probed with a `Hello` that must answer within 1 s.

**`pub const HELLO_TIMEOUT: Duration = Duration::from_secs(1);`**

How long a candidate has to answer `Hello`.

**`pub enum ConnectionKind`**

Which daemon: the installed system service, or one running as the user.

**`pub struct Candidate`**

A data directory a daemon may be serving.

**`pub struct DaemonLocator`**

The candidates, in order of preference.

**`pub async fn answers(endpoint: &Endpoint) -> bool`**

Whether a daemon answers `Hello` on `endpoint` within [`HELLO_TIMEOUT`].

`impl DaemonLocator` › **`pub async fn locate(&self) -> Option<(ConnectionKind, Endpoint, bool)>`**

The first candidate whose daemon answers, its endpoint, and whether another
candidate's daemon answers too. All candidates are probed at once, so this takes at
most about [`HELLO_TIMEOUT`].

**`pub fn default_candidates(service_data_dir: Option<PathBuf>) -> Vec<Candidate>`**

The candidates of spec §4.1: the system service's data directory (as its registration
names it, else the platform default), then the per-user directory.

**`pub fn service_data_dir(meshd: &Path) -> Option<PathBuf>`**

The installed service's data directory, from `meshd service status --json` (read-only).
`None` when it is not installed, names none, or `meshd` cannot be run.

**`pub fn parse_service_status(line: &str) -> Option<PathBuf>`**

The `dataDir` of a `service status --json` line.

## `apps/desktop/src-tauri/src/relocating.rs`

**Module**

The desktop transport: the admin pipe of the daemon the locator found. When a call finds
no daemon there (`DaemonUnreachable`), it locates once more and retries once.

**`pub struct Located`**

What the last locate found.

`pub struct Located` › **`pub other_running: bool,`**

Another candidate's daemon answers too.

`impl RelocatingTransport` › **`pub fn new(locator: DaemonLocator) -> RelocatingTransport`**

Nothing is located until the first call (or [`relocate`](Self::relocate)).

`impl RelocatingTransport` › **`pub fn set_candidates(&self, candidates: Vec<Candidate>)`**

Replaces the candidates (e.g. once the service's data directory is known).

`impl RelocatingTransport` › **`pub async fn relocate(&self) -> Option<Located>`**

Runs the locator and remembers what it found.

`impl RelocatingTransport` › **`pub fn current(&self) -> Option<Located>`**

What the last locate found.

`impl RelocatingTransport` › **`pub fn relocations(&self) -> u32`**

How many times the locator has run (for tests and diagnostics).

`impl RelocatingTransport` › **`pub fn connection(&self) -> ConnectionDto`**

The connection as the UI shows it, from the last locate.

`impl RelocatingTransport` › **`fn start_error(&self) -> Option<String>`**

Why a candidate's daemon last refused to start (its `start-error.txt`), in the
candidates' order.

`impl RelocatingTransport` › **`fn no_access(&self) -> bool`**

Whether this user is denied the system service's admin endpoint.

`impl RelocatingTransport` › **`async fn endpoint(&self) -> Result<(Endpoint, bool), UiError>`**

The located endpoint, locating first if nothing is.

`impl RelocatingTransport` › **`async fn with_retry<T, F, Fut>(&self, call: F) -> Result<T, UiError>`**

Runs `call` on the located daemon; on `DaemonUnreachable` locates once more and
retries once (unless it had just located).

`impl AdminTransport for RelocatingTransport` › **`async fn deploy_static(`**

The source can be read only once, so instead of retrying, the daemon is checked
(and located again if gone) before the upload starts.

## `apps/desktop/src-tauri/tests/locator.rs`

**Module**

The daemon locator, relocation and "run without installing", against real daemons on
temporary data directories. The machine's own data directories are never used: the
"system" and "user" candidates are temp dirs too.

**`async fn connection_without_daemon_carries_the_start_error()`**

No daemon answers, and one candidate's last start was refused: the connection names why.

**`async fn connection_without_access_to_the_service_says_so()`**

The system service's data directory is there but this user may not search it (Linux:
not in the `meshnode` group): the connection says so, and reports no start error.

**`async fn locator_relocates_after_daemon_restart()`**

A command through the desktop `Ui` after its daemon went away: the first attempt fails
with `DaemonUnreachable`, the transport locates once more and retries.

**`fn meshd_for_spawn_test() -> Option<PathBuf>`**

The `meshd` the spawn test runs: `$MESHD_BIN` when set (CI builds it and sets this; it
must then exist), else one built in this target directory (`cargo build -p meshd`).
Without one the test is skipped locally, but fails under CI (`$CI` set), so it can never
pass silently there.

**`fn built_meshd() -> Option<PathBuf>`**

A `meshd` binary built in this target directory (`cargo build -p meshd`), if any.

**`struct Kill(std::process::Child);`**

Kills the spawned daemon however the test ends.

**`async fn run_user_spawns_daemon()`**

"Run without installing" against a temp data directory: the spawned `meshd run` answers
within 10 s; the test then kills it. The OS service is never involved.
