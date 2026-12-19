mod cache;
mod engine;
mod error;
mod handle;
mod host;
mod kv;
mod outbound;
mod ram;
mod stdio;
#[cfg(any(test, feature = "test-hooks"))]
pub mod test_fixtures;

use std::fmt;
use std::path::PathBuf;
use std::sync::Arc;
use std::sync::atomic::AtomicI64;
#[cfg(any(test, feature = "test-hooks"))]
use std::sync::atomic::Ordering;
use std::time::Instant;

use bytes::Bytes;
use mesh_proto::{Limits, NodeId};
use tokio::sync::{OwnedSemaphorePermit, Semaphore};
use wasmtime::Engine;
use wasmtime::component::Linker;
use wasmtime_wasi_http::p2::bindings::ProxyPre;

pub use error::RuntimeError;
#[cfg(any(test, feature = "test-hooks"))]
pub use kv::MemKv;
pub use kv::{KvBackend, KvError};
pub use ram::default_memory_budget_mb;

use cache::Cache;
use engine::EpochTicker;
use handle::Shared;
use host::State;

#[derive(Clone, Debug)]
pub struct RuntimeConfig {
    pub cache: CodeCache,
    pub max_in_flight: usize,
    pub max_memory_mb: u32,
    pub compact_memory: bool,
}

impl Default for RuntimeConfig {
    fn default() -> Self {
        RuntimeConfig {
            cache: CodeCache::None,
            max_in_flight: 64,
            max_memory_mb: default_memory_budget_mb(),
            compact_memory: cfg!(target_os = "android"),
        }
    }
}

#[derive(Debug)]
pub struct SlotGuard {
    _permit: OwnedSemaphorePermit,
}

#[derive(Clone, Debug)]
pub enum CodeCache {
    None,
    Mmap(PathBuf),
    Read(PathBuf),
}

#[derive(Clone)]
pub struct RequestCtx {
    pub service: String,
    pub node_id: NodeId,
    pub kv: Arc<dyn KvBackend>,
    pub limits: Limits,
    pub outbound: Vec<String>,
}

pub struct Runtime {
    engine: Engine,
    linker: Linker<State>,
    shared: Shared,
    cache: Arc<Cache>,
    _ticker: EpochTicker,
}

#[derive(Clone)]
pub struct Loaded {
    hash: [u8; 32],
    pre: ProxyPre<State>,
}

impl fmt::Debug for Loaded {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let hash: String = self.hash[..5].iter().map(|b| format!("{b:02x}")).collect();
        f.debug_struct("Loaded").field("hash", &hash).finish()
    }
}

impl Runtime {
    pub fn new(config: RuntimeConfig) -> Result<Runtime, RuntimeError> {
        let RuntimeConfig {
            cache,
            max_in_flight,
            max_memory_mb,
            compact_memory,
        } = config;
        let engine = engine::new_engine(compact_memory)?;
        let linker = host::world_linker(&engine)?;
        let ticker = EpochTicker::start(&engine)?;
        let cache = Arc::new(Cache::new(cache, &engine));
        let shared = Shared {
            in_flight: Arc::new(Semaphore::new(
                max_in_flight.clamp(1, Semaphore::MAX_PERMITS),
            )),
            max_memory_mb: max_memory_mb.max(1),
            memory: Arc::new(Semaphore::new(max_memory_mb.max(1) as usize)),
            instantiations: Arc::default(),
            ticker: ticker.handle(),
            fixed_wall_ms: Arc::new(AtomicI64::new(handle::REAL_WALL_CLOCK)),
        };
        Ok(Runtime {
            engine,
            linker,
            shared,
            cache,
            _ticker: ticker,
        })
    }

    pub async fn load(&self, hash: [u8; 32], wasm: &[u8]) -> Result<Loaded, RuntimeError> {
        let engine = self.engine.clone();
        let wasm = wasm.to_vec();
        let cache = Arc::clone(&self.cache);
        let component = tokio::task::spawn_blocking(move || cache.load(&engine, &hash, &wasm))
            .await
            .map_err(|e| RuntimeError::Compile(format!("compile task: {e}")))?
            .map_err(|e| RuntimeError::Compile(format!("{e:#}")))?;
        let pre = self
            .linker
            .instantiate_pre(&component)
            .map_err(|e| RuntimeError::Invalid(format!("{e:#}")))?;
        let pre = ProxyPre::new(pre).map_err(|e| RuntimeError::Invalid(format!("{e:#}")))?;
        Ok(Loaded { hash, pre })
    }

    pub async fn handle(
        &self,
        svc: &Loaded,
        req: http::Request<Bytes>,
        ctx: RequestCtx,
    ) -> http::Response<Bytes> {
        handle::serve(&svc.pre, &self.shared, req, ctx).await
    }

    pub async fn acquire_slot(&self, deadline: Instant) -> Option<SlotGuard> {
        let acquire = self.shared.in_flight.clone().acquire_owned();
        match tokio::time::timeout_at(deadline.into(), acquire).await {
            Ok(Ok(permit)) => Some(SlotGuard { _permit: permit }),
            Ok(Err(_)) | Err(_) => None,
        }
    }

    #[cfg(any(test, feature = "test-hooks"))]
    pub fn cache_stats(&self) -> (u64, u64) {
        self.cache.stats()
    }

    #[cfg(any(test, feature = "test-hooks"))]
    pub fn epoch_ticks(&self) -> u64 {
        self.shared.ticker.ticks()
    }

    #[cfg(any(test, feature = "test-hooks"))]
    pub fn set_wall_clock_ms(&self, ms: Option<i64>) {
        let ms = ms.unwrap_or(handle::REAL_WALL_CLOCK);
        self.shared.fixed_wall_ms.store(ms, Ordering::Relaxed);
    }

    #[cfg(any(test, feature = "test-hooks"))]
    pub fn instantiations(&self) -> u64 {
        self.shared.instantiations.load(Ordering::Relaxed)
    }
}
