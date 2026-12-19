use std::sync::Arc;
use std::sync::atomic::Ordering;
use std::time::Duration;

use mesh_proto::{NodeId, Payload, Role, Scope};
use mesh_store::SyncItem;
use tokio::sync::{Mutex, broadcast, mpsc};
use tokio::time::{MissedTickBehavior, sleep};
use tracing::{debug, error, info, warn};

use crate::error::NodeError;
use crate::events::NodeEvent;
use crate::local::{
    RebootstrapFile, append_expired_edits, read_rebootstrap, remove_rebootstrap, write_own_role,
    write_rebootstrap,
};
use crate::membership::{MEMBERS, MESH_NS, member_bytes};
use crate::node::{Inner, NodeStatus, publish_addr};

const CHECK_EVERY: Duration = Duration::from_secs(1);

pub(crate) async fn driver(
    inner: Arc<Inner>,
    stale: Arc<Mutex<mpsc::Receiver<NodeId>>>,
    due: bool,
) {
    let mut stale = stale.lock().await;
    let mut members = inner.membership.subscribe();
    let cancel = inner.cancel.clone();
    let mut due = due;
    let mut fresh_peer = false;
    loop {
        if due {
            match run_rebootstrap(&inner, fresh_peer).await {
                Ok(()) => (due, fresh_peer) = (false, false),
                Err(e) => {
                    error!(error = %e, "re-bootstrap failed; retrying");
                    due = true;
                    tokio::select! {
                        _ = cancel.cancelled() => return,
                        _ = sleep(inner.cfg.timings.backoff_max) => continue,
                    }
                }
            }
        }
        tokio::select! {
            _ = cancel.cancelled() => return,
            r = stale.recv() => match r {
                Some(peer) => {
                    debug!(peer = %peer.short(), "a session found the store stale");
                    (due, fresh_peer) = (true, true);
                }
                None => return,
            },
            r = members.changed() => {
                if r.is_err() {
                    return;
                }
                if upgrade_due(&inner) {
                    debug!("role upgrade due; starting rounds to meet a Fresh Full peer");
                    inner.peers.start_round_all();
                }
            }
        }
    }
}

fn upgrade_due(inner: &Inner) -> bool {
    let host = {
        let snap = inner.membership.borrow();
        snap.is_effective(&inner.me) && snap.role(&inner.me) == Some(Role::Host)
    };
    host && inner.store.raw().scope() != Scope::Full
}

pub(crate) async fn run_rebootstrap(inner: &Inner, fresh_peer: bool) -> Result<(), NodeError> {
    let _one_at_a_time = inner.rebootstrap.lock().await;
    let dir = inner.cfg.data_dir.clone();
    if matches!(*inner.status.borrow(), NodeStatus::Removed { .. }) {
        return Ok(());
    }
    let d = dir.clone();
    let pending = blocking(move || read_rebootstrap(&d)).await?;
    let file = match pending {
        Some(file) => {
            warn!(s = file.s, "resuming an interrupted re-bootstrap");
            pause(inner).await;
            file
        }
        None => {
            let upgrade = fresh_peer && upgrade_due(inner);
            if !upgrade && (!fresh_peer || !inner.store.call_raw(|s| s.is_stale()).await?) {
                resume_serving(inner);
                return Ok(());
            }
            pause(inner).await;
            if upgrade {
                warn!("this client is a host now; re-bootstrapping as a full replica");
            } else {
                warn!("store is stale (no full sync for 80 days); re-bootstrapping");
            }
            let _ = inner.events.send(NodeEvent::RebootstrapStarting);
            let (s, last_seq, export) = inner
                .store
                .call_raw(|st| {
                    let s = st.synced_self_seq()?.unwrap_or(0);
                    let last_seq = st.next_seq()?.saturating_sub(1);
                    Ok((s, last_seq, st.export_unsynced_local_ops()?))
                })
                .await?;
            let peers = {
                let snap = inner.membership.borrow();
                snap.effective_members()
                    .into_iter()
                    .filter(|id| *id != inner.me)
                    .filter_map(|id| snap.addr(&id).map(|a| (id, a.clone())))
                    .collect()
            };
            let file = RebootstrapFile {
                s,
                last_seq,
                items: export.items,
                expired: export.expired,
                peers,
                full: upgrade,
            };
            let (d, f) = (dir.clone(), file.clone());
            blocking(move || write_rebootstrap(&d, &f)).await?;
            file
        }
    };

    let s = file.s;
    inner.status.send_if_modified(|st| {
        let running = matches!(st, NodeStatus::Running);
        if running {
            *st = NodeStatus::Rebootstrapping {
                waiting_for_self_seq: s,
            };
        }
        running
    });
    #[cfg(any(test, feature = "test-hooks"))]
    {
        let mut hold = inner.hold_before_reset.subscribe();
        tokio::select! {
            _ = inner.cancel.cancelled() => return Ok(()),
            _ = hold.wait_for(|on| !*on) => {}
        }
    }
    let (pulls, full) = (inner.pulls.clone(), file.full);
    let (next, epoch) = inner
        .store
        .call_raw(move |st| {
            let _decide = pulls.decide();
            st.reset_to_empty()?;
            pulls.set_rebuild_full(full);
            let epoch = pulls.begin_epoch();
            Ok((st.next_seq()?, epoch))
        })
        .await?;
    inner.peers.start_round_all();
    inner.peers.wake_all();
    if next.saturating_sub(1) != file.last_seq {
        error!(
            last_seq = file.last_seq,
            next_seq = next,
            "an own op was written between the re-bootstrap export and the reset; stopping"
        );
        return Err(NodeError::Io(std::io::Error::other(
            "own op written between the re-bootstrap export and the reset",
        )));
    }
    info!(waiting_for_self_seq = s, "store reset; catching up");
    #[cfg(any(test, feature = "test-hooks"))]
    if inner.crash_after_reset.swap(false, Ordering::SeqCst) {
        warn!("test hook: crashing right after the reset");
        inner.cancel.cancel();
        return Ok(());
    }

    let items = Arc::new(file.items);
    loop {
        match wait_for_self_seq(inner, s, epoch).await? {
            Wait::Reached => {}
            Wait::Stopped => return Ok(()),
            Wait::Removed => {
                warn!("this node was removed during its re-bootstrap; abandoning it");
                blocking(move || remove_rebootstrap(&dir)).await?;
                inner.pulls.end_rebuild();
                inner.store.refuse_writes_rebootstrapping(false);
                inner.serve_paused.store(false, Ordering::SeqCst);
                return Ok(());
            }
        }
        if reapply(inner, items.clone(), file.last_seq).await? {
            break;
        }
        warn!("some re-applied own ops were held back; retrying");
        tokio::select! {
            _ = inner.cancel.cancelled() => return Ok(()),
            _ = sleep(CHECK_EVERY) => {}
        }
        let acc = inner.acc.clone();
        inner
            .store
            .call_raw(move |st| st.retry_pending(&*acc))
            .await?;
    }

    if !file.expired.is_empty() {
        let keys: Vec<(String, String)> = file
            .expired
            .iter()
            .filter_map(|op| match &op.body.payload {
                Payload::Set { ns, key, .. } => Some((ns.clone(), key.clone())),
                Payload::SetAdd { .. } => None,
            })
            .collect();
        let (d, ops) = (dir.clone(), file.expired);
        let count = ops.len();
        blocking(move || append_expired_edits(&d, &ops)).await?;
        warn!(count, "own offline edits were too old to re-apply");
        let _ = inner
            .events
            .send(NodeEvent::ExpiredOfflineEdits { count, keys });
    }

    inner
        .store
        .call_raw(|st| st.refresh_full_sync_time())
        .await?;
    if file.full {
        inner.store.raw().set_scope(Scope::Full);
        let d = dir.clone();
        blocking(move || write_own_role(&d, Role::Host)).await?;
        inner.pulls.set_rebuild_full(false);
        info!("role upgrade done: this node is a full replica now");
    }
    blocking(move || remove_rebootstrap(&dir)).await?;
    inner.pulls.end_rebuild();
    inner.store.refuse_writes_rebootstrapping(false);
    inner.status.send_if_modified(|st| {
        let was = matches!(st, NodeStatus::Rebootstrapping { .. });
        if was {
            *st = NodeStatus::Running;
        }
        was
    });
    resume_serving(inner);
    inner.force_lagged.notify_one();
    if let Err(e) = publish_addr(&inner.store, inner.me, &inner.endpoint.addr()).await {
        warn!(error = %e, "could not publish own address");
    }
    info!("re-bootstrap done");
    let _ = inner.events.send(NodeEvent::RebootstrapDone);
    Ok(())
}

async fn reapply(
    inner: &Inner,
    items: Arc<Vec<SyncItem>>,
    last_seq: u64,
) -> Result<bool, NodeError> {
    let (acc, me) = (inner.acc.clone(), inner.me);
    inner
        .store
        .call_raw(move |st| {
            let mut ops = Vec::new();
            let mut highest = 0;
            let covered = |st: &crate::db::CoreStore, ops: &mut Vec<_>, highest: u64| {
                st.apply_batch(std::mem::take(ops), &*acc)?;
                Ok::<_, mesh_store::StoreError>(st.version_vector()?.get(&me) >= highest)
            };
            for item in items.iter() {
                match item {
                    SyncItem::Op(op) => {
                        highest = highest.max(op.body.seq);
                        ops.push(op.clone());
                    }
                    SyncItem::Covered { origin, upto } => {
                        if !covered(st, &mut ops, highest)? {
                            return Ok(false);
                        }
                        st.apply_covered(*origin, *upto, *upto, &*acc)?;
                    }
                }
            }
            if !covered(st, &mut ops, highest)? {
                return Ok(false);
            }
            if last_seq > 0 {
                st.apply_covered(me, last_seq, last_seq, &*acc)?;
            }
            Ok(true)
        })
        .await
}

async fn pause(inner: &Inner) {
    inner.serve_paused.store(true, Ordering::SeqCst);
    inner.store.refuse_writes_rebootstrapping(true);
    inner.store.drain_writes().await;
}

enum Wait {
    Reached,
    Stopped,
    Removed,
}

fn resume_serving(inner: &Inner) {
    if inner.serve_paused.swap(false, Ordering::SeqCst) {
        inner.peers.wake_all();
    }
}

async fn wait_for_self_seq(inner: &Inner, s: u64, epoch: u64) -> Result<Wait, NodeError> {
    let (me, founder) = (inner.me, inner.genesis.founder);
    let mut events = inner.events.subscribe();
    let mut status = inner.status.subscribe();
    let mut poll = tokio::time::interval(CHECK_EVERY);
    poll.set_missed_tick_behavior(MissedTickBehavior::Delay);
    loop {
        let (have, member) = inner
            .store
            .call_raw(move |st| {
                let member = me == founder
                    || [Role::Host, Role::Client]
                        .into_iter()
                        .try_fold(false, |found, role| {
                            Ok::<_, mesh_store::StoreError>(
                                found
                                    || st.set_contains(
                                        MESH_NS,
                                        MEMBERS,
                                        &member_bytes(&me, role),
                                    )?,
                            )
                        })?;
                Ok((st.version_vector()?.get(&me), member))
            })
            .await?;
        if matches!(*status.borrow_and_update(), NodeStatus::Removed { .. }) {
            return Ok(Wait::Removed);
        }
        let pulled = inner.pulls.reached(epoch);
        if have >= s && member && pulled {
            return Ok(Wait::Reached);
        }
        debug!(
            have,
            s, member, pulled, "waiting for own synced ops, members record and a Full pull"
        );
        loop {
            tokio::select! {
                _ = inner.cancel.cancelled() => return Ok(Wait::Stopped),
                _ = poll.tick() => break,
                r = status.changed() => match r {
                    Ok(()) => break,
                    Err(_) => return Ok(Wait::Stopped),
                },
                ev = events.recv() => match ev {
                    Ok(NodeEvent::RoundComplete(_)) | Err(broadcast::error::RecvError::Lagged(_)) => break,
                    Ok(_) => {}
                    Err(broadcast::error::RecvError::Closed) => return Ok(Wait::Stopped),
                },
            }
        }
    }
}

async fn blocking<T: Send + 'static>(
    f: impl FnOnce() -> Result<T, NodeError> + Send + 'static,
) -> Result<T, NodeError> {
    tokio::task::spawn_blocking(f)
        .await
        .map_err(|e| NodeError::Io(std::io::Error::other(e)))?
}
