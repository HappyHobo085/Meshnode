use std::fmt;
use std::io;
use std::path::{Path, PathBuf};

use crate::{ConfigError, DaemonError};

pub mod linux;
pub mod macos;

#[cfg(windows)]
pub mod eventlog;
#[cfg(windows)]
pub mod windows;

pub const SERVICE_NAME: &str = "meshnode";

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ServiceStatus {
    NotInstalled,
    Stopped,
    Starting,
    Running,
    Stopping,
}

impl fmt::Display for ServiceStatus {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            ServiceStatus::NotInstalled => "not installed",
            ServiceStatus::Stopped => "installed, stopped",
            ServiceStatus::Starting => "installed, starting",
            ServiceStatus::Running => "installed, running",
            ServiceStatus::Stopping => "installed, stopping",
        })
    }
}

#[derive(Debug, thiserror::Error)]
pub enum ServiceError {
    #[error("service {action} requires {PRIVILEGED}")]
    NeedsPrivileges { action: &'static str },
    #[error("the {SERVICE_NAME} service is not installed")]
    NotInstalled,
    #[error(
        "the {SERVICE_NAME} service is already installed (run `meshd service uninstall` first)"
    )]
    AlreadyInstalled,
    #[error("OS services are not supported on this platform")]
    Unsupported,
    #[error("{what}: {source}")]
    Io { what: String, source: io::Error },
    #[error("{0}")]
    Failed(String),
    #[error(transparent)]
    Config(#[from] ConfigError),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ServiceExit {
    NoError,
    ServiceSpecific(u32),
}

pub fn service_exit(err: &DaemonError) -> (ServiceExit, bool) {
    if err.is_incompatible() {
        (ServiceExit::NoError, true)
    } else {
        (ServiceExit::ServiceSpecific(1), true)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PackageGate {
    Allow,
    Refuse,
}

pub fn is_package_managed(marker_exists: bool, from_package: bool) -> PackageGate {
    if marker_exists && !from_package {
        PackageGate::Refuse
    } else {
        PackageGate::Allow
    }
}

pub fn package_marker() -> Option<PathBuf> {
    #[cfg(target_os = "linux")]
    {
        Some(PathBuf::from("/usr/share/meshnode/packaged"))
    }
    #[cfg(windows)]
    {
        windows::install_dir().ok().map(|d| d.join("packaged"))
    }
    #[cfg(not(any(target_os = "linux", windows)))]
    {
        None
    }
}

pub fn apply_admin_sid(
    cfg: &mut crate::MeshdConfig,
    resolve: impl FnOnce() -> Result<String, ServiceError>,
) -> Result<bool, ServiceError> {
    if cfg.admin.windows_user_sid.is_some() {
        return Ok(false);
    }
    let sid = resolve()?;
    cfg.set("admin.windows_user_sid", &sid)?;
    Ok(true)
}

#[cfg(windows)]
const PRIVILEGED: &str = "Administrator";
#[cfg(not(windows))]
const PRIVILEGED: &str = "root";

pub(crate) fn io_err(what: impl Into<String>) -> impl FnOnce(io::Error) -> ServiceError {
    let what = what.into();
    move |source| ServiceError::Io { what, source }
}

pub fn is_elevated() -> bool {
    #[cfg(unix)]
    {
        unsafe { libc::geteuid() == 0 }
    }
    #[cfg(windows)]
    {
        windows::token_is_elevated()
    }
    #[cfg(not(any(unix, windows)))]
    {
        false
    }
}

fn require_privileges(action: &'static str) -> Result<(), ServiceError> {
    if !cfg!(any(windows, target_os = "linux", target_os = "macos")) {
        return Err(ServiceError::Unsupported);
    }
    if is_elevated() {
        Ok(())
    } else {
        Err(ServiceError::NeedsPrivileges { action })
    }
}

#[cfg(target_os = "linux")]
use linux as platform;
#[cfg(target_os = "macos")]
use macos as platform;
#[cfg(windows)]
use windows as platform;

#[cfg(not(any(windows, target_os = "linux", target_os = "macos")))]
mod platform {
    use std::path::Path;

    use super::{ServiceError, ServiceStatus};

    pub fn install(_data: &Path, _admin_user: Option<&str>) -> Result<(), ServiceError> {
        Err(ServiceError::Unsupported)
    }
    pub fn installed() -> Result<super::Installed, ServiceError> {
        Err(ServiceError::Unsupported)
    }
    pub fn uninstall() -> Result<(), ServiceError> {
        Err(ServiceError::Unsupported)
    }
    pub fn start() -> Result<(), ServiceError> {
        Err(ServiceError::Unsupported)
    }
    pub fn stop() -> Result<(), ServiceError> {
        Err(ServiceError::Unsupported)
    }
    pub fn status() -> Result<ServiceStatus, ServiceError> {
        Err(ServiceError::Unsupported)
    }
}

pub fn default_data_dir() -> PathBuf {
    #[cfg(windows)]
    if let Ok(dir) = windows::default_data_dir() {
        return dir;
    }
    mesh_admin::default_data_dir()
}

pub fn install(data: &Path, admin_user: Option<&str>) -> Result<(), ServiceError> {
    require_privileges("install")?;
    #[cfg(not(windows))]
    if admin_user.is_some() {
        return Err(ServiceError::Failed(
            "--admin-user is only supported on Windows".into(),
        ));
    }
    let data =
        std::path::absolute(data).map_err(io_err(format!("resolving {}", data.display())))?;
    platform::install(&data, admin_user)
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Installed {
    No,
    DataDir(PathBuf),
    UnknownDataDir,
}

impl Installed {
    pub fn from_registration(text: Option<&str>, parse: fn(&str) -> Option<PathBuf>) -> Self {
        match text {
            None => Installed::No,
            Some(t) => parse(t).map_or(Installed::UnknownDataDir, Installed::DataDir),
        }
    }
}

pub fn purge_target(
    installed: &Installed,
    requested: Option<&Path>,
) -> Result<PathBuf, ServiceError> {
    let dir = match installed {
        Installed::No => return Err(ServiceError::NotInstalled),
        Installed::UnknownDataDir => {
            return Err(ServiceError::Failed(
                "cannot read the installed service's data directory; nothing was purged".into(),
            ));
        }
        Installed::DataDir(dir) => dir,
    };
    if let Some(requested) = requested
        && !same_dir(requested, dir)
    {
        return Err(ServiceError::Failed(format!(
            "the installed service uses the data directory {}, not {}; nothing was changed",
            dir.display(),
            requested.display()
        )));
    }
    Ok(dir.clone())
}

pub fn same_dir(a: &Path, b: &Path) -> bool {
    let norm = |p: &Path| {
        let p = std::path::absolute(p).unwrap_or_else(|_| p.to_path_buf());
        let s = p
            .to_string_lossy()
            .trim_end_matches(['/', '\\'])
            .to_string();
        if cfg!(windows) { s.to_lowercase() } else { s }
    };
    norm(a) == norm(b)
}

pub fn uninstall(
    requested: Option<&Path>,
    purge_data: bool,
) -> Result<Option<PathBuf>, ServiceError> {
    require_privileges("uninstall")?;
    let installed = platform::installed()?;
    if installed == Installed::No {
        return Err(ServiceError::NotInstalled);
    }
    let purge = if purge_data {
        Some(purge_target(&installed, requested)?)
    } else {
        None
    };
    platform::uninstall()?;
    if let Some(dir) = &purge {
        match std::fs::remove_dir_all(dir) {
            Err(e) if e.kind() != io::ErrorKind::NotFound => {
                return Err(io_err(format!("removing {}", dir.display()))(e));
            }
            _ => {}
        }
    }
    Ok(purge)
}

pub fn start() -> Result<(), ServiceError> {
    require_privileges("start")?;
    platform::start()
}

pub fn stop() -> Result<(), ServiceError> {
    require_privileges("stop")?;
    platform::stop()
}

pub fn installed() -> Result<Installed, ServiceError> {
    platform::installed()
}

pub fn status() -> Result<ServiceStatus, ServiceError> {
    platform::status()
}

#[cfg(any(target_os = "linux", target_os = "macos"))]
mod unix {
    use std::os::unix::fs::PermissionsExt;
    use std::path::Path;
    use std::process::{Command, Output};

    use super::{ServiceError, io_err};

    pub const INSTALLED_BINARY: &str = "/usr/local/bin/meshd";

    pub fn run(program: &str, args: &[&str]) -> Result<(), ServiceError> {
        let out = output(program, args)?;
        if out.status.success() {
            return Ok(());
        }
        Err(ServiceError::Failed(format!(
            "`{program} {}` failed ({}): {}",
            args.join(" "),
            out.status,
            String::from_utf8_lossy(&out.stderr).trim()
        )))
    }

    pub fn output(program: &str, args: &[&str]) -> Result<Output, ServiceError> {
        Command::new(program)
            .args(args)
            .output()
            .map_err(io_err(format!("running {program}")))
    }

    pub fn install_binary() -> Result<(), ServiceError> {
        let target = Path::new(INSTALLED_BINARY);
        let source = std::env::current_exe().map_err(io_err("finding the meshd executable"))?;
        if let (Ok(a), Ok(b)) = (source.canonicalize(), target.canonicalize())
            && a == b
        {
            return Ok(());
        }
        let dir = target.parent().expect("an absolute path");
        std::fs::create_dir_all(dir).map_err(io_err(format!("creating {}", dir.display())))?;
        let tmp = dir.join(".meshd.install");
        std::fs::copy(&source, &tmp).map_err(io_err(format!(
            "copying {} to {}",
            source.display(),
            tmp.display()
        )))?;
        std::fs::set_permissions(&tmp, std::fs::Permissions::from_mode(0o755))
            .map_err(io_err(format!("setting the mode of {}", tmp.display())))?;
        std::fs::rename(&tmp, target).map_err(io_err(format!("installing {}", target.display())))
    }

    pub fn write_file(path: &Path, text: &str) -> Result<(), ServiceError> {
        std::fs::write(path, text).map_err(io_err(format!("writing {}", path.display())))?;
        std::fs::set_permissions(path, std::fs::Permissions::from_mode(0o644))
            .map_err(io_err(format!("setting the mode of {}", path.display())))
    }

    pub fn read_registration(path: &Path) -> Result<Option<String>, ServiceError> {
        match std::fs::read_to_string(path) {
            Ok(t) => Ok(Some(t)),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(None),
            Err(e) => Err(io_err(format!("reading {}", path.display()))(e)),
        }
    }

    pub fn remove_file(path: &Path) -> Result<(), ServiceError> {
        match std::fs::remove_file(path) {
            Err(e) if e.kind() != std::io::ErrorKind::NotFound => {
                Err(io_err(format!("removing {}", path.display()))(e))
            }
            _ => Ok(()),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn service_exit_incompatible_stops() {
        let incompatible = DaemonError::Node(mesh_core::NodeError::Incompatible {
            file: "store".into(),
            detail: "store schema 2, this build reads 1".into(),
        });
        assert_eq!(service_exit(&incompatible), (ServiceExit::NoError, true));
        let other = DaemonError::AlreadyRunning(PathBuf::from("/var/lib/meshnode"));
        assert_eq!(
            service_exit(&other),
            (ServiceExit::ServiceSpecific(1), true)
        );
    }

    #[test]
    fn package_marker_gates_install() {
        assert_eq!(is_package_managed(true, false), PackageGate::Refuse);
        assert_eq!(is_package_managed(true, true), PackageGate::Allow);
        assert_eq!(is_package_managed(false, false), PackageGate::Allow);
        assert_eq!(is_package_managed(false, true), PackageGate::Allow);
    }

    #[test]
    fn admin_user_kept_on_upgrade() {
        let sid = "S-1-5-21-1-2-3-1001";
        let mut cfg = crate::MeshdConfig::default();
        cfg.set("admin.windows_user_sid", sid).unwrap();
        let changed = apply_admin_sid(&mut cfg, || panic!("must not resolve")).unwrap();
        assert!(!changed);
        assert_eq!(cfg.admin.windows_user_sid.as_deref(), Some(sid));

        let mut fresh = crate::MeshdConfig::default();
        let changed = apply_admin_sid(&mut fresh, || Ok("S-1-5-21-9-9-9-1002".into())).unwrap();
        assert!(changed);
        assert_eq!(
            fresh.admin.windows_user_sid.as_deref(),
            Some("S-1-5-21-9-9-9-1002")
        );
        let err = apply_admin_sid(&mut crate::MeshdConfig::default(), || {
            Err(ServiceError::Failed(
                "cannot resolve the installing user x".into(),
            ))
        })
        .unwrap_err();
        assert!(err.to_string().contains("cannot resolve"), "{err}");
    }

    fn parse_fixed(_: &str) -> Option<PathBuf> {
        Some(PathBuf::from("/var/lib/meshnode"))
    }

    fn parse_none(_: &str) -> Option<PathBuf> {
        None
    }

    #[test]
    fn registration_is_read_back() {
        assert_eq!(
            Installed::from_registration(None, parse_fixed),
            Installed::No
        );
        assert_eq!(
            Installed::from_registration(Some("x"), parse_fixed),
            Installed::DataDir("/var/lib/meshnode".into())
        );
        assert_eq!(
            Installed::from_registration(Some("x"), parse_none),
            Installed::UnknownDataDir
        );
    }

    #[test]
    fn purge_targets_only_the_installed_data_dir() {
        let base = std::env::temp_dir();
        let installed_dir = base.join("meshnode-installed");
        let installed = Installed::DataDir(installed_dir.clone());
        assert_eq!(purge_target(&installed, None).unwrap(), installed_dir);
        let spelled = PathBuf::from(format!(
            "{}{}",
            installed_dir.display(),
            std::path::MAIN_SEPARATOR
        ));
        assert_eq!(
            purge_target(&installed, Some(&spelled)).unwrap(),
            installed_dir
        );
        let other = base.join("somewhere-else");
        let err = purge_target(&installed, Some(&other)).unwrap_err();
        assert!(matches!(err, ServiceError::Failed(_)), "{err:?}");
        assert!(err.to_string().contains("nothing was changed"), "{err}");
        assert!(matches!(
            purge_target(&Installed::No, None),
            Err(ServiceError::NotInstalled)
        ));
        assert!(matches!(
            purge_target(&Installed::UnknownDataDir, None),
            Err(ServiceError::Failed(_))
        ));
    }

    #[cfg(windows)]
    #[test]
    fn data_dirs_compare_without_case_on_windows() {
        assert!(same_dir(
            Path::new(r"C:\ProgramData\Meshnode"),
            Path::new(r"c:\programdata\meshnode\")
        ));
    }
}
