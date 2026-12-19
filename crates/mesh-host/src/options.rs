use std::sync::Arc;

use crate::power::{Periodic, WakeLockSink};

#[derive(Clone)]
pub struct HostOptions {
    pub admin_socket: bool,
    pub periodic: Periodic,
    pub power: Option<Arc<dyn WakeLockSink>>,
    pub product_version: String,
}

impl Default for HostOptions {
    fn default() -> Self {
        HostOptions {
            admin_socket: true,
            periodic: Periodic::Timers,
            power: None,
            product_version: String::new(),
        }
    }
}
