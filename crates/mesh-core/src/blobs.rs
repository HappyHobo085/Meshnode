use std::collections::HashSet;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;

use bytes::Bytes;
use iroh::Endpoint;
use iroh_blobs::api::Store;
use iroh_blobs::api::downloader::Downloader;
use iroh_blobs::api::proto::BlobStatus;
use iroh_blobs::format::collection::Collection;
use iroh_blobs::hashseq::HashSeq;
use iroh_blobs::store::fs::FsStore;
use iroh_blobs::store::fs::options::Options;
use iroh_blobs::store::{GcConfig, ProtectOutcome};
use iroh_blobs::{BlobFormat, Hash, HashAndFormat};
use mesh_proto::NodeId;
use n0_future::StreamExt;
use tokio::sync::watch;
use tokio::time::{Instant, timeout};
use tracing::{debug, error, warn};

use crate::error::NodeError;
use crate::membership::MembershipSnapshot;
use crate::peers::PeerManager;
use crate::transport::endpoint_id_of;

pub type BlobHash = Hash;

const DIR: &str = "blobs";
const MAX_COLLECTION_ROOT: u64 = 16 << 20;

const PIN_PREFIX: &str = "meshnode/pin/";
const LOOP_GRACE: Duration = Duration::from_secs(5);

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum BlobKind {
    Raw,
    Collection,
}

fn pin_tag(hash: &Hash) -> String {
    format!("{PIN_PREFIX}{hash}")
}

fn err(e: impl std::fmt::Display) -> NodeError {
    NodeError::Iroh(e.to_string())
}

struct Sweep {
    lock: tokio::sync::Mutex<()>,
    state: watch::Sender<SweepState>,
    tick: Duration,
    reported_dead: AtomicBool,
}

#[derive(Clone, Copy)]
struct SweepState {
    phase: u8,
    ticks: u64,
    swept_at: u64,
    last_tick: Instant,
}

impl Sweep {
    fn new(tick: Duration) -> Sweep {
        Sweep {
            lock: tokio::sync::Mutex::new(()),
            state: watch::channel(SweepState {
                phase: 0,
                ticks: 0,
                swept_at: 0,
                last_tick: Instant::now(),
            })
            .0,
            tick,
            reported_dead: AtomicBool::new(false),
        }
    }

    fn dead_after(&self) -> Duration {
        self.tick * 3 + LOOP_GRACE
    }

    fn on_run(&self) -> ProtectOutcome {
        let mut out = ProtectOutcome::Abort;
        self.state.send_modify(|s| {
            s.ticks += 1;
            s.last_tick = Instant::now();
            match s.phase {
                1 => s.phase = 2,
                2 => {
                    s.phase = 0;
                    s.swept_at = s.ticks;
                    out = ProtectOutcome::Continue;
                }
                _ => {}
            }
        });
        out
    }

    fn dead(&self) -> NodeError {
        if !self.reported_dead.swap(true, Ordering::SeqCst) {
            error!("blob GC loop has stopped; blobs can no longer be removed until restart");
        }
        err("blob GC loop has stopped; blobs cannot be removed until the node restarts")
    }

    async fn wait(
        &self,
        rx: &mut watch::Receiver<SweepState>,
        done: impl Fn(&SweepState) -> bool,
    ) -> Result<SweepState, NodeError> {
        loop {
            let s = *rx.borrow_and_update();
            if done(&s) {
                return Ok(s);
            }
            if s.last_tick.elapsed() > self.dead_after() {
                return Err(self.dead());
            }
            let _ = timeout(self.dead_after(), rx.changed()).await;
        }
    }

    async fn run_sweep(&self) -> Result<(), NodeError> {
        let _g = self.lock.lock().await;
        if self.state.borrow().last_tick.elapsed() > self.dead_after() {
            return Err(self.dead());
        }
        let mut rx = self.state.subscribe();
        let before = self.state.borrow().swept_at;
        self.state.send_modify(|s| s.phase = 1);
        let _disarm = Disarm(self);
        let at = self.wait(&mut rx, |s| s.swept_at > before).await?.swept_at;
        self.wait(&mut rx, |s| s.ticks > at).await?;
        Ok(())
    }
}

struct Disarm<'a>(&'a Sweep);

impl Drop for Disarm<'_> {
    fn drop(&mut self) {
        self.0.state.send_modify(|s| s.phase = 0);
    }
}

#[derive(Clone)]
pub(crate) struct PeerSource {
    pub membership: Arc<watch::Sender<Arc<MembershipSnapshot>>>,
    pub peers: PeerManager,
    pub me: NodeId,
}

impl PeerSource {
    fn ranked(&self) -> Vec<NodeId> {
        let snap = self.membership.borrow().clone();
        let mut v: Vec<(u64, NodeId)> = snap
            .members()
            .filter(|(id, _)| **id != self.me && snap.is_effective(id))
            .filter_map(|(id, _)| {
                self.peers
                    .link(id)
                    .map(|rtt| (rtt.unwrap_or(u64::MAX), *id))
            })
            .collect();
        v.sort();
        v.into_iter().map(|(_, id)| id).collect()
    }
}

#[derive(Clone)]
pub struct Blobs {
    store: FsStore,
    downloader: Downloader,
    source: PeerSource,
    sweep: Arc<Sweep>,
}

impl Blobs {
    pub(crate) async fn open(
        data_dir: &Path,
        endpoint: &Endpoint,
        source: PeerSource,
        gc_tick: Duration,
    ) -> Result<Blobs, NodeError> {
        let root = data_dir.join(DIR);
        let mut opts = Options::new(&root);
        let sweep = Arc::new(Sweep::new(gc_tick));
        let cb = sweep.clone();
        opts.gc = Some(GcConfig {
            interval: gc_tick,
            add_protected: Some(Arc::new(move |_live| {
                let out = cb.on_run();
                Box::pin(async move { out })
            })),
        });
        let store = FsStore::load_with_opts(root.join("blobs.db"), opts)
            .await
            .map_err(err)?;
        let downloader = Downloader::new(&store, endpoint);
        Ok(Blobs {
            store,
            downloader,
            source,
            sweep,
        })
    }

    pub(crate) fn protocol(&self) -> iroh_blobs::BlobsProtocol {
        iroh_blobs::BlobsProtocol::new(&self.store, None)
    }

    pub(crate) async fn shutdown(&self) {
        if let Err(e) = self.store.shutdown().await {
            debug!(error = %e, "blob store shutdown");
        }
    }

    fn api(&self) -> &Store {
        &self.store
    }

    async fn pin(&self, hash: Hash, format: BlobFormat) -> Result<(), NodeError> {
        self.api()
            .tags()
            .set(pin_tag(&hash), HashAndFormat { hash, format })
            .await
            .map_err(err)
    }

    pub async fn is_pinned(&self, hash: Hash) -> Result<bool, NodeError> {
        let t = self.api().tags().get(pin_tag(&hash)).await.map_err(err)?;
        Ok(t.is_some_and(|t| t.hash == hash))
    }

    pub async fn pins(&self) -> Result<Vec<(Hash, BlobKind)>, NodeError> {
        let mut tags = Box::pin(
            self.api()
                .tags()
                .list_prefix(PIN_PREFIX)
                .await
                .map_err(err)?,
        );
        let mut out = Vec::new();
        while let Some(t) = tags.next().await {
            let t = t.map_err(err)?;
            let kind = if t.format == BlobFormat::Raw {
                BlobKind::Raw
            } else {
                BlobKind::Collection
            };
            out.push((t.hash, kind));
        }
        Ok(out)
    }

    pub async fn remove(&self, hash: Hash) -> Result<(), NodeError> {
        self.remove_many(&[hash]).await
    }

    pub async fn remove_many(&self, hashes: &[Hash]) -> Result<(), NodeError> {
        let mut sweep = false;
        for hash in hashes {
            let deleted = self.api().tags().delete(pin_tag(hash)).await.map_err(err)?;
            sweep = sweep || deleted > 0 || self.root_complete(*hash).await?;
        }
        if !sweep {
            return Ok(());
        }
        self.sweep.run_sweep().await
    }

    pub async fn add_bytes(&self, bytes: Bytes) -> Result<Hash, NodeError> {
        let tt = self.api().add_bytes(bytes).temp_tag().await.map_err(err)?;
        let h = tt.hash();
        self.pin(h, BlobFormat::Raw).await?;
        Ok(h)
    }

    pub async fn add_path(&self, path: &Path) -> Result<Hash, NodeError> {
        let meta = tokio::fs::metadata(path).await?;
        if meta.is_file() {
            let tt = self.api().add_path(path).temp_tag().await.map_err(err)?;
            let h = tt.hash();
            self.pin(h, BlobFormat::Raw).await?;
            return Ok(h);
        }
        let root = path.to_owned();
        let files = tokio::task::spawn_blocking(move || list_files(&root))
            .await
            .map_err(crate::node::join_err)??;
        let mut keep = Vec::with_capacity(files.len());
        let mut coll = Vec::with_capacity(files.len());
        for (rel, abs) in files {
            let tt = self.api().add_path(&abs).temp_tag().await.map_err(err)?;
            coll.push((rel, tt.hash()));
            keep.push(tt);
        }
        let tt = Collection::from_iter(coll)
            .store(self.api())
            .await
            .map_err(err)?;
        let h = tt.hash();
        self.pin(h, BlobFormat::HashSeq).await?;
        drop(keep);
        Ok(h)
    }

    pub async fn has(&self, hash: Hash) -> Result<bool, NodeError> {
        self.root_complete(hash).await
    }

    pub async fn has_collection(&self, hash: Hash) -> Result<bool, NodeError> {
        let Some(c) = self.load_collection(hash).await? else {
            return Ok(false);
        };
        for (_, h) in c.iter() {
            if !self.root_complete(*h).await? {
                return Ok(false);
            }
        }
        Ok(true)
    }

    pub async fn collection_entries(
        &self,
        hash: Hash,
    ) -> Result<Option<Vec<(String, Hash)>>, NodeError> {
        let c = self.load_collection(hash).await?;
        Ok(c.map(|c| c.iter().map(|(n, h)| (n.clone(), *h)).collect()))
    }

    pub async fn size(&self, hash: Hash) -> Result<Option<u64>, NodeError> {
        match self.api().blobs().status(hash).await.map_err(err)? {
            BlobStatus::Complete { size } => Ok(Some(size)),
            _ => Ok(None),
        }
    }

    async fn root_complete(&self, hash: Hash) -> Result<bool, NodeError> {
        self.api().blobs().has(hash).await.map_err(err)
    }

    async fn pinned_format(&self, hash: Hash) -> Result<Option<BlobFormat>, NodeError> {
        let t = self.api().tags().get(pin_tag(&hash)).await.map_err(err)?;
        Ok(t.filter(|t| t.hash == hash).map(|t| t.format))
    }

    async fn load_collection(&self, hash: Hash) -> Result<Option<Collection>, NodeError> {
        match self.api().blobs().status(hash).await.map_err(err)? {
            BlobStatus::Complete { size } if size <= MAX_COLLECTION_ROOT => {}
            _ => return Ok(None),
        }
        let root = self.api().blobs().get_bytes(hash).await.map_err(err)?;
        let Some(meta) = HashSeq::try_from(root).ok().and_then(|s| s.get(0)) else {
            return Ok(None);
        };
        match self.api().blobs().status(meta).await.map_err(err)? {
            BlobStatus::Complete { size } if size > MAX_COLLECTION_ROOT => {
                Err(err("collection metadata too large"))
            }
            BlobStatus::Complete { .. } => Ok(Collection::load(hash, self.api()).await.ok()),
            _ => Ok(None),
        }
    }

    pub async fn fetch(&self, hash: Hash) -> Result<(), NodeError> {
        let _tt = self.temp_tag(HashAndFormat::raw(hash)).await?;
        if self.root_complete(hash).await? {
            if self.pinned_format(hash).await?.is_none() {
                self.pin(hash, BlobFormat::Raw).await?;
            }
            return Ok(());
        }
        self.fetch_with(HashAndFormat::raw(hash)).await
    }

    pub async fn fetch_collection(&self, hash: Hash) -> Result<(), NodeError> {
        let _tt = self.temp_tag(HashAndFormat::hash_seq(hash)).await?;
        if self.has_collection(hash).await? {
            return self.pin(hash, BlobFormat::HashSeq).await;
        }
        self.fetch_with(HashAndFormat::hash_seq(hash)).await
    }

    async fn temp_tag(&self, req: HashAndFormat) -> Result<iroh_blobs::api::TempTag, NodeError> {
        self.api().tags().temp_tag(req).await.map_err(err)
    }

    async fn fetch_with(&self, req: HashAndFormat) -> Result<(), NodeError> {
        for peer in self.source.ranked() {
            let Ok(pid) = endpoint_id_of(&peer) else {
                continue;
            };
            match self.downloader.download(req, vec![pid]).await {
                Ok(()) => return self.pin(req.hash, req.format).await,
                Err(e) => warn!(peer = %peer.short(), error = %e, "blob fetch failed"),
            }
        }
        Err(NodeError::BlobUnavailable)
    }

    pub async fn read(&self, hash: Hash) -> Result<Bytes, NodeError> {
        if !self.root_complete(hash).await? {
            return Err(NodeError::BlobUnavailable);
        }
        self.api().blobs().get_bytes(hash).await.map_err(err)
    }

    pub async fn export(&self, hash: Hash, dest: &Path) -> Result<(), NodeError> {
        if self.pinned_format(hash).await? != Some(BlobFormat::HashSeq) {
            make_parent(dest).await?;
            self.api().blobs().export(hash, dest).await.map_err(err)?;
            return Ok(());
        }
        let c = self
            .load_collection(hash)
            .await?
            .ok_or(NodeError::BlobUnavailable)?;
        let mut seen = HashSet::new();
        let mut targets = Vec::new();
        for (name, h) in c.iter() {
            let rel = safe_rel(name)?;
            if !seen.insert(rel.clone()) {
                return Err(err(format!("duplicate name {name:?} in collection")));
            }
            targets.push((dest.join(rel), *h));
        }
        tokio::fs::create_dir_all(dest).await?;
        for (path, h) in targets {
            make_parent(&path).await?;
            self.api().blobs().export(h, &path).await.map_err(err)?;
        }
        Ok(())
    }

    #[cfg(any(test, feature = "test-hooks"))]
    pub async fn add_named_for_test(
        &self,
        entries: Vec<(String, Bytes)>,
    ) -> Result<Hash, NodeError> {
        let mut keep = Vec::new();
        let mut coll = Vec::new();
        for (name, data) in entries {
            let tt = self.api().add_bytes(data).temp_tag().await.map_err(err)?;
            coll.push((name, tt.hash()));
            keep.push(tt);
        }
        let tt = Collection::from_iter(coll)
            .store(self.api())
            .await
            .map_err(err)?;
        self.pin(tt.hash(), BlobFormat::HashSeq).await?;
        Ok(tt.hash())
    }
}

async fn make_parent(p: &Path) -> Result<(), NodeError> {
    if let Some(parent) = p.parent() {
        tokio::fs::create_dir_all(parent).await?;
    }
    Ok(())
}

fn safe_rel(name: &str) -> Result<PathBuf, NodeError> {
    let bad = |c: &str| c.is_empty() || c == "." || c == ".." || c.contains(['\\', ':', '\0']);
    if name.split('/').any(bad) {
        return Err(err(format!("unsafe name {name:?} in collection")));
    }
    Ok(name.split('/').collect())
}

fn list_files(root: &Path) -> std::io::Result<Vec<(String, PathBuf)>> {
    let mut out = Vec::new();
    let mut stack = vec![(root.to_owned(), String::new())];
    while let Some((dir, prefix)) = stack.pop() {
        for entry in std::fs::read_dir(&dir)? {
            let entry = entry?;
            let name = entry.file_name().to_string_lossy().into_owned();
            let rel = if prefix.is_empty() {
                name
            } else {
                format!("{prefix}/{name}")
            };
            let ft = entry.file_type()?;
            if ft.is_dir() {
                stack.push((entry.path(), rel));
            } else if ft.is_file() {
                out.push((rel, entry.path()));
            }
        }
    }
    out.sort();
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn dropped_sweep_disarms() {
        let sweep = Sweep::new(Duration::from_secs(3600));
        {
            let run = sweep.run_sweep();
            tokio::pin!(run);
            assert!(
                timeout(Duration::from_millis(50), &mut run).await.is_err(),
                "no sweep can finish without a tick"
            );
            assert_eq!(sweep.state.borrow().phase, 1);
        }
        assert_eq!(sweep.state.borrow().phase, 0, "dropped mid-sweep: disarmed");
        assert!(matches!(sweep.on_run(), ProtectOutcome::Abort));
    }
}
