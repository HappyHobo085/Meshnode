# scripts: code reference

The source comments of this area, moved here when comments were removed from the code
(2026-12-13). Each entry names the declaration or line the comment was attached to.

## `scripts/build-client-aar.sh`

**`set -euo pipefail`** (note)

Usage: scripts/build-client-aar.sh

## `scripts/build-desktop-packages.sh`

**`set -euo pipefail`** (note)

```text
           apps/desktop/src-tauri/packaging/linux)
  Windows: the MSI (run from Git Bash)
  build-desktop-packages.sh
```

**`(cd "$TAURI_DIR" && cargo tauri build --bundles "$bundles" --config "$overlay")`** (note)

2. The app and its bundles.

**`app_target="${CARGO_TARGET_DIR:-$TAURI_DIR/target}"`** (note)

3. Artifact paths.

## `scripts/gen-client-bindings.sh`

**`set -euo pipefail`** (note)

```text
Usage: scripts/gen-client-bindings.sh [--check]
           (CI: the committed bindings must be current).
```

## `scripts/gen-ts-types.sh`

**`set -euo pipefail`** (note)

```text
  (no args)  replace the generated dir with the fresh output
  --check    fail on any added, removed or changed file versus the generated dir
```

## `scripts/inspect-msi.ps1`

**`param([Parameter(Mandatory = $true)][string]$Msi)`** (note)

```text
Checks a built Meshnode MSI (spec §3.3) without installing it, by reading its tables
through the Windows Installer COM object (WindowsInstaller.Installer):
  - UpgradeCode is bundle.windows.wix.upgradeCode and ProductVersion is the version in
    apps/desktop/src-tauri/tauri.conf.json (scripts/check-version.sh keeps the others equal)
  - meshd.exe and the package marker `packaged` are installed into INSTALLDIR, and
    INSTALLDIR is pinned to [ProgramFiles64Folder]Meshnode\ (package_marker() and the
    service's binary path assume it)
  - the service custom actions run `meshd service ... --from-package` deferred and without
    impersonation (as LocalSystem), with the admin user taken from [%USERDOMAIN]\[LogonUser],
    and are scheduled with their conditions (install; stop + start around an upgrade, each with a rollback, start last;
    uninstall, which keeps %ProgramData%\meshnode)
  - a newer installed version blocks a downgrade with a message

  inspect-msi.ps1 <meshnode.msi>

Exits 0 when every check passes, 1 otherwise. Runs in Windows PowerShell 5.1 and pwsh.
```

**`function Invoke-Com($obj, [string]$name, [string]$kind, [object[]]$argv)`** (note)

The COM object has no type library PowerShell can bind to, hence InvokeMember.

**`$db = Invoke-Com $installer 'OpenDatabase' 'InvokeMethod' @($msiPath, 0)`** (note)

0: msiOpenDatabaseModeReadOnly

**`function Get-Rows([string]$table, [string[]]$columns)`** (note)

Rows of a query, each a hashtable keyed by the selected column names.

**`Check "UpgradeCode is $upgradeCode (got $($props['UpgradeCode']))" '`** (note)

--- identity -----------------------------------------------------------------------------

**`function Installed-In-InstallDir([string]$name)`** (note)

--- files --------------------------------------------------------------------------------

**`$pin = $actions.Values | Where-Object { $_.Source -eq 'INSTALLDIR' -and $_.Target -eq '[ProgramFiles64Folde...`** (note)

SetDirectory: a type-51 (or 35) action setting INSTALLDIR, in the execute sequence.

**`$deferredNoImpersonate = 0x400 -bor 0x800`** (note)

--- service custom actions ---------------------------------------------------------------
msidbCustomActionType: 1 = DLL in the Binary table, 0x400 = in-script (deferred),
0x800 = no impersonation, 0x100 + 0x400 = rollback, 0x40 = ignore the exit code.

**`MeshnodeServiceStopRollback    = @("$exe service start", $true, 'MESHNODE_SERVICE AND Installed AND (UPGRAD...`** (note)

id = (command line, rollback?, condition)

**`$setter = $actions.Values | Where-Object { ([int]$_.Type -band 0x3F) -eq 51 -and $_.Source -eq $id }`** (note)

Its command line is the CustomActionData set by an immediate SetProperty action.

**`$setSeq = if ($null -ne $setter) { $sequence[@($setter)[0].Action] } else { $null }`** (note)

An unscheduled setter would leave the CustomActionData empty.

**`function Seq([string]$a) { if ($sequence.ContainsKey($a)) { [int]$sequence[$a].Sequence } else { -1 } }`** (note)

Order: stop / uninstall before the files go, install / start after they are in place.

**`Check 'start runs after the registration steps, just before InstallFinalize, after its rollback' '`** (note)

Start is the last step before InstallFinalize (little can fail after it), and its rollback
(stop the new binary) is scheduled before it.

**`$adminSetters = $actions.Values | Where-Object { ([int]$_.Type -band 0x3F) -eq 51 -and $_.Source -eq 'MESHN...`** (note)

The admin user: the launching user, domain-qualified, set in both sequences unless given.

**`$upgrade = Get-Rows 'Upgrade' @('UpgradeCode', 'VersionMin', 'Attributes', 'ActionProperty')`** (note)

--- downgrade ----------------------------------------------------------------------------
MajorUpgrade with a DowngradeErrorMessage: an Upgrade row detecting newer versions
(msidbUpgradeAttributesOnlyDetect = 2) into WIX_DOWNGRADE_DETECTED, and a launch condition
that fails the install with the message when it is set.

## `scripts/test-linux-packages.sh`

**`lifecycle()`** (note)

```text
          <upgrade-in-place>
```

## `scripts/test-msi.ps1`

**`param(`** (note)

```text
MSI lifecycle test (spec §3.3, §7) on a disposable Windows machine, from an elevated
PowerShell. Runs every msiexec silently (/qn, verbose logs in -LogDir):
  install old -> refuse -> upgrade to new -> downgrade refused -> uninstall -> reinstall
  -> uninstall [-> purge]
and asserts: the service is registered on the installed meshd.exe and runs as
LocalService; `meshd --version`; the package marker; the admin SID is the installing user's
(MESHNODE_ADMIN_USER defaults to [%USERDOMAIN]\[LogonUser]); the data directory's protected
DACL; `meshd service install|uninstall` are refused; an upgrade stops the service before
replacing the files and starts it again (a new process, Event Log "Meshnode stopped." then
"Meshnode started"), keeping the node (same id), the admin SID and one installed product;
the old MSI over the new one fails with the downgrade message and leaves the new one
running; uninstall removes the service and C:\Program Files\Meshnode and keeps
%ProgramData%\meshnode, which a reinstall picks up again (same node id).

  test-msi.ps1 <old.msi> <new.msi> [-LogDir <dir>] [-Purge]

"old" is any earlier build, e.g. one made after `scripts/set-version.sh 0.0.1` in a scratch
copy of the repo. The test refuses to start while Meshnode is installed or
%ProgramData%\meshnode exists (it needs a fresh node); -Purge deletes that directory at the
end. Creates a node with `meshd init`. Exits 0 when every assertion passes.
```

**`function Get-Products`** (note)

The installed products with Meshnode's UpgradeCode, as "productcode=version". Emits one
string per product (nothing when none): callers collect them with @(Get-Products).

**`$codes = @(Invoke-Com $installer 'RelatedProducts' 'GetProperty' @($upgradeCode) | Where-Object { $_ })`** (note)

PowerShell enumerates the returned StringList: product codes, or nothing.

**`function Invoke-Msiexec([string]$verb, [string]$target, [string]$log)`** (note)

msiexec, silent, with a verbose log; returns its exit code.

**`function Invoke-Meshd([string[]]$argv)`** (note)

meshd with its output (stdout and stderr) and exit code.

**`function Wait-Running`** (note)

Waits up to 30 s for the service to run and its admin pipe to answer `meshd status`.

**`function Get-AdminSid`** (note)

`meshd config get` prints `admin.windows_user_sid = <value>`.

**`function Test-OneProduct([string[]]$products, [string]$version)`** (note)

Whether `products` (Get-Products' strings) is exactly one product, at this version.

**`foreach ($case in @(`** (note)

The check must be able to fail: a side-by-side install, a wrong version, nothing.

**`$principal = New-Object System.Security.Principal.WindowsPrincipal($me)`** (note)

--- preconditions ------------------------------------------------------------------------

**`$t0 = Get-Date`** (note)

--- install old ----------------------------------------------------------------------------

**`$pidBefore = Get-ServiceProcessId`** (note)

--- upgrade to new -------------------------------------------------------------------------

**`$pidBefore = Get-ServiceProcessId`** (note)

--- downgrade --------------------------------------------------------------------------------

**`function Test-Uninstall([string]$log)`** (note)

--- uninstall ------------------------------------------------------------------------------

**`$code = Invoke-Msiexec '/i' $new (Join-Path $LogDir '5-reinstall.log')`** (note)

--- reinstall ------------------------------------------------------------------------------

**`takeown /F $data /R /A /D Y | Out-Null`** (note)

node.key grants LocalService only (spec §3.1: owner-only), so even an elevated
Administrator is denied until Administrators take ownership and the files go back to
inheriting the data directory's DACL (which grants Administrators full access).

## `scripts/set-version.sh` (header, recovered from before commit 9cbf468)

```text
Sets the single Meshnode product version (x.y.z) in the six files check-version.sh verifies:
the [package] version of each Cargo.toml and the top-level "version" of each tauri.conf.json.

  set-version.sh <x.y.z> [root]    rewrite all six files; `root` defaults to the repo root

Android versionCode: nothing to set here. Tauri 2 derives tauri.android.versionCode from
`version` when bundle.android.versionCode is unset and autoIncrementVersionCode is false:
  versionCode = major*1000000 + minor*1000 + patch
(tauri-cli 2.12.4, src/mobile/android/mod.rs:1173; documented at tauri-utils 2.10.2
src/config.rs:3662). Limits: minor and patch must stay <= 999 or codes collide with the next
minor/major (not enforced by Tauri), the code must be 1..2100000000 (Tauri bails otherwise),
and 0.0.0 is rejected. This script enforces minor, patch <= 999 and major <= 2100.
```
