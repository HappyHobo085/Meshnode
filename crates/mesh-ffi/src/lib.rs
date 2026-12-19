#[cfg(target_os = "android")]
mod android;
mod host;

#[cfg(target_os = "android")]
pub use android::Java_net_meshnode_app_MeshNative_initAndroid;
pub use host::*;

pub fn jni_symbols_anchor() -> Vec<usize> {
    #[cfg(target_os = "android")]
    return std::hint::black_box(android::jni_symbols().to_vec());
    #[cfg(not(target_os = "android"))]
    Vec::new()
}

uniffi::setup_scaffolding!();
