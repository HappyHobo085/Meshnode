use std::fmt;
use std::path::{Path, PathBuf};

use tokio::io::{AsyncRead, AsyncWrite};

use crate::AdminError;

pub trait AdminIo: AsyncRead + AsyncWrite + Unpin + Send {}
impl<T: AsyncRead + AsyncWrite + Unpin + Send> AdminIo for T {}

pub type AdminStream = Box<dyn AdminIo>;

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Endpoint {
    #[cfg(unix)]
    Socket(PathBuf),
    #[cfg(windows)]
    Pipe(String),
}

impl fmt::Display for Endpoint {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            #[cfg(unix)]
            Endpoint::Socket(p) => write!(f, "{}", p.display()),
            #[cfg(windows)]
            Endpoint::Pipe(name) => f.write_str(name),
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Access {
    CurrentUserOnly,
    #[cfg(unix)]
    UnixGroup {
        group: String,
    },
    #[cfg(windows)]
    WindowsUser {
        sid: String,
    },
}

pub fn default_data_dir() -> PathBuf {
    #[cfg(windows)]
    {
        let base = std::env::var_os("ProgramData").unwrap_or_else(|| r"C:\ProgramData".into());
        PathBuf::from(base).join("meshnode")
    }
    #[cfg(target_os = "macos")]
    {
        PathBuf::from("/Library/Application Support/meshnode")
    }
    #[cfg(not(any(windows, target_os = "macos")))]
    {
        PathBuf::from("/var/lib/meshnode")
    }
}

pub const START_ERROR_FILE: &str = "start-error.txt";

pub fn start_error(data_dir: &Path) -> Option<String> {
    let text = match std::fs::read_to_string(data_dir.join(START_ERROR_FILE)) {
        Ok(text) => text,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return None,
        #[cfg(unix)]
        Err(e) if e.kind() == std::io::ErrorKind::PermissionDenied => return None,
        Err(e) => return Some(format!("(start error unreadable: {e})")),
    };
    let line = text.lines().next()?.trim();
    (!line.is_empty()).then(|| line.to_owned())
}

pub fn access_denied(data_dir: &Path) -> bool {
    #[cfg(unix)]
    {
        std::fs::metadata(data_dir.join("admin.sock"))
            .is_err_and(|e| e.kind() == std::io::ErrorKind::PermissionDenied)
    }
    #[cfg(not(unix))]
    {
        let _ = data_dir;
        false
    }
}

pub fn endpoint_for(data_dir: &Path) -> Endpoint {
    #[cfg(unix)]
    {
        Endpoint::Socket(data_dir.join("admin.sock"))
    }
    #[cfg(windows)]
    {
        let dir = canonical(data_dir);
        if dir == canonical(&default_data_dir()) {
            return Endpoint::Pipe(r"\\.\pipe\meshnode-admin".into());
        }
        let hash = blake3::hash(dir.as_bytes());
        Endpoint::Pipe(format!(r"\\.\pipe\meshnode-admin-{}", &hash.to_hex()[..8]))
    }
}

#[cfg(windows)]
fn canonical(dir: &Path) -> String {
    let p = std::fs::canonicalize(dir)
        .or_else(|_| std::path::absolute(dir))
        .unwrap_or_else(|_| dir.to_path_buf());
    let s = p.to_string_lossy().to_lowercase();
    match s.strip_prefix(r"\\?\") {
        Some(rest) if !rest.starts_with(r"unc\") => rest.to_string(),
        _ => s,
    }
}

pub async fn connect_raw(endpoint: &Endpoint) -> Result<AdminStream, AdminError> {
    match endpoint {
        #[cfg(unix)]
        Endpoint::Socket(path) => crate::transport_unix::connect(path).await,
        #[cfg(windows)]
        Endpoint::Pipe(name) => crate::transport_windows::connect(name).await,
    }
}

#[cfg(unix)]
pub(crate) use crate::transport_unix::Listener;
#[cfg(windows)]
pub(crate) use crate::transport_windows::Listener;

pub(crate) fn bind(endpoint: &Endpoint, access: &Access) -> Result<Listener, AdminError> {
    match endpoint {
        #[cfg(unix)]
        Endpoint::Socket(path) => Listener::bind(path, access),
        #[cfg(windows)]
        Endpoint::Pipe(name) => Listener::bind(name, access),
    }
}

#[cfg(test)]
mod start_error_tests {
    use super::*;

    #[test]
    fn start_error_reads_the_first_line_and_reports_an_unreadable_file() {
        let dir = tempfile::tempdir().unwrap();
        assert_eq!(start_error(dir.path()), None);
        std::fs::write(dir.path().join(START_ERROR_FILE), "why\nmore\n").unwrap();
        assert_eq!(start_error(dir.path()).as_deref(), Some("why"));
        std::fs::remove_file(dir.path().join(START_ERROR_FILE)).unwrap();
        std::fs::create_dir(dir.path().join(START_ERROR_FILE)).unwrap();
        let shown = start_error(dir.path()).unwrap();
        assert!(shown.starts_with("(start error unreadable: "), "{shown}");
    }

    #[cfg(unix)]
    #[test]
    fn start_error_in_a_directory_without_access_is_unknown() {
        use std::os::unix::fs::PermissionsExt;
        let dir = tempfile::tempdir().unwrap();
        let data = dir.path().join("data");
        std::fs::create_dir(&data).unwrap();
        std::fs::write(data.join(START_ERROR_FILE), "why\n").unwrap();
        std::fs::set_permissions(&data, std::fs::Permissions::from_mode(0o000)).unwrap();
        let denied = std::fs::metadata(data.join(START_ERROR_FILE))
            .is_err_and(|e| e.kind() == std::io::ErrorKind::PermissionDenied);
        let (shown, no_access) = (start_error(&data), access_denied(&data));
        std::fs::set_permissions(&data, std::fs::Permissions::from_mode(0o700)).unwrap();
        if denied {
            assert_eq!(shown, None);
            assert!(no_access);
        }
        assert!(!access_denied(&data));
        assert!(!access_denied(&dir.path().join("missing")));
    }
}
