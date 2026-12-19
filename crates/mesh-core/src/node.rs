use std::future::Future;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Mutex, MutexGuard};
use std::time::Duration;

use ed25519_dalek::SigningKey;
use iroh::protocol::Router;
use iroh::{Endpoint, EndpointAddr, Watcher};
use mesh_proto::{
    InviteTicket, MemberInfo, MeshGenesis, MeshId, NodeAddrBytes, NodeId, PeerVersion,
    RemovalRecord, Role, Scope,
};
use mesh_store::StoreError;
use tokio::sync::{Notify, broadcast, mpsc, watch};
use tokio::task::JoinSet;
use tokio::time::{Instant, sleep, timeout};
use tokio_util::sync::CancellationToken;
use tracing::{debug, error, warn};

use crate::blobs::{Blobs, PeerSource};
use crate::config::{DynClock, NodeConfig, Timings};
use crate::db::{CoreStore, StoreHandle};
use crate::error::NodeError;
use crate::events::NodeEvent;
use crate::join::{JoinHandler, JoinInner};
use crate::local::{
    Invites, load_or_create_key, read_genesis, read_own_role, read_rebootstrap, remove_rebootstrap,
    write_genesis, write_own_role,
};
use crate::membership::{
    MEMBERS, MESH_NS, MembershipSnapshot, MeshAcceptor, REMOVED, addr_key, encode_addr,
    encode_info, encode_removal, info_key, member_bytes, scope_of_role,
};
use crate::peers::{CatchUp, PeerEnv, PeerManager, SignOut, SyncHandler};
use crate::reactor::{Reactor, ReactorCtx};
use crate::transport::{
    ALPN_JOIN, ALPN_SYNC, ALPN_VERSION, Extra, ExtraConns, Gate, addr_to_bytes, build_endpoint,
};
use crate::version::{VersionHandler, local_version, sync_alpn};

const STORE_FILE: &str = "store.redb";
const EVENT_CAPACITY: usize = 1024;
const STOP_TIMEOUT: Duration = Duration::from_secs(3);
const RELEASE_TIMEOUT: Duration = Duration::from_secs(5);

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum NodeStatus {
    Running,
    Rebootstrapping { waiting_for_self_seq: u64 },
    Removed { by: NodeId },
    RefusedAsRemoved { by: Vec<NodeId> },
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct MemberStatus {
    pub id: NodeId,
    pub role: Role,
    pub info: Option<MemberInfo>,
    pub effective: bool,
    pub online: bool,
    pub rtt_ms: Option<u64>,
    pub last_seen_ms: Option<u64>,
    pub lag: u64,
    pub version: Option<PeerVersion>,
    pub incompatible: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct WakeOutcome {
    pub peers: usize,
    pub rounds_completed: usize,
    pub timed_out: bool,
}

const INFO_VISIBLE_TIMEOUT: Duration = Duration::from_secs(5);

pub struct Node {
    inner: Arc<Inner>,
}

pub(crate) struct Inner {
    pub(crate) cfg: NodeConfig,
    version: Arc<PeerVersion>,
    pub(crate) genesis: MeshGenesis,
    pub(crate) me: NodeId,
    pub(crate) endpoint: Endpoint,
    router: Router,
    extra_conns: Arc<ExtraConns>,
    blobs: Blobs,
    pub(crate) store: StoreHandle,
    pub(crate) acc: Arc<MeshAcceptor>,
    pub(crate) invites: Arc<Mutex<Invites>>,
    join: Arc<JoinInner>,
    first_sync: Arc<watch::Sender<bool>>,
    pub(crate) membership: Arc<watch::Sender<Arc<MembershipSnapshot>>>,
    pub(crate) peers: PeerManager,
    pub(crate) events: broadcast::Sender<NodeEvent>,
    pub(crate) status: Arc<watch::Sender<NodeStatus>>,
    pub(crate) serve_paused: Arc<AtomicBool>,
    pub(crate) rebootstrap: tokio::sync::Mutex<()>,
    pub(crate) pulls: Arc<crate::sync::FullPulls>,
    #[cfg_attr(not(any(test, feature = "test-hooks")), allow(dead_code))]
    pub(crate) crash_after_reset: AtomicBool,
    #[cfg_attr(not(any(test, feature = "test-hooks")), allow(dead_code))]
    pub(crate) hold_before_reset: watch::Sender<bool>,
    tasks: Mutex<JoinSet<()>>,
    pub(crate) cancel: CancellationToken,
    pub(crate) force_lagged: Arc<Notify>,
    #[cfg_attr(not(any(test, feature = "test-hooks")), allow(dead_code))]
    lose_events: Arc<AtomicBool>,
    #[cfg_attr(not(any(test, feature = "test-hooks")), allow(dead_code))]
    network_changes: AtomicU64,
}

impl Inner {
    fn members(&self) -> Vec<MemberStatus> {
        let snap = self.membership.borrow().clone();
        snap.members()
            .map(|(id, m)| {
                let mut s = MemberStatus {
                    id: *id,
                    role: m.role,
                    info: m.info.clone(),
                    effective: snap.is_effective(id),
                    online: *id == self.me,
                    rtt_ms: None,
                    last_seen_ms: None,
                    lag: 0,
                    version: None,
                    incompatible: false,
                };
                if *id == self.me {
                    s.version = Some((*self.version).clone());
                } else {
                    (s.version, s.incompatible) = self.peers.version(id);
                    if let Some(rtt) = self.peers.link(id) {
                        s.online = true;
                        s.rtt_ms = rtt;
                    }
                    if let Some(mx) = self.peers.metrics(id) {
                        let seen = mx.last_seen_ms.load(Ordering::SeqCst);
                        s.last_seen_ms = (seen != 0).then_some(seen);
                        s.lag = mx.lag.load(Ordering::SeqCst);
                    }
                }
                s
            })
            .collect()
    }

    fn status(&self) -> NodeStatus {
        self.status.borrow().clone()
    }
}

#[derive(Clone)]
pub struct NodeHandle {
    inner: Arc<Inner>,
}

impl NodeHandle {
    pub fn node_id(&self) -> NodeId {
        self.inner.me
    }

    pub fn mesh(&self) -> MeshId {
        self.inner.genesis.mesh_id()
    }

    pub fn store(&self) -> &StoreHandle {
        &self.inner.store
    }

    pub fn blobs(&self) -> &Blobs {
        &self.inner.blobs
    }

    pub fn scope(&self) -> Scope {
        self.inner.store.raw().scope()
    }

    pub fn members(&self) -> Vec<MemberStatus> {
        self.inner.members()
    }

    pub fn status(&self) -> NodeStatus {
        self.inner.status()
    }

    pub fn data_dir(&self) -> &std::path::Path {
        &self.inner.cfg.data_dir
    }

    pub async fn connect(
        &self,
        peer: NodeId,
        alpn: &[u8],
    ) -> Result<iroh::endpoint::Connection, NodeError> {
        self.connect_within(peer, alpn, crate::peers::DIAL_TIMEOUT)
            .await
    }

    pub async fn connect_within(
        &self,
        peer: NodeId,
        alpn: &[u8],
        limit: Duration,
    ) -> Result<iroh::endpoint::Connection, NodeError> {
        if peer == self.inner.me {
            return Err(NodeError::ConnectToSelf);
        }
        let snap = self.inner.membership.borrow().clone();
        if !snap.is_effective(&peer) {
            return Err(NodeError::NotEffective);
        }
        let conn = self.inner.peers.connect_within(peer, alpn, limit).await?;
        self.inner.extra_conns.track(conn.clone());
        Ok(conn)
    }

    pub fn now_ms(&self) -> u64 {
        self.inner.cfg.wall.now_ms()
    }

    pub fn subscribe(&self) -> broadcast::Receiver<NodeEvent> {
        self.inner.events.subscribe()
    }

    pub fn cancelled(&self) -> impl Future<Output = ()> + Send + 'static {
        self.inner.cancel.clone().cancelled_owned()
    }
}

pub(crate) fn lock<T>(m: &Mutex<T>) -> MutexGuard<'_, T> {
    m.lock().unwrap_or_else(|e| e.into_inner())
}

pub(crate) fn join_err(e: tokio::task::JoinError) -> NodeError {
    NodeError::Io(std::io::Error::other(e))
}

pub(crate) fn own_info(cfg: &NodeConfig) -> MemberInfo {
    MemberInfo {
        name: cfg.name.clone(),
        platform: cfg.platform.clone(),
        tags: cfg.tags.clone(),
    }
}

struct AbortOnDrop<T>(tokio::task::JoinHandle<T>);

impl<T> Drop for AbortOnDrop<T> {
    fn drop(&mut self) {
        self.0.abort();
    }
}

fn check_extra_protocols(cfg: &NodeConfig) -> Result<(), NodeError> {
    let sync = sync_alpn(cfg);
    let mut seen: Vec<&[u8]> = vec![&sync, ALPN_SYNC, ALPN_JOIN, ALPN_VERSION, iroh_blobs::ALPN];
    for (alpn, _) in &cfg.extra_protocols {
        if seen.contains(&alpn.as_slice()) {
            return Err(NodeError::ProtocolConflict(format!(
                "ALPN {:?} is already taken",
                String::from_utf8_lossy(alpn)
            )));
        }
        seen.push(alpn);
    }
    Ok(())
}

pub(crate) async fn supervise<F, Fut>(
    name: &'static str,
    cancel: CancellationToken,
    timings: Timings,
    mut make: F,
) where
    F: FnMut() -> Fut + Send + 'static,
    Fut: Future<Output = ()> + Send + 'static,
{
    let mut delay = timings.backoff_min;
    loop {
        let mut task = AbortOnDrop(tokio::spawn(make()));
        match (&mut task.0).await {
            Ok(()) => return,
            Err(e) if e.is_panic() => {
                error!(task = name, "task panicked; restarting");
                tokio::select! {
                    _ = cancel.cancelled() => return,
                    _ = sleep(delay) => {}
                }
                delay = (delay * 2).min(timings.backoff_max);
            }
            Err(_) => return,
        }
    }
}

pub(crate) async fn publish_addr(
    store: &StoreHandle,
    me: NodeId,
    addr: &EndpointAddr,
) -> Result<(), NodeError> {
    if addr.addrs.is_empty() {
        return Ok(());
    }
    let value = encode_addr(&addr_to_bytes(addr));
    let key = addr_key(&me);
    if store.get(MESH_NS, &key).await?.as_deref() != Some(value.as_slice()) {
        debug!(addr = ?addr, "publishing own address");
        store.set(MESH_NS, &key, value).await?;
    }
    Ok(())
}

async fn publish_addrs(
    endpoint: Endpoint,
    store: StoreHandle,
    me: NodeId,
    cancel: CancellationToken,
) {
    let mut w = endpoint.watch_addr();
    loop {
        if let Err(e) = publish_addr(&store, me, &w.get()).await {
            warn!(error = %e, "could not publish own address");
        }
        tokio::select! {
            _ = cancel.cancelled() => return,
            r = w.updated() => if r.is_err() { return },
        }
    }
}

async fn first_sync(
    mut rx: broadcast::Receiver<NodeEvent>,
    events: broadcast::Sender<NodeEvent>,
    done: Arc<AtomicBool>,
    sticky: Arc<watch::Sender<bool>>,
    peers: PeerManager,
    rescan: Arc<Notify>,
    cancel: CancellationToken,
) {
    loop {
        let r = tokio::select! {
            _ = cancel.cancelled() => return,
            r = rx.recv() => r,
        };
        match r {
            Ok(NodeEvent::RoundComplete(_)) => {
                peers.end_provisional();
                rescan.notify_one();
                sticky.send_replace(true);
                if !done.swap(true, Ordering::SeqCst) {
                    let _ = events.send(NodeEvent::FirstSyncComplete);
                }
                return;
            }
            Ok(_) | Err(broadcast::error::RecvError::Lagged(_)) => {}
            Err(broadcast::error::RecvError::Closed) => return,
        }
    }
}

pub(crate) fn own_scope(listed: Option<Role>, joined_as: Option<Role>) -> Scope {
    if listed == Some(Role::Client) || joined_as == Some(Role::Client) {
        scope_of_role(Role::Client)
    } else {
        scope_of_role(Role::Host)
    }
}

pub(crate) async fn start(
    cfg: NodeConfig,
    key: SigningKey,
    genesis: MeshGenesis,
    hints: Vec<(NodeId, NodeAddrBytes)>,
) -> Result<Node, NodeError> {
    let me = NodeId(key.verifying_key().to_bytes());
    let mesh = genesis.mesh_id();
    let path = cfg.data_dir.join(STORE_FILE);
    let (k, wall) = (key.clone(), DynClock(cfg.wall.clone()));
    let dir = cfg.data_dir.clone();
    let joined_as = tokio::task::spawn_blocking(move || read_own_role(&dir))
        .await
        .map_err(join_err)??;
    let g = genesis.clone();
    let (store, snap) = tokio::task::spawn_blocking(move || {
        let store = CoreStore::open(&path, mesh, k, wall)?;
        let snap = MembershipSnapshot::load(&store, &g)?;
        store.set_scope(own_scope(snap.role(&me), joined_as));
        Ok((store, snap))
    })
    .await
    .map_err(join_err)?
    .map_err(|e| match e {
        StoreError::WrongMesh => NodeError::WrongMesh,
        e @ StoreError::IncompatibleSchema { .. } => NodeError::Incompatible {
            file: "store".into(),
            detail: e.to_string(),
        },
        e => NodeError::Store(e),
    })?;
    debug!(scope = ?store.scope(), "store opened");
    let store = StoreHandle::new(Arc::new(store));
    let dir = cfg.data_dir.clone();
    let invites = tokio::task::spawn_blocking(move || Invites::load(&dir))
        .await
        .map_err(join_err)??;
    let invites = Arc::new(Mutex::new(invites));
    let acc = Arc::new(MeshAcceptor::new(genesis.clone()));
    let removed_self = snap.removed_by(&me).is_some();
    let dir = cfg.data_dir.clone();
    let pending = tokio::task::spawn_blocking(move || read_rebootstrap(&dir))
        .await
        .map_err(join_err)??;
    if removed_self && pending.is_some() {
        warn!("this node was removed; dropping its interrupted re-bootstrap");
        remove_rebootstrap(&cfg.data_dir)?;
    }
    let rebootstrap_due = !removed_self && pending.is_some();
    let resume_peers: Vec<(NodeId, NodeAddrBytes)> = pending
        .filter(|_| rebootstrap_due)
        .map(|f| f.peers)
        .unwrap_or_default();
    store.refuse_writes_rebootstrapping(rebootstrap_due);
    let (membership, membership_rx) = watch::channel(Arc::new(snap));
    let membership = Arc::new(membership);
    let status = Arc::new(watch::channel(NodeStatus::Running).0);
    let (events, _) = broadcast::channel(EVENT_CAPACITY);
    let cancel = CancellationToken::new();
    let serve_paused = Arc::new(AtomicBool::new(rebootstrap_due));
    let force_lagged = Arc::new(Notify::new());
    let lose_events = Arc::new(AtomicBool::new(false));
    let signout = Arc::new(SignOut::default());
    let (stale_tx, stale_rx) = mpsc::channel(16);
    let pulls = Arc::new(crate::sync::FullPulls::default());

    if let Some(ms) = store.call_raw(|s| Ok(s.clock_floor_ahead_ms())).await? {
        warn!(ms, "HLC floor is ahead of the wall clock");
        let _ = events.send(NodeEvent::ClockFloorAhead { ms });
    }

    check_extra_protocols(&cfg)?;
    let version = Arc::new(local_version(&cfg));
    let endpoint = build_endpoint(&cfg, &key).await?;
    let peers = PeerManager::new(
        PeerEnv {
            store: store.clone(),
            acc: acc.clone(),
            mesh,
            me,
            timings: cfg.timings.clone(),
            discovery: cfg.discovery,
            endpoint: endpoint.clone(),
            events: events.clone(),
            status: status.clone(),
            signout: signout.clone(),
            serve_paused: serve_paused.clone(),
            stale: stale_tx,
            catch_up: Arc::new(CatchUp::new(
                cfg.wall.clone(),
                cfg.catch_up_on_incoming_after,
            )),
            on_catch_up: cfg.on_catch_up.clone(),
            pulls: pulls.clone(),
            sync_alpn: sync_alpn(&cfg),
            version: version.clone(),
        },
        cancel.child_token(),
    );
    for (id, addr) in hints.into_iter().chain(resume_peers.iter().cloned()) {
        peers.add_hint(id, addr);
    }
    let join = Arc::new(JoinInner::new(
        genesis.clone(),
        me,
        store.clone(),
        invites.clone(),
        cfg.wall.clone(),
        status.clone(),
        endpoint.clone(),
    ));
    let blobs = Blobs::open(
        &cfg.data_dir,
        &endpoint,
        PeerSource {
            membership: membership.clone(),
            peers: peers.clone(),
            me,
        },
        cfg.timings.blob_gc_tick,
    )
    .await?;
    let mut router = Router::builder(endpoint.clone())
        .accept(
            sync_alpn(&cfg),
            Gate::new(SyncHandler(peers.clone()), membership_rx.clone())
                .with_provisional(peers.provisional()),
        )
        .accept(
            ALPN_VERSION,
            Gate::new(VersionHandler::new(&version), membership_rx.clone())
                .with_provisional(peers.provisional()),
        )
        .accept(
            iroh_blobs::ALPN,
            Gate::new(blobs.protocol(), membership_rx.clone()),
        )
        .accept(ALPN_JOIN, JoinHandler(join.clone()));
    let extra_conns = ExtraConns::new(membership_rx.clone());
    for (alpn, handler) in &cfg.extra_protocols {
        let extra = Extra {
            handler: handler.clone(),
            conns: extra_conns.clone(),
        };
        router = router.accept(alpn.clone(), Gate::new(extra, membership_rx.clone()));
    }
    let router = router.spawn();

    if let Err(e) = publish_addr(&store, me, &endpoint.addr()).await {
        warn!(error = %e, "could not publish own address");
    }

    let rctx = ReactorCtx {
        store: store.clone(),
        acc: acc.clone(),
        genesis: genesis.clone(),
        me,
        membership: membership.clone(),
        status: status.clone(),
        peers: peers.clone(),
        events: events.clone(),
        force_lagged: force_lagged.clone(),
        lose_events: lose_events.clone(),
        signout: signout.clone(),
        rebootstrapping: serve_paused.clone(),
    };
    let mut first_rx = Some(events.subscribe());
    let mut reactor = Reactor::new(rctx.clone());
    reactor.rescan_logged(false).await;
    let resume_ids: Vec<NodeId> = resume_peers.iter().map(|(id, _)| *id).collect();
    peers.add_targets(&resume_ids);
    let mut reactor = Some(reactor);

    let mut tasks = JoinSet::new();
    let t = cfg.timings.clone();
    let c = cancel.clone();
    tasks.spawn(supervise("reactor", cancel.clone(), t.clone(), move || {
        let r = reactor.take().unwrap_or_else(|| Reactor::new(rctx.clone()));
        r.run(c.clone())
    }));
    let (ep, st, c) = (endpoint.clone(), store.clone(), cancel.clone());
    tasks.spawn(supervise("addr", cancel.clone(), t.clone(), move || {
        publish_addrs(ep.clone(), st.clone(), me, c.clone())
    }));
    tasks.spawn(extra_conns.clone().watch(cancel.clone()));
    let first_sync_flag = Arc::new(watch::channel(false).0);
    let fsf = first_sync_flag.clone();
    let (ev, done, pm, fl, c) = (
        events.clone(),
        Arc::new(AtomicBool::new(false)),
        peers.clone(),
        force_lagged.clone(),
        cancel.clone(),
    );
    tasks.spawn(supervise("first-sync", cancel.clone(), t, move || {
        let rx = first_rx.take().unwrap_or_else(|| ev.subscribe());
        first_sync(
            rx,
            ev.clone(),
            done.clone(),
            fsf.clone(),
            pm.clone(),
            fl.clone(),
            c.clone(),
        )
    }));

    let inner = Arc::new(Inner {
        cfg,
        version,
        genesis,
        me,
        endpoint,
        router,
        extra_conns,
        blobs,
        store,
        acc,
        invites,
        join,
        first_sync: first_sync_flag,
        membership,
        peers,
        events,
        status,
        serve_paused,
        rebootstrap: tokio::sync::Mutex::new(()),
        pulls,
        crash_after_reset: AtomicBool::new(false),
        hold_before_reset: watch::Sender::new(false),
        network_changes: AtomicU64::new(0),
        tasks: Mutex::new(tasks),
        cancel,
        force_lagged,
        lose_events,
    });
    let (stale, i, c) = (
        Arc::new(tokio::sync::Mutex::new(stale_rx)),
        inner.clone(),
        inner.cancel.clone(),
    );
    let mut due = Some(rebootstrap_due);
    lock(&inner.tasks).spawn(supervise(
        "rebootstrap",
        c,
        inner.cfg.timings.clone(),
        move || crate::rebootstrap::driver(i.clone(), stale.clone(), due.take().unwrap_or(true)),
    ));
    let (i, c) = (inner.clone(), inner.cancel.clone());
    lock(&inner.tasks).spawn(supervise(
        "maint",
        c,
        inner.cfg.timings.clone(),
        move || crate::maint::run(i.clone()),
    ));
    Ok(Node { inner })
}

impl Node {
    pub async fn create_mesh(cfg: NodeConfig) -> Result<Node, NodeError> {
        if read_genesis(&cfg.data_dir)?.is_some() {
            return Err(NodeError::AlreadyInMesh);
        }
        let info = own_info(&cfg);
        info.validate()?;
        let key = load_or_create_key(&cfg.data_dir)?;
        let me = NodeId(key.verifying_key().to_bytes());
        let genesis = MeshGenesis {
            founder: me,
            nonce: rand::random(),
        };
        write_own_role(&cfg.data_dir, Role::Host)?;
        write_genesis(&cfg.data_dir, &genesis)?;
        let node = start(cfg, key, genesis, Vec::new()).await?;
        let store = node.store().clone();
        let r = async {
            store.call_raw(|s| s.mark_full_sync(0)).await?;
            store
                .set_add(MESH_NS, MEMBERS, member_bytes(&me, Role::Host).to_vec())
                .await?;
            store.set(MESH_NS, &info_key(&me), encode_info(&info)).await
        }
        .await;
        match r {
            Ok(()) => Ok(node),
            Err(e) => {
                node.shutdown().await;
                Err(e)
            }
        }
    }

    pub async fn join(cfg: NodeConfig, ticket: InviteTicket) -> Result<Node, NodeError> {
        crate::join::join(cfg, ticket).await
    }

    pub async fn invite(&self, role: Role, ttl: Duration) -> Result<InviteTicket, NodeError> {
        self.inner.join.invite(role, ttl).await
    }

    pub(crate) fn add_join_peers(&self, ids: &[NodeId]) {
        self.inner.peers.add_provisional(ids);
    }

    pub(crate) fn spawn_publish_own(&self) {
        let i = &self.inner;
        lock(&i.tasks).spawn(crate::join::publish_own(
            i.events.subscribe(),
            i.membership.subscribe(),
            i.store.clone(),
            i.endpoint.clone(),
            i.me,
            own_info(&i.cfg),
            i.cancel.clone(),
        ));
    }

    pub async fn open(cfg: NodeConfig) -> Result<Node, NodeError> {
        let genesis = read_genesis(&cfg.data_dir)?.ok_or(NodeError::NotInitialised)?;
        let key = load_or_create_key(&cfg.data_dir)?;
        start(cfg, key, genesis, Vec::new()).await
    }

    pub async fn declare_fresh(&self) -> Result<(), NodeError> {
        let inner = &self.inner;
        let busy = || {
            matches!(*inner.status.borrow(), NodeStatus::Rebootstrapping { .. })
                || inner.serve_paused.load(Ordering::SeqCst)
        };
        if busy() {
            return Err(NodeError::Rebootstrapping);
        }
        let _one_at_a_time = inner.rebootstrap.lock().await;
        if busy() {
            return Err(NodeError::Rebootstrapping);
        }
        if matches!(*inner.status.borrow(), NodeStatus::Removed { .. }) {
            return Err(NodeError::Removed);
        }
        let (pulls, paused) = (inner.pulls.clone(), inner.serve_paused.clone());
        let declared = inner
            .store
            .call_raw(move |s| {
                let _decide = pulls.decide();
                if paused.load(Ordering::SeqCst) {
                    return Ok(Err(NodeError::Rebootstrapping));
                }
                if s.last_full_sync_ms()?.is_none() {
                    return Ok(Err(NodeError::NeverSynced));
                }
                s.refresh_full_sync_time()?;
                Ok(Ok(()))
            })
            .await?;
        declared?;
        warn!("declared up to date by the owner; staleness cleared");
        Ok(())
    }

    pub fn first_sync_complete(&self) -> bool {
        *self.inner.first_sync.borrow()
    }

    pub async fn clock_floor_ahead_ms(&self) -> Option<u64> {
        self.inner
            .store
            .call_raw(|s| Ok(s.clock_floor_ahead_ms()))
            .await
            .ok()
            .flatten()
    }

    pub async fn wait_first_sync(&self, limit: Duration) -> bool {
        let mut rx = self.inner.first_sync.subscribe();
        timeout(limit, rx.wait_for(|done| *done))
            .await
            .is_ok_and(|r| r.is_ok())
    }

    pub fn blobs(&self) -> &Blobs {
        &self.inner.blobs
    }

    pub fn node_id(&self) -> NodeId {
        self.inner.me
    }

    pub fn mesh(&self) -> MeshId {
        self.inner.genesis.mesh_id()
    }

    pub fn scope(&self) -> Scope {
        self.inner.store.raw().scope()
    }

    pub fn members(&self) -> Vec<MemberStatus> {
        self.inner.members()
    }

    pub fn status(&self) -> NodeStatus {
        self.inner.status()
    }

    pub fn handle(&self) -> NodeHandle {
        NodeHandle {
            inner: self.inner.clone(),
        }
    }

    pub fn store(&self) -> &StoreHandle {
        &self.inner.store
    }

    pub fn subscribe(&self) -> broadcast::Receiver<NodeEvent> {
        self.inner.events.subscribe()
    }

    pub fn sync_now(&self) {
        self.inner.peers.start_round_all();
    }

    pub fn network_change(&self) {
        if let Ok(rt) = tokio::runtime::Handle::try_current() {
            let inner = self.inner.clone();
            rt.spawn(async move {
                inner.endpoint.network_change().await;
                inner.network_changes.fetch_add(1, Ordering::SeqCst);
            });
        }
        self.inner.peers.reset_backoff_all();
    }

    pub fn set_catch_up_on_incoming(&self, after: Option<Duration>) {
        self.inner.peers.set_catch_up(after);
    }

    pub async fn wake(&self, limit: Duration) -> WakeOutcome {
        let now = Instant::now();
        let deadline = now
            .checked_add(limit)
            .or_else(|| now.checked_add(Duration::from_secs(30 * 365 * 24 * 3600)))
            .unwrap_or(now);
        let rx = self.inner.events.subscribe();
        let peers = &self.inner.peers;
        let pending = peers.round_marks();
        let total = pending.len();
        self.network_change();
        self.sync_now();
        let (rounds, left) = peers.wait_rounds(pending, deadline, rx).await;
        WakeOutcome {
            peers: total,
            rounds_completed: rounds,
            timed_out: left > 0,
        }
    }

    pub async fn remove(&self, id: NodeId) -> Result<(), NodeError> {
        let (genesis, me) = (self.inner.genesis.clone(), self.inner.me);
        let (snap, vv) = self
            .inner
            .store
            .call_raw(move |s| Ok((MembershipSnapshot::load(s, &genesis)?, s.version_vector()?)))
            .await?;
        if !snap.is_effective(&me) || !snap.is_effective(&id) {
            return Err(NodeError::NotEffective);
        }
        if snap.effective_hosts() == [id] {
            return Err(NodeError::LastHost);
        }
        let record = RemovalRecord {
            node_id: id,
            cutoff_seq: vv.get(&id),
        };
        self.inner
            .store
            .set_add(MESH_NS, REMOVED, encode_removal(&record))
            .await
    }

    pub async fn set_info(
        &self,
        name: Option<String>,
        tags: Option<Vec<String>>,
    ) -> Result<(), NodeError> {
        let me = self.inner.me;
        let cur = self
            .inner
            .membership
            .borrow()
            .info(&me)
            .cloned()
            .unwrap_or_else(|| own_info(&self.inner.cfg));
        let info = MemberInfo {
            name: name.unwrap_or(cur.name),
            platform: self.inner.cfg.platform.clone(),
            tags: tags.unwrap_or(cur.tags),
        };
        info.validate()?;
        self.write_info_and_wait(me, info).await
    }

    pub async fn set_tags_of(&self, id: NodeId, tags: Vec<String>) -> Result<(), NodeError> {
        let mut info = {
            let snap = self.inner.membership.borrow();
            if !snap.is_effective(&id) {
                return Err(NodeError::NotEffective);
            }
            snap.info(&id).cloned().unwrap_or(MemberInfo {
                name: String::new(),
                platform: String::new(),
                tags: Vec::new(),
            })
        };
        info.tags = tags;
        info.validate()?;
        self.write_info_and_wait(id, info).await
    }

    async fn write_info_and_wait(&self, id: NodeId, info: MemberInfo) -> Result<(), NodeError> {
        let mut rx = self.inner.membership.subscribe();
        self.store()
            .set(MESH_NS, &info_key(&id), encode_info(&info))
            .await?;
        let visible = async {
            loop {
                if rx.borrow_and_update().info(&id) == Some(&info) {
                    return true;
                }
                if rx.changed().await.is_err() {
                    return false;
                }
            }
        };
        tokio::select! {
            _ = self.inner.cancel.cancelled() => {}
            r = timeout(INFO_VISIBLE_TIMEOUT, visible) => {
                if r.is_err() {
                    warn!(member = ?id, "membership did not show the info write in time");
                }
            }
        }
        Ok(())
    }

    pub async fn shutdown(self) {
        let inner = self.inner.clone();
        drop(self);
        let mut tasks = std::mem::take(&mut *lock(&inner.tasks));
        let all = async { while tasks.join_next().await.is_some() {} };
        if timeout(STOP_TIMEOUT, all).await.is_err() {
            warn!("node tasks did not stop in time; aborting them");
            tasks.abort_all();
            while tasks.join_next().await.is_some() {}
        }
        inner.peers.join().await;
        match timeout(STOP_TIMEOUT, inner.router.shutdown()).await {
            Ok(Ok(())) => {}
            Ok(Err(e)) => warn!(error = %e, "router shutdown failed"),
            Err(_) => warn!("router shutdown timed out"),
        }
        if timeout(STOP_TIMEOUT, inner.blobs.shutdown()).await.is_err() {
            warn!("blob store shutdown timed out");
        }
        let mut store = inner.store.raw().clone();
        drop(inner);
        let deadline = Instant::now() + RELEASE_TIMEOUT;
        loop {
            match Arc::try_unwrap(store) {
                Ok(s) => {
                    if tokio::task::spawn_blocking(move || drop(s)).await.is_err() {
                        warn!("closing the store failed");
                    }
                    return;
                }
                Err(s) if Instant::now() < deadline => store = s,
                Err(_) => {
                    warn!("store still in use after shutdown");
                    return;
                }
            }
            sleep(Duration::from_millis(10)).await;
        }
    }
}

impl Drop for Node {
    fn drop(&mut self) {
        self.inner.cancel.cancel();
    }
}

#[cfg(any(test, feature = "test-hooks"))]
impl NodeHandle {
    pub fn rounds_with_for_test(&self, peer: NodeId) -> u64 {
        self.inner
            .peers
            .metrics(&peer)
            .map_or(0, |m| m.rounds_completed.load(Ordering::SeqCst))
    }
}

#[cfg(any(test, feature = "test-hooks"))]
impl Node {
    pub async fn start_member_for_test(
        cfg: NodeConfig,
        genesis: MeshGenesis,
        hints: Vec<(NodeId, NodeAddrBytes)>,
    ) -> Result<Node, NodeError> {
        let key = load_or_create_key(&cfg.data_dir)?;
        if read_genesis(&cfg.data_dir)?.is_none() {
            write_genesis(&cfg.data_dir, &genesis)?;
        }
        start(cfg, key, genesis, hints).await
    }

    pub fn endpoint_addr_for_test(&self) -> EndpointAddr {
        self.inner.endpoint.addr()
    }

    pub fn drop_next_join_reply(&self) {
        self.inner.join.drop_next_reply();
    }

    pub fn partition(&self, ids: &[NodeId]) {
        self.inner.peers.partition(ids);
    }

    pub fn heal(&self) {
        self.inner.peers.heal();
    }

    pub fn network_changes_for_test(&self) -> u64 {
        self.inner.network_changes.load(Ordering::SeqCst)
    }

    pub async fn maint_now(&self, job: crate::maint::MaintJob) -> Result<(), NodeError> {
        crate::maint::run_job(&self.inner, job).await
    }

    pub fn force_lagged(&self) {
        self.inner.force_lagged.notify_one();
    }

    pub fn lose_events(&self, on: bool) {
        self.inner.lose_events.store(on, Ordering::SeqCst);
    }

    pub async fn deliver_from(&self, other: &Node) -> Result<(), NodeError> {
        let mine = self.inner.store.call_raw(|s| s.version_vector()).await?;
        let scope = self.scope();
        let from_partial = matches!(other.scope(), Scope::Partial(_));
        let (items, theirs) = other
            .inner
            .store
            .call_raw(move |s| {
                Ok((
                    s.diff_since_scoped(&mine, 100_000, &scope)?,
                    s.version_vector()?,
                ))
            })
            .await?;
        let acc = self.inner.acc.clone();
        self.inner
            .store
            .call_raw(move |s| {
                let mut ops = Vec::new();
                for item in items {
                    match item {
                        mesh_store::SyncItem::Op(op) => ops.push(op),
                        mesh_store::SyncItem::Covered { .. } if from_partial => {}
                        mesh_store::SyncItem::Covered { origin, upto } => {
                            s.apply_batch(std::mem::take(&mut ops), &*acc)?;
                            s.apply_covered(origin, upto, theirs.get(&origin), &*acc)?;
                        }
                    }
                }
                s.apply_batch(ops, &*acc).map(drop)
            })
            .await
    }

    pub fn add_hint(&self, id: NodeId, addr: NodeAddrBytes) {
        self.inner.peers.add_hint(id, addr);
    }

    pub fn send_raw_sync_frame(&self, peer: NodeId, bytes: Vec<u8>) -> bool {
        self.inner.peers.send_raw(&peer, bytes)
    }

    pub fn last_peer_close_code(&self, peer: NodeId) -> Option<u64> {
        self.inner.peers.peer_close_code(&peer)
    }

    pub fn crash_after_reset(&self) {
        self.inner.crash_after_reset.store(true, Ordering::SeqCst);
    }

    pub fn hold_rebootstrap_before_reset(&self, on: bool) {
        self.inner.hold_before_reset.send_replace(on);
    }

    pub fn is_stopped(&self) -> bool {
        self.inner.cancel.is_cancelled()
    }

    pub fn connection_count(&self) -> usize {
        self.inner.peers.connection_count()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test(flavor = "multi_thread", worker_threads = 2)]
    async fn aborting_supervise_aborts_the_inner_task() {
        let held = Arc::new(());
        let h = held.clone();
        let sup = tokio::spawn(supervise(
            "test",
            CancellationToken::new(),
            Timings::fast_for_tests(),
            move || {
                let h = h.clone();
                async move {
                    let _h = h;
                    std::future::pending::<()>().await;
                }
            },
        ));
        let deadline = Instant::now() + Duration::from_secs(5);
        while Arc::strong_count(&held) < 3 && Instant::now() < deadline {
            sleep(Duration::from_millis(5)).await;
        }
        assert_eq!(Arc::strong_count(&held), 3, "inner task running");
        sup.abort();
        let _ = sup.await;
        let deadline = Instant::now() + Duration::from_secs(5);
        while Arc::strong_count(&held) > 1 && Instant::now() < deadline {
            sleep(Duration::from_millis(5)).await;
        }
        assert_eq!(
            Arc::strong_count(&held),
            1,
            "inner task aborted with its supervisor"
        );
    }
}
