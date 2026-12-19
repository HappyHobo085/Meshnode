use std::collections::{HashMap, HashSet};
use std::future::Future;
use std::pin::Pin;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Mutex, MutexGuard, Weak};
use std::time::Duration;

use iroh::endpoint::{Connection, VarInt};
use iroh::protocol::{AcceptError, ProtocolHandler};
use iroh::{Endpoint, EndpointAddr};
use mesh_hlc::WallClock;
use mesh_proto::{MeshId, NodeAddrBytes, NodeId, PeerVersion, VersionVector};
use tokio::sync::{Notify, broadcast, mpsc, watch};
use tokio::task::JoinSet;
use tokio::time::{Instant, timeout, timeout_at};
use tokio_util::sync::CancellationToken;
use tracing::{debug, warn};

use crate::config::{CatchUpHook, Timings};
use crate::db::StoreHandle;
use crate::error::NodeError;
use crate::events::NodeEvent;
use crate::membership::MeshAcceptor;
use crate::node::{NodeStatus, supervise};
use slot::run_slot;

mod slot;
use crate::sync::{PeerMetrics, SessionCmd};
use crate::transport::{Provisional, SHUTDOWN, addr_from_bytes, endpoint_id_of, node_id_of};

pub(crate) const DIAL_TIMEOUT: Duration = Duration::from_secs(30);
const DUPLICATE_GRACE: Duration = Duration::from_secs(2);
const JOIN_TIMEOUT: Duration = Duration::from_secs(3);

type BoxFut<T> = Pin<Box<dyn Future<Output = T> + Send>>;

#[derive(Default)]
pub(crate) struct SignOut {
    seq: AtomicU64,
    proved: Notify,
}

impl SignOut {
    pub fn begin(&self, seq: u64) {
        self.seq.store(seq.max(1), Ordering::SeqCst);
    }

    pub fn begun(&self) -> bool {
        self.seq.load(Ordering::SeqCst) != 0
    }

    pub fn peer_hello(&self, me: &NodeId, vv: &VersionVector) {
        let seq = self.seq.load(Ordering::SeqCst);
        if seq != 0 && vv.get(me) >= seq {
            self.proved.notify_one();
        }
    }

    pub fn peer_refused(&self) {
        if self.begun() {
            self.proved.notify_one();
        }
    }

    pub async fn proved(&self) {
        self.proved.notified().await;
    }
}

pub(crate) type RoundMark = (NodeId, Arc<PeerMetrics>, u64);

const CATCH_UP_LIMIT: Duration = Duration::from_secs(60);

pub(crate) struct CatchUp {
    wall: Arc<dyn WallClock>,
    after_ms: AtomicU64,
    last_ms: AtomicU64,
}

impl CatchUp {
    const OFF: u64 = u64::MAX;
    const MIN_AFTER: Duration = Duration::from_secs(1);

    pub fn new(wall: Arc<dyn WallClock>, after: Option<Duration>) -> CatchUp {
        let now = wall.now_ms();
        let c = CatchUp {
            wall,
            after_ms: AtomicU64::new(Self::OFF),
            last_ms: AtomicU64::new(now),
        };
        c.set(after);
        c
    }

    pub fn set(&self, after: Option<Duration>) {
        let ms = after.map_or(Self::OFF, |d| {
            u64::try_from(d.max(Self::MIN_AFTER).as_millis())
                .unwrap_or(Self::OFF)
                .min(Self::OFF - 1)
        });
        self.after_ms.store(ms, Ordering::Relaxed);
    }

    fn traffic(&self) -> bool {
        let now = self.wall.now_ms();
        let prev = self.last_ms.swap(now, Ordering::Relaxed);
        let after = self.after_ms.load(Ordering::Relaxed);
        after != Self::OFF && now.saturating_sub(prev) >= after
    }
}

#[derive(Clone)]
pub(crate) struct IncomingHook {
    catch_up: Arc<CatchUp>,
    peers: Weak<Shared>,
}

impl IncomingHook {
    pub fn traffic(&self) {
        if self.catch_up.traffic()
            && let Some(sh) = self.peers.upgrade()
        {
            debug!("peer traffic after a long silence; catching up");
            PeerManager(sh).catch_up(None);
        }
    }
}

pub(crate) struct PeerEnv {
    pub store: StoreHandle,
    pub acc: Arc<MeshAcceptor>,
    pub mesh: MeshId,
    pub me: NodeId,
    pub timings: Timings,
    pub discovery: bool,
    pub endpoint: Endpoint,
    pub events: broadcast::Sender<NodeEvent>,
    pub status: Arc<watch::Sender<NodeStatus>>,
    pub signout: Arc<SignOut>,
    pub serve_paused: Arc<AtomicBool>,
    pub stale: mpsc::Sender<NodeId>,
    pub catch_up: Arc<CatchUp>,
    pub on_catch_up: Option<CatchUpHook>,
    pub pulls: Arc<crate::sync::FullPulls>,
    pub sync_alpn: Vec<u8>,
    pub version: Arc<PeerVersion>,
}

#[derive(Clone)]
pub struct PeerManager(Arc<Shared>);

impl std::fmt::Debug for PeerManager {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("PeerManager")
            .field("me", &self.0.env.me.short())
            .finish_non_exhaustive()
    }
}

struct Shared {
    env: PeerEnv,
    cancel: CancellationToken,
    st: Mutex<PmState>,
    provisional: Provisional,
}

#[derive(Default)]
struct PmState {
    slots: HashMap<NodeId, Arc<Slot>>,
    hints: HashMap<NodeId, NodeAddrBytes>,
    blocked: HashSet<NodeId>,
    stopped: bool,
    tasks: JoinSet<()>,
    conns: Vec<Connection>,
}

struct Slot {
    peer: NodeId,
    token: CancellationToken,
    kick: Notify,
    wake: Arc<Notify>,
    metrics: Arc<PeerMetrics>,
    st: Mutex<SlotState>,
}

#[derive(Default)]
struct SlotState {
    addr: Option<NodeAddrBytes>,
    hint: Option<NodeAddrBytes>,
    incoming: Vec<Connection>,
    reset_backoff: bool,
    close: Option<VarInt>,
    live: Option<Connection>,
    cmds: Option<mpsc::Sender<SessionCmd>>,
    #[cfg(any(test, feature = "test-hooks"))]
    peer_close: Option<u64>,
    version: Option<PeerVersion>,
    incompatible: bool,
}

fn dial_target(
    peer: NodeId,
    records: impl IntoIterator<Item = Option<NodeAddrBytes>>,
    resolvable: bool,
) -> Option<EndpointAddr> {
    let id = endpoint_id_of(&peer).ok()?;
    let mut target = EndpointAddr::new(id);
    for bytes in records.into_iter().flatten() {
        match addr_from_bytes(&bytes) {
            Ok(a) if a.id == id => target.addrs.extend(a.addrs),
            Ok(_) => warn!(peer = %peer.short(), "address for another node ignored"),
            Err(e) => debug!(peer = %peer.short(), error = %e, "bad address ignored"),
        }
    }
    (!target.addrs.is_empty() || resolvable).then_some(target)
}

fn lock<T>(m: &Mutex<T>) -> MutexGuard<'_, T> {
    m.lock().unwrap_or_else(|e| e.into_inner())
}

impl PmState {
    fn track(&mut self, conn: Connection) {
        self.conns.retain(|c| c.close_reason().is_none());
        self.conns.push(conn);
    }
}

impl Slot {
    fn lock(&self) -> MutexGuard<'_, SlotState> {
        lock(&self.st)
    }
}

impl PeerManager {
    pub(crate) fn new(env: PeerEnv, cancel: CancellationToken) -> PeerManager {
        PeerManager(Arc::new(Shared {
            env,
            cancel,
            st: Mutex::new(PmState::default()),
            provisional: Provisional::default(),
        }))
    }

    pub(crate) fn provisional(&self) -> Provisional {
        self.0.provisional.clone()
    }

    pub fn add_provisional(&self, ids: &[NodeId]) {
        let mut st = self.lock();
        if st.stopped || !self.0.provisional.add(ids) {
            return;
        }
        for id in ids {
            if *id != self.0.env.me && !st.slots.contains_key(id) {
                self.spawn_slot(&mut st, *id, None);
            }
        }
    }

    pub fn end_provisional(&self) {
        self.0.provisional.end();
    }

    fn lock(&self) -> MutexGuard<'_, PmState> {
        lock(&self.0.st)
    }

    pub fn set_targets(&self, targets: Vec<(NodeId, Option<NodeAddrBytes>)>) {
        let mut st = self.lock();
        if st.stopped {
            return;
        }
        let me = self.0.env.me;
        let want: HashMap<NodeId, Option<NodeAddrBytes>> =
            targets.into_iter().filter(|(id, _)| *id != me).collect();
        let prov = &self.0.provisional;
        st.slots.retain(|id, slot| {
            let keep = want.contains_key(id) || prov.contains(id);
            if !keep {
                slot.token.cancel();
            }
            keep
        });
        for (id, addr) in want {
            match st.slots.get(&id) {
                Some(slot) => {
                    let mut s = slot.lock();
                    if s.addr != addr {
                        s.addr = addr;
                        s.reset_backoff = true;
                        drop(s);
                        slot.kick.notify_one();
                    }
                }
                None => {
                    self.spawn_slot(&mut st, id, addr);
                }
            }
        }
    }

    pub fn add_targets(&self, ids: &[NodeId]) {
        let mut st = self.lock();
        if st.stopped {
            return;
        }
        for id in ids {
            if *id != self.0.env.me && !st.slots.contains_key(id) {
                self.spawn_slot(&mut st, *id, None);
            }
        }
    }

    fn spawn_slot(&self, st: &mut PmState, peer: NodeId, addr: Option<NodeAddrBytes>) -> Arc<Slot> {
        let slot = Arc::new(Slot {
            peer,
            token: self.0.cancel.child_token(),
            kick: Notify::new(),
            wake: Arc::new(Notify::new()),
            metrics: Arc::new(PeerMetrics::default()),
            st: Mutex::new(SlotState {
                addr,
                hint: st.hints.get(&peer).cloned(),
                ..SlotState::default()
            }),
        });
        let (sh, s) = (self.0.clone(), slot.clone());
        let task = supervise(
            "peer",
            slot.token.clone(),
            self.0.env.timings.clone(),
            move || run_slot(sh.clone(), s.clone()),
        );
        while st.tasks.try_join_next().is_some() {}
        st.tasks.spawn(task);
        st.slots.insert(peer, slot.clone());
        slot
    }

    pub fn add_hint(&self, id: NodeId, addr: NodeAddrBytes) {
        let mut st = self.lock();
        st.hints.insert(id, addr.clone());
        if let Some(slot) = st.slots.get(&id) {
            let mut s = slot.lock();
            s.hint = Some(addr);
            s.reset_backoff = true;
            drop(s);
            slot.kick.notify_one();
        }
    }

    pub(crate) async fn connect_within(
        &self,
        id: NodeId,
        alpn: &[u8],
        limit: Duration,
    ) -> Result<Connection, NodeError> {
        let (addr, hint, live) = {
            let st = self.lock();
            if st.stopped || self.0.cancel.is_cancelled() {
                return Err(NodeError::ShuttingDown);
            }
            match st.slots.get(&id) {
                Some(slot) => {
                    let s = slot.lock();
                    (
                        s.addr.clone(),
                        s.hint.clone().or_else(|| st.hints.get(&id).cloned()),
                        s.live.is_some(),
                    )
                }
                None => (None, st.hints.get(&id).cloned(), false),
            }
        };
        let target = dial_target(id, [addr, hint], self.0.env.discovery || live)
            .ok_or_else(|| NodeError::Iroh("no known address for peer".into()))?;
        match timeout(limit, self.0.env.endpoint.connect(target, alpn)).await {
            Ok(Ok(c)) => Ok(c),
            Ok(Err(e)) => Err(NodeError::Iroh(e.to_string())),
            Err(_) => Err(NodeError::Iroh("dial timed out".into())),
        }
    }

    pub fn close(&self, id: NodeId, code: VarInt) {
        if let Some(slot) = self.lock().slots.get(&id) {
            slot.lock().close = Some(code);
            slot.kick.notify_one();
        }
    }

    pub fn start_round_all(&self) {
        for slot in self.lock().slots.values() {
            if let Some(tx) = &slot.lock().cmds {
                let _ = tx.try_send(SessionCmd::StartRound);
            }
        }
    }

    pub(crate) fn round_marks(&self) -> Vec<RoundMark> {
        self.connected_ids()
            .into_iter()
            .filter_map(|id| {
                let m = self.metrics(&id)?;
                let at = m.rounds_completed.load(Ordering::SeqCst);
                Some((id, m, at))
            })
            .collect()
    }

    pub(crate) async fn wait_rounds(
        &self,
        pending: Vec<RoundMark>,
        deadline: Instant,
        rx: broadcast::Receiver<NodeEvent>,
    ) -> (usize, usize) {
        Self::wait_rounds_weak(Arc::downgrade(&self.0), pending, None, deadline, rx).await
    }

    async fn wait_rounds_weak(
        peers: Weak<Shared>,
        mut pending: Vec<RoundMark>,
        mut accepted: Option<(NodeId, Connection)>,
        deadline: Instant,
        mut rx: broadcast::Receiver<NodeEvent>,
    ) -> (usize, usize) {
        let mut rounds = 0;
        let mut stop = false;
        loop {
            let Some(sh) = peers.upgrade() else {
                break;
            };
            let pm = PeerManager(sh);
            let live = pm.connected_ids();
            let cancel = pm.0.cancel.clone();
            if accepted
                .as_ref()
                .is_some_and(|(_, c)| c.close_reason().is_some())
            {
                accepted = None;
            }
            pending.retain(|(id, m, at)| {
                if m.rounds_completed.load(Ordering::SeqCst) > *at {
                    rounds += 1;
                    false
                } else {
                    live.contains(id)
                        || accepted.as_ref().is_some_and(|(a, _)| {
                            a == id && pm.metrics(id).is_some_and(|x| Arc::ptr_eq(&x, m))
                        })
                }
            });
            drop(pm);
            if pending.is_empty() || stop {
                break;
            }
            let conn = accepted.as_ref().map(|(_, c)| c.clone());
            stop = tokio::select! {
                _ = cancel.cancelled() => true,
                () = async {
                    match &conn {
                        Some(c) => drop(c.closed().await),
                        None => std::future::pending().await,
                    }
                } => false,
                r = timeout_at(deadline, rx.recv()) => match r {
                    Ok(Ok(_) | Err(broadcast::error::RecvError::Lagged(_))) => false,
                    Ok(Err(broadcast::error::RecvError::Closed)) | Err(_) => true,
                },
            };
        }
        (rounds, pending.len())
    }

    fn catch_up(&self, accepted: Option<(NodeId, Connection)>) {
        let Some(hook) = self.0.env.on_catch_up.clone() else {
            self.start_round_all();
            return;
        };
        let rx = self.0.env.events.subscribe();
        let mut pending = self.round_marks();
        if let Some((peer, _)) = &accepted
            && !pending.iter().any(|(id, _, _)| id == peer)
            && let Some(m) = self.metrics(peer)
        {
            let at = m.rounds_completed.load(Ordering::SeqCst);
            pending.push((*peer, m, at));
        }
        let guard = hook();
        self.start_round_all();
        let peers = Arc::downgrade(&self.0);
        let deadline = Instant::now() + CATCH_UP_LIMIT;
        self.lock().tasks.spawn(async move {
            let _guard = guard;
            Self::wait_rounds_weak(peers, pending, accepted, deadline, rx).await;
        });
    }

    pub fn set_catch_up(&self, after: Option<Duration>) {
        self.0.env.catch_up.set(after);
    }

    fn incoming_hook(sh: &Arc<Shared>) -> IncomingHook {
        IncomingHook {
            catch_up: sh.env.catch_up.clone(),
            peers: Arc::downgrade(sh),
        }
    }

    pub fn connected_ids(&self) -> Vec<NodeId> {
        self.lock()
            .slots
            .iter()
            .filter(|(_, slot)| slot.lock().live.is_some())
            .map(|(id, _)| *id)
            .collect()
    }

    pub fn reset_backoff_all(&self) {
        for slot in self.lock().slots.values() {
            slot.lock().reset_backoff = true;
            slot.kick.notify_one();
        }
    }

    pub fn wake_all(&self) {
        for slot in self.lock().slots.values() {
            slot.wake.notify_one();
        }
    }

    pub fn metrics(&self, id: &NodeId) -> Option<Arc<PeerMetrics>> {
        self.lock().slots.get(id).map(|s| s.metrics.clone())
    }

    pub fn target_ids(&self) -> Vec<NodeId> {
        self.lock().slots.keys().copied().collect()
    }

    pub fn link(&self, id: &NodeId) -> Option<Option<u64>> {
        let st = self.lock();
        let slot = st.slots.get(id)?;
        let s = slot.lock();
        let conn = s.live.as_ref()?;
        let rtt = conn
            .paths()
            .iter()
            .find(|p| p.is_selected())
            .map(|p| u64::try_from(p.rtt().as_millis()).unwrap_or(u64::MAX));
        if let Some(ms) = rtt {
            slot.metrics.rtt_ms.store(ms, Ordering::SeqCst);
        }
        Some(rtt)
    }

    pub fn version(&self, id: &NodeId) -> (Option<PeerVersion>, bool) {
        let st = self.lock();
        match st.slots.get(id) {
            Some(slot) => {
                let s = slot.lock();
                (s.version.clone(), s.incompatible)
            }
            None => (None, false),
        }
    }

    pub(crate) fn accept(&self, conn: Connection) {
        let peer = node_id_of(conn.remote_id());
        let mut st = self.lock();
        let refuse = st.stopped || self.0.cancel.is_cancelled();
        if refuse || st.blocked.contains(&peer) || peer == self.0.env.me {
            conn.close(SHUTDOWN, b"not accepting");
            return;
        }
        let slot = match st.slots.get(&peer) {
            Some(s) => s.clone(),
            None => self.spawn_slot(&mut st, peer, None),
        };
        st.track(conn.clone());
        slot.lock().incoming.push(conn.clone());
        slot.kick.notify_one();
        drop(st);
        if self.0.env.catch_up.traffic() {
            debug!("incoming connection after a long silence; catching up");
            self.catch_up(Some((peer, conn)));
        }
    }

    pub fn stop(&self) {
        let mut st = self.lock();
        st.stopped = true;
        for (_, slot) in st.slots.drain() {
            slot.token.cancel();
        }
    }

    pub(crate) async fn join(&self) {
        let mut tasks = std::mem::take(&mut self.lock().tasks);
        let all = async { while tasks.join_next().await.is_some() {} };
        if timeout(JOIN_TIMEOUT, all).await.is_err() {
            warn!("peer tasks did not stop in time; aborting them");
            tasks.abort_all();
            while tasks.join_next().await.is_some() {}
        }
        for c in self.lock().conns.drain(..) {
            c.close(SHUTDOWN, b"shutdown");
        }
    }

    #[cfg(any(test, feature = "test-hooks"))]
    pub fn partition(&self, ids: &[NodeId]) {
        let mut st = self.lock();
        st.blocked.extend(ids.iter().copied());
        for id in ids {
            if let Some(slot) = st.slots.get(id) {
                slot.kick.notify_one();
            }
        }
    }

    #[cfg(any(test, feature = "test-hooks"))]
    pub fn heal(&self) {
        self.lock().blocked.clear();
        self.reset_backoff_all();
    }

    #[cfg(any(test, feature = "test-hooks"))]
    pub fn send_raw(&self, id: &NodeId, bytes: Vec<u8>) -> bool {
        let st = self.lock();
        let Some(slot) = st.slots.get(id) else {
            return false;
        };
        let s = slot.lock();
        s.cmds
            .as_ref()
            .is_some_and(|tx| tx.try_send(SessionCmd::RawFrame(bytes)).is_ok())
    }

    #[cfg(any(test, feature = "test-hooks"))]
    pub fn peer_close_code(&self, id: &NodeId) -> Option<u64> {
        self.lock().slots.get(id).and_then(|s| s.lock().peer_close)
    }

    #[cfg(any(test, feature = "test-hooks"))]
    pub fn connection_count(&self) -> usize {
        let mut st = self.lock();
        st.conns.retain(|c| c.close_reason().is_none());
        st.conns.len()
    }
}

#[derive(Debug, Clone)]
pub(crate) struct SyncHandler(pub PeerManager);

impl ProtocolHandler for SyncHandler {
    async fn accept(&self, conn: Connection) -> Result<(), AcceptError> {
        self.0.accept(conn);
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use mesh_hlc::ManualClock;

    const T0: u64 = 1_700_000_000_000;

    #[test]
    fn catch_up_fires_once_per_silence() {
        let clock = ManualClock::new(T0);
        let c = CatchUp::new(Arc::new(clock.clone()), Some(Duration::from_secs(60)));
        assert!(!c.traffic(), "no silence yet");
        clock.advance(59_999);
        assert!(!c.traffic(), "silence too short");
        clock.advance(60_000);
        assert!(c.traffic());
        assert!(!c.traffic());
        clock.advance(10);
        assert!(!c.traffic());
    }

    #[test]
    fn catch_up_ignores_a_wall_clock_stepping_back() {
        let clock = ManualClock::new(T0);
        let c = CatchUp::new(Arc::new(clock.clone()), Some(Duration::from_secs(60)));
        clock.set(T0 - 3_600_000);
        assert!(!c.traffic(), "a backwards step is no silence");
        clock.set(0);
        assert!(!c.traffic());
        clock.advance(60_000);
        assert!(c.traffic());
    }

    #[test]
    fn catch_up_off_and_clamped() {
        let clock = ManualClock::new(T0);
        let c = CatchUp::new(Arc::new(clock.clone()), None);
        clock.advance(3_600_000);
        assert!(!c.traffic(), "off");
        c.set(Some(Duration::ZERO));
        clock.advance(999);
        assert!(!c.traffic());
        clock.advance(1_000);
        assert!(c.traffic());
        c.set(None);
        clock.advance(3_600_000);
        assert!(!c.traffic());
    }
}
