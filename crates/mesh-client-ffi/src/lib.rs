#[cfg(target_os = "android")]
mod android;
mod client;
mod types;

#[cfg(target_os = "android")]
pub use android::Java_net_meshnode_client_MeshClientAndroid_initAndroid;
pub use client::{MeshClient, MeshClientListener};
pub use types::*;

uniffi::setup_scaffolding!();
