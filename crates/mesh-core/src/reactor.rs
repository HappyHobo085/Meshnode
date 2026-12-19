use std::collections::HashMap;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};

use mesh_proto::{MeshGenesis, NodeAddrBytes, NodeId};
use mesh_store::Change;
use tokio::sync::broadcast::Receiver;
use tokio::sync::broadcast::error::{RecvError, TryRecvError};
use tokio::sync::{Notify, broadcast, watch};
use tokio_util::sync::CancellationToken;
use tracing::{error, info, warn};

use crate::db::StoreHandle;
use crate::error::NodeError;
use crate::events::NodeEvent;
use crate::membership::{MESH_NS, MembershipSnapshot, MeshAcceptor};
use crate::node::NodeStatus;
use crate::peers::{PeerManager, SignOut};
use crate::transport::REMOVED;

#[derive(Clone)]
pub(crate) struct ReactorCtx {
    pub store: StoreHandle,
    pub acc: Arc<MeshAcceptor>,
    pub genesis: MeshGenesis,
    pub me: NodeId,
    pub membership: Arc<watch::Sender<Arc<MembershipSnapshot>>>,
    pub status: Arc<watch::Sender<NodeStatus>>,
    pub peers: PeerManager,
    pub events: broadcast::Sender<NodeEvent>,
    pub force_lagged: Arc<Notify>,
    pub lose_events: Arc<AtomicBool>,
    pub signout: Arc<SignOut>,
    pub rebootstrapping: Arc<AtomicBool>,
}

pub(crate) struct Reactor {
    ctx: ReactorCtx,
    rx: Receiver<Change>,
    scanned: bool,
    applied: HashMap<NodeId, u64>,
    no_host: bool,
}

impl Reactor {
    pub fn new(ctx: ReactorCtx) -> Reactor {
        Reactor {
            rx: ctx.store.raw().subscribe(),
            scanned: false,
            ctx,
            applied: HashMap::new(),
            no_host: false,
        }
    }

    pub async fn run(mut self, cancel: CancellationToken) {
        if !self.scanned {
            self.rescan_logged(true).await;
        }
        loop {
            let mut rescan = false;
            let mut lagged = false;
            tokio::select! {
                _ = cancel.cancelled() => return,
                _ = self.ctx.force_lagged.notified() => lagged = true,
                _ = self.ctx.signout.proved() => {
                    info!("sign-out reached a peer; stopping");
                    self.ctx.peers.stop();
                    continue;
                }
                r = self.rx.recv() => match r {
                    Ok(ch) => rescan |= is_mesh(&ch) && !self.lost(),
                    Err(RecvError::Lagged(n)) => {
                        warn!(missed = n, "change events lagged; rescanning");
                        lagged = true;
                    }
                    Err(RecvError::Closed) => return,
                },
            }
            loop {
                match self.rx.try_recv() {
                    Ok(ch) => rescan |= is_mesh(&ch) && !self.lost(),
                    Err(TryRecvError::Lagged(_)) => lagged = true,
                    Err(TryRecvError::Empty) => break,
                    Err(TryRecvError::Closed) => return,
                }
            }
            self.ctx.peers.wake_all();
            if rescan || lagged {
                self.rescan_logged(lagged).await;
            }
        }
    }

    fn lost(&self) -> bool {
        self.ctx.lose_events.load(Ordering::SeqCst)
    }

    pub async fn rescan_logged(&mut self, lagged: bool) {
        self.scanned = true;
        if let Err(e) = self.rescan(lagged).await {
            error!(error = %e, "membership rescan failed");
        }
    }

    pub async fn rescan(&mut self, lagged: bool) -> Result<(), NodeError> {
        let c = &self.ctx;
        if lagged {
            self.applied.clear();
        }
        let g = c.genesis.clone();
        let snap = c
            .store
            .call_raw(move |s| MembershipSnapshot::load(s, &g))
            .await?;

        for (id, removal) in snap.removals() {
            if self.applied.get(id).is_some_and(|&c| c >= removal.cutoff) {
                continue;
            }
            let (origin, cutoff) = (*id, removal.cutoff);
            let report = c
                .store
                .call_raw(move |s| s.on_removal(origin, cutoff))
                .await?;
            self.applied.insert(origin, cutoff);
            if !report.unrestorable_keys.is_empty() {
                info!(
                    origin = %origin.short(),
                    keys = report.unrestorable_keys.len(),
                    "removal could not restore some keys (diagnostic, over-reports)"
                );
                let _ = c.events.send(NodeEvent::RetractionUnrestorable {
                    origin,
                    keys: report.unrestorable_keys.len(),
                });
            }
        }

        let acc = c.acc.clone();
        c.store.call_raw(move |s| s.retry_pending(&*acc)).await?;

        let snap = Arc::new(snap);
        if c.rebootstrapping.load(Ordering::SeqCst) && snap.removed_by(&c.me).is_none() {
            self.hold(&snap);
            return Ok(());
        }
        self.publish(&snap);

        for id in c.peers.target_ids() {
            if snap.removed_by(&id).is_some() {
                c.peers.close(id, REMOVED);
            }
        }

        if snap.removed_by(&c.me).is_none_or(|by| by == c.me) {
            c.peers.set_targets(targets_of(&snap, c.me));
        }

        if let Some(by) = snap.removed_by(&c.me) {
            let already = matches!(*c.status.borrow(), NodeStatus::Removed { .. });
            if !already {
                warn!(by = %by.short(), "this node was removed from the mesh");
                c.store.refuse_writes_removed();
                c.status.send_replace(NodeStatus::Removed { by });
                let _ = c.events.send(NodeEvent::RemovedSelf { by });
            }
            if by != c.me {
                c.peers.stop();
            } else if !c.signout.begun() {
                let me = c.me;
                let seq = c
                    .store
                    .call_raw(move |s| Ok(s.version_vector()?.get(&me)))
                    .await?;
                c.signout.begin(seq);
            }
        }

        let no_host = snap.effective_hosts().is_empty();
        if no_host && !self.no_host {
            warn!("no effective host remains in the mesh");
            let _ = c.events.send(NodeEvent::NoEffectiveHost);
        }
        self.no_host = no_host;
        Ok(())
    }

    fn hold(&self, snap: &Arc<MembershipSnapshot>) {
        let c = &self.ctx;
        let current = c.peers.target_ids();
        for id in &current {
            if snap.removed_by(id).is_some() {
                c.peers.close(*id, REMOVED);
            }
        }
        let targets = {
            let cur = c.membership.borrow();
            let grows = cur
                .effective_members()
                .iter()
                .all(|id| snap.is_effective(id));
            grows.then(|| {
                let mut t = targets_of(snap, c.me);
                for (id, addr) in &mut t {
                    if addr.is_none() {
                        *addr = cur.addr(id).cloned();
                    }
                }
                for id in current {
                    if !t.iter().any(|(t, _)| *t == id) {
                        t.push((id, cur.addr(&id).cloned()));
                    }
                }
                t
            })
        };
        if let Some(targets) = targets {
            self.publish(snap);
            c.peers.set_targets(targets);
        }
    }

    fn publish(&self, snap: &Arc<MembershipSnapshot>) {
        let c = &self.ctx;
        let changed = **c.membership.borrow() != **snap;
        c.membership.send_replace(snap.clone());
        if changed {
            let _ = c.events.send(NodeEvent::MembersChanged);
        }
    }
}

fn targets_of(snap: &MembershipSnapshot, me: NodeId) -> Vec<(NodeId, Option<NodeAddrBytes>)> {
    snap.effective_members()
        .into_iter()
        .filter(|id| *id != me)
        .map(|id| (id, snap.addr(&id).cloned()))
        .collect()
}

fn is_mesh(ch: &Change) -> bool {
    ch.ns == MESH_NS
}
