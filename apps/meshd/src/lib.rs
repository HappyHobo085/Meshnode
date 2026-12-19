pub mod service;

pub use mesh_host::HostConfig as MeshdConfig;

pub const PRODUCT_VERSION: &str = env!("CARGO_PKG_VERSION");

pub fn host_options() -> mesh_host::HostOptions {
    mesh_host::HostOptions {
        product_version: PRODUCT_VERSION.into(),
        ..mesh_host::HostOptions::default()
    }
}
#[cfg(feature = "test-hooks")]
pub use mesh_host::TestOptions;
pub use mesh_host::{
    ConfigError, Daemon, DaemonError, config, lock, logging, paths, record_start_failure,
    wipe_identity,
};
