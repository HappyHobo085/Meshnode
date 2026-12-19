use std::path::{Path, PathBuf};

pub use mesh_admin::{START_ERROR_FILE, start_error};

pub const DATA_ENV: &str = "MESHD_DATA";

pub fn default_data_dir() -> PathBuf {
    match std::env::var_os(DATA_ENV) {
        Some(dir) if !dir.is_empty() => PathBuf::from(dir),
        _ => mesh_admin::default_data_dir(),
    }
}

pub fn logs_dir(data: &Path) -> PathBuf {
    data.join("logs")
}

pub fn tmp_dir(data: &Path) -> PathBuf {
    data.join("tmp")
}

pub fn write_start_error(data: &Path, message: &str) -> std::io::Result<()> {
    let path = data.join(START_ERROR_FILE);
    mesh_core::local::atomic_write(&path, format!("{message}\n").as_bytes()).map_err(
        |e| match e {
            mesh_core::NodeError::Io(e) => e,
            e => std::io::Error::other(e.to_string()),
        },
    )?;
    #[cfg(windows)]
    mesh_core::local::grant_read_to_authenticated_users(&path)?;
    Ok(())
}

pub fn clear_start_error(data: &Path) -> std::io::Result<()> {
    match std::fs::remove_file(data.join(START_ERROR_FILE)) {
        Err(e) if e.kind() != std::io::ErrorKind::NotFound => Err(e),
        _ => Ok(()),
    }
}
