use std::path::Path;
use std::sync::Arc;
use std::time::Duration;

use bytes::Bytes;
use mesh_core::membership::MESH_NS;
use mesh_core::{Node, NodeHandle};
use mesh_proto::{
    Limits, Placement, Scope, ServiceKind, ServiceManifest, encode_raw, valid_service_name,
};
use mesh_runtime::{CodeCache, Runtime, RuntimeConfig, RuntimeError};
use tokio::sync::Mutex;

use crate::deployer::{DeployerTask, DeployerTimings, Shared};
use crate::error::ServicesError;
use crate::gc::{GC_EVERY, GcTask, mark_owned};
use crate::manifest::{
    current_generation, data_ns, gen_key, manifest_key, module_too_large, read_manifest,
};

#[derive(Clone, Debug)]
pub struct ServicesConfig {
    pub cache: Option<CodeCache>,
    pub max_in_flight: usize,
    pub max_memory_mb: Option<u32>,
}

impl Default for ServicesConfig {
    fn default() -> Self {
        ServicesConfig {
            cache: None,
            max_in_flight: RuntimeConfig::default().max_in_flight,
            max_memory_mb: None,
        }
    }
}

fn default_cache(data_dir: &Path) -> CodeCache {
    let dir = data_dir.join("services").join("cache");
    #[cfg(target_os = "android")]
    let cache = CodeCache::Read(dir);
    #[cfg(not(target_os = "android"))]
    let cache = CodeCache::Mmap(dir);
    cache
}

#[derive(Clone, Debug)]
pub struct DeployOpts {
    pub limits: Limits,
    pub placement: Placement,
    pub outbound: Vec<String>,
}

impl Default for DeployOpts {
    fn default() -> Self {
        DeployOpts {
            limits: Limits::default(),
            placement: Placement::AllHosts,
            outbound: Vec::new(),
        }
    }
}

pub struct Services {
    pub(crate) shared: Arc<Shared>,
    deployer: DeployerTask,
    gc: GcTask,
    write: Mutex<()>,
}

impl Services {
    pub async fn start(node: &Node, cfg: ServicesConfig) -> Result<Services, ServicesError> {
        Self::start_inner(node, cfg, DeployerTimings::default(), GC_EVERY)
    }

    #[cfg(feature = "test-hooks")]
    pub async fn start_with_timings(
        node: &Node,
        cfg: ServicesConfig,
        timings: DeployerTimings,
    ) -> Result<Services, ServicesError> {
        Self::start_inner(node, cfg, timings, GC_EVERY)
    }

    fn start_inner(
        node: &Node,
        cfg: ServicesConfig,
        timings: DeployerTimings,
        gc_every: Duration,
    ) -> Result<Services, ServicesError> {
        let handle = node.handle();
        let cache = cfg
            .cache
            .unwrap_or_else(|| default_cache(handle.data_dir()));
        let defaults = RuntimeConfig::default();
        let runtime = Runtime::new(RuntimeConfig {
            cache,
            max_in_flight: cfg.max_in_flight,
            max_memory_mb: cfg.max_memory_mb.unwrap_or(defaults.max_memory_mb),
            ..defaults
        })
        .map_err(ServicesError::Runtime)?;
        let shared = Arc::new(Shared::new(handle, runtime));
        let deployer = DeployerTask::spawn(shared.clone(), timings);
        let gc = GcTask::spawn(shared.clone(), gc_every);
        Ok(Services {
            shared,
            deployer,
            gc,
            write: Mutex::new(()),
        })
    }

    pub async fn shutdown(self) {
        let Services {
            shared,
            deployer,
            gc,
            ..
        } = self;
        gc.stop().await;
        deployer.stop().await;
        drop(shared);
    }

    #[cfg(feature = "test-hooks")]
    pub async fn pause_deployer(&self, on: bool) {
        self.shared.paused.send_replace(on);
        drop(self.shared.scanning.lock().await);
    }

    #[cfg(feature = "test-hooks")]
    pub fn deployer_scans(&self) -> u64 {
        self.shared.scans.load(std::sync::atomic::Ordering::Relaxed)
    }

    #[cfg(feature = "test-hooks")]
    pub async fn start_with_gc_interval(
        node: &Node,
        cfg: ServicesConfig,
        every: Duration,
    ) -> Result<Services, ServicesError> {
        Self::start_inner(node, cfg, DeployerTimings::default(), every)
    }

    #[cfg(any(test, feature = "test-hooks"))]
    pub async fn gc_now(&self) -> Result<(), ServicesError> {
        crate::gc::run_once(&self.shared).await
    }

    #[cfg(feature = "test-hooks")]
    pub fn hold_gc(&self, on: bool) {
        self.shared.gc_hold.send_replace(on);
    }

    #[cfg(feature = "test-hooks")]
    pub async fn gc_held(&self) {
        self.shared.gc_reached.notified().await;
    }

    #[cfg(feature = "test-hooks")]
    pub fn cache_stats(&self) -> (u64, u64) {
        self.shared.runtime.cache_stats()
    }

    #[cfg(feature = "test-hooks")]
    pub fn instantiations(&self) -> u64 {
        self.shared.runtime.instantiations()
    }

    fn node(&self) -> &NodeHandle {
        &self.shared.node
    }

    pub async fn deploy_wasm(
        &self,
        name: &str,
        wasm: Bytes,
        opts: DeployOpts,
    ) -> Result<ServiceManifest, ServicesError> {
        check_name(name)?;
        validate(&draft(name, ServiceKind::Wasm { module: [0; 32] }, &opts))?;
        if let Some(e) = module_too_large(wasm.len() as u64) {
            return Err(ServicesError::InvalidComponent(e));
        }
        let hash = *blake3::hash(&wasm).as_bytes();
        self.shared
            .runtime
            .load(hash, &wasm)
            .await
            .map_err(|e| match e {
                RuntimeError::Invalid(m) | RuntimeError::Compile(m) => {
                    ServicesError::InvalidComponent(m)
                }
                e => ServicesError::Runtime(e),
            })?;
        let _deploying = self.shared.gc_lock.read().await;
        let stored = self.node().blobs().add_bytes(wasm).await?;
        mark_owned(&self.shared, stored)?;
        let kind = ServiceKind::Wasm {
            module: *stored.as_bytes(),
        };
        self.write_new(name, kind, opts).await
    }

    pub async fn deploy_static(
        &self,
        name: &str,
        dir: &Path,
        opts: DeployOpts,
    ) -> Result<ServiceManifest, ServicesError> {
        check_name(name)?;
        validate(&draft(name, ServiceKind::Static { root: [0; 32] }, &opts))?;
        if !tokio::fs::metadata(dir).await?.is_dir() {
            return Err(ServicesError::Io(std::io::Error::other(
                "static site root is not a directory",
            )));
        }
        let _deploying = self.shared.gc_lock.read().await;
        let root = self.node().blobs().add_path(dir).await?;
        mark_owned(&self.shared, root)?;
        let kind = ServiceKind::Static {
            root: *root.as_bytes(),
        };
        self.write_new(name, kind, opts).await
    }

    pub async fn undeploy(&self, name: &str) -> Result<(), ServicesError> {
        check_name(name)?;
        let _w = self.write.lock().await;
        if read_manifest(self.node().store(), name).await?.is_some() {
            self.node()
                .store()
                .delete(MESH_NS, &manifest_key(name))
                .await?;
        }
        Ok(())
    }

    pub async fn purge(&self, name: &str) -> Result<(), ServicesError> {
        check_name(name)?;
        if self.node().scope() != Scope::Full {
            return Err(ServicesError::NotFullReplica("purge"));
        }
        let store = self.node().store();
        let old = current_generation(store, name).await?;
        let new = old.saturating_add(1);
        store
            .set_add(MESH_NS, &gen_key(name), new.to_be_bytes().to_vec())
            .await?;
        store.purge_namespace(&data_ns(name, old)).await?;
        Ok(())
    }

    pub async fn set_placement(
        &self,
        name: &str,
        placement: Placement,
    ) -> Result<ServiceManifest, ServicesError> {
        self.update(name, |m| m.placement = placement).await
    }

    pub async fn set_outbound(
        &self,
        name: &str,
        outbound: Vec<String>,
    ) -> Result<ServiceManifest, ServicesError> {
        self.update(name, |m| m.outbound = outbound).await
    }

    pub async fn set_limits(
        &self,
        name: &str,
        limits: Limits,
    ) -> Result<ServiceManifest, ServicesError> {
        self.update(name, |m| m.limits = limits).await
    }

    async fn update(
        &self,
        name: &str,
        f: impl FnOnce(&mut ServiceManifest),
    ) -> Result<ServiceManifest, ServicesError> {
        check_name(name)?;
        let _w = self.write.lock().await;
        let mut m = read_manifest(self.node().store(), name)
            .await?
            .ok_or(ServicesError::NotFound)?;
        f(&mut m);
        m.version += 1;
        self.put(m).await
    }

    async fn write_new(
        &self,
        name: &str,
        kind: ServiceKind,
        opts: DeployOpts,
    ) -> Result<ServiceManifest, ServicesError> {
        let _w = self.write.lock().await;
        let version = read_manifest(self.node().store(), name)
            .await?
            .map_or(1, |m| m.version + 1);
        let mut m = draft(name, kind, &opts);
        m.version = version;
        self.put(m).await
    }

    async fn put(&self, m: ServiceManifest) -> Result<ServiceManifest, ServicesError> {
        validate(&m)?;
        self.node()
            .store()
            .set(MESH_NS, &manifest_key(&m.name), encode_raw(&m))
            .await?;
        Ok(m)
    }
}

fn check_name(name: &str) -> Result<(), ServicesError> {
    if valid_service_name(name) {
        Ok(())
    } else {
        Err(ServicesError::InvalidName)
    }
}

fn validate(m: &ServiceManifest) -> Result<(), ServicesError> {
    m.validate()
        .map_err(|e| ServicesError::InvalidManifest(e.to_string()))
}

fn draft(name: &str, kind: ServiceKind, opts: &DeployOpts) -> ServiceManifest {
    ServiceManifest {
        name: name.to_owned(),
        kind,
        version: 1,
        limits: opts.limits,
        placement: opts.placement.clone(),
        outbound: opts.outbound.clone(),
    }
}
