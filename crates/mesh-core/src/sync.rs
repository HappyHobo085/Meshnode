use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Mutex, MutexGuard};
use std::time::{SystemTime, UNIX_EPOCH};

use mesh_proto::{
    Freshness, MAX_BATCH_BYTES, MAX_BATCH_OPS, MeshId, NodeId, Role, Scope, SignedOp, SyncMsg,
    VersionVector, batch_ops,
};
use mesh_store::{StoreError, SyncItem};
use tokio::io::{AsyncRead, AsyncWrite};
use tokio::sync::{Notify, broadcast, mpsc};
use tokio::time::{Instant, MissedTickBehavior};
use tracing::debug;

use crate::config::Timings;
use crate::db::StoreHandle;
use crate::error::NodeError;
use crate::events::NodeEvent;
use crate::frame::{FrameError, SYNC_MAX_FRAME, read_frame, write_frame};
use crate::membership::{MEMBERS, MESH_NS, MeshAcceptor, is_removed, member_bytes, scope_of_role};

const PAGE: usize = 256;

#[derive(Debug, Default)]
pub struct PeerMetrics {
    pub rtt_ms: AtomicU64,
    pub last_seen_ms: AtomicU64,
    pub lag: AtomicU64,
    pub rounds_completed: AtomicU64,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SessionCmd {
    StartRound,
    #[cfg(any(test, feature = "test-hooks"))]
    RawFrame(Vec<u8>),
}

#[derive(Debug)]
pub enum SessionEnd {
    Closed,
    Protocol(String),
    Store(StoreError),
    Reset,
    Stale,
}

#[derive(Debug, Default)]
pub struct FullPulls {
    epoch: AtomicU64,
    pulled: AtomicU64,
    rebuild_full: AtomicBool,
    rebuilding: AtomicBool,
    decide: Mutex<()>,
    #[cfg(any(test, feature = "test-hooks"))]
    hold_record: AtomicBool,
    #[cfg(any(test, feature = "test-hooks"))]
    held: AtomicU64,
}

impl FullPulls {
    pub(crate) fn decide(&self) -> MutexGuard<'_, ()> {
        self.decide.lock().unwrap_or_else(|e| e.into_inner())
    }

    pub fn set_rebuild_full(&self, on: bool) {
        self.rebuild_full.store(on, Ordering::SeqCst);
    }

    pub fn rebuild_full(&self) -> bool {
        self.rebuild_full.load(Ordering::SeqCst)
    }

    #[cfg(any(test, feature = "test-hooks"))]
    pub fn hold_record_round(&self, on: bool) {
        self.hold_record.store(on, Ordering::SeqCst);
    }

    #[cfg(any(test, feature = "test-hooks"))]
    pub fn record_rounds_held(&self) -> u64 {
        self.held.load(Ordering::SeqCst)
    }

    #[cfg(any(test, feature = "test-hooks"))]
    async fn wait_record_hold(&self) {
        if !self.hold_record.load(Ordering::SeqCst) {
            return;
        }
        self.held.fetch_add(1, Ordering::SeqCst);
        while self.hold_record.load(Ordering::SeqCst) {
            tokio::time::sleep(std::time::Duration::from_millis(5)).await;
        }
    }

    pub fn begin_epoch(&self) -> u64 {
        self.rebuilding.store(true, Ordering::SeqCst);
        self.epoch.fetch_add(1, Ordering::SeqCst) + 1
    }

    pub(crate) fn end_rebuild(&self) {
        self.rebuilding.store(false, Ordering::SeqCst);
    }

    pub(crate) fn current(&self) -> u64 {
        self.epoch.load(Ordering::SeqCst)
    }

    fn note(&self, epoch: u64) {
        self.pulled.fetch_max(epoch, Ordering::SeqCst);
    }

    pub fn reached(&self, epoch: u64) -> bool {
        self.pulled.load(Ordering::SeqCst) >= epoch
    }
}

pub struct SessionCtx {
    pub(crate) store: StoreHandle,
    pub(crate) acc: Arc<MeshAcceptor>,
    pub(crate) mesh: MeshId,
    pub(crate) me: NodeId,
    pub(crate) peer: NodeId,
    pub(crate) timings: Timings,
    pub(crate) wake: Arc<Notify>,
    pub(crate) cmds: mpsc::Receiver<SessionCmd>,
    pub(crate) events: broadcast::Sender<NodeEvent>,
    pub(crate) metrics: Arc<PeerMetrics>,
    pub(crate) serve_paused: Arc<AtomicBool>,
    pub(crate) signout: Arc<crate::peers::SignOut>,
    pub(crate) incoming: Option<crate::peers::IncomingHook>,
    pub(crate) pulls: Arc<FullPulls>,
}

#[cfg(any(test, feature = "test-hooks"))]
pub struct TestHandles {
    pub cmds: mpsc::Sender<SessionCmd>,
    pub events: broadcast::Receiver<NodeEvent>,
    pub wake: Arc<Notify>,
    pub metrics: Arc<PeerMetrics>,
    pub serve_paused: Arc<AtomicBool>,
    pub pulls: Arc<FullPulls>,
}

#[cfg(any(test, feature = "test-hooks"))]
impl SessionCtx {
    pub fn for_test(
        store: StoreHandle,
        acc: Arc<MeshAcceptor>,
        peer: NodeId,
        timings: Timings,
    ) -> (SessionCtx, TestHandles) {
        let (cmd_tx, cmds) = mpsc::channel(8);
        let (events, events_rx) = broadcast::channel(256);
        let wake = Arc::new(Notify::new());
        let metrics = Arc::new(PeerMetrics::default());
        let serve_paused = Arc::new(AtomicBool::new(false));
        let pulls = Arc::new(FullPulls::default());
        let ctx = SessionCtx {
            mesh: store.raw().mesh(),
            me: store.raw().node_id(),
            store,
            acc,
            peer,
            timings,
            wake: wake.clone(),
            cmds,
            events,
            metrics: metrics.clone(),
            serve_paused: serve_paused.clone(),
            signout: Arc::default(),
            incoming: None,
            pulls: pulls.clone(),
        };
        let handles = TestHandles {
            cmds: cmd_tx,
            events: events_rx,
            wake,
            metrics,
            serve_paused,
            pulls,
        };
        (ctx, handles)
    }
}

#[derive(Debug, Default)]
struct Round {
    hello_due: bool,
    awaiting_reply: bool,
    hello_sent: bool,
    hello_received: bool,
    done_sent: bool,
    done_received: bool,
    hello_epoch: u64,
    began: Option<Instant>,
}

impl Round {
    fn start() -> Round {
        Round {
            hello_due: true,
            awaiting_reply: true,
            began: Some(Instant::now()),
            ..Round::default()
        }
    }

    fn in_progress(&self) -> bool {
        self.hello_due || self.hello_sent || self.hello_received
    }

    fn complete(&self) -> bool {
        self.hello_sent && self.hello_received && self.done_sent && self.done_received
    }
}

#[derive(Debug, Default)]
struct State {
    advertised: VersionVector,
    told: VersionVector,
    told_epoch: u64,
    told_paused: bool,
    first_hello_epoch: Option<u64>,
    known: VersionVector,
    hello_gen: u64,
    live: bool,
    peer_scope: Option<Scope>,
    peer_freshness: Option<Freshness>,
    stale_applied: Option<u64>,
    round: Round,
}

impl State {
    fn peer_partial(&self) -> bool {
        matches!(self.peer_scope, Some(Scope::Partial(_)))
    }
}

fn own_freshness(s: &crate::db::CoreStore, paused: bool) -> Result<Freshness, StoreError> {
    let last = s.last_full_sync_ms()?;
    Ok(match last {
        _ if paused => Freshness::Stale {
            since_ms: last.unwrap_or(0),
        },
        None => Freshness::Empty,
        Some(since_ms) if s.is_stale()? => Freshness::Stale { since_ms },
        Some(_) => Freshness::Fresh,
    })
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Start {
    Requested,
    Tick,
    Silence,
}

fn raise(vv: &mut VersionVector, origin: NodeId, seq: u64) {
    if vv.get(&origin) < seq {
        vv.set(origin, seq);
    }
}

fn record_round(
    s: &crate::db::CoreStore,
    synced: u64,
    peer_partial: bool,
    peer: Option<Freshness>,
    stale_applied: Option<u64>,
) -> Result<(), StoreError> {
    match peer {
        Some(Freshness::Fresh) if peer_partial => {
            if s.last_full_sync_ms()?.is_some() && !s.is_stale()? {
                s.refresh_full_sync_time()?;
            }
        }
        Some(Freshness::Fresh) => s.mark_full_sync(synced)?,
        Some(Freshness::Stale { since_ms }) => s.inherit_full_sync(since_ms)?,
        Some(Freshness::Empty) | None => {}
    }
    if let Some(since_ms) = stale_applied {
        s.taint_full_sync(since_ms)?;
    }
    Ok(())
}

fn now_ms() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| u64::try_from(d.as_millis()).unwrap_or(u64::MAX))
        .unwrap_or(0)
}

fn store_end(e: NodeError) -> SessionEnd {
    match e {
        NodeError::Store(e) => SessionEnd::Store(e),
        other => SessionEnd::Store(StoreError::Io(other.to_string())),
    }
}

struct Session {
    ctx: Parts,
    st: Mutex<State>,
    kick: Notify,
}

struct Parts {
    store: StoreHandle,
    acc: Arc<MeshAcceptor>,
    mesh: MeshId,
    me: NodeId,
    peer: NodeId,
    timings: Timings,
    wake: Arc<Notify>,
    events: broadcast::Sender<NodeEvent>,
    metrics: Arc<PeerMetrics>,
    serve_paused: Arc<AtomicBool>,
    signout: Arc<crate::peers::SignOut>,
    incoming: Option<crate::peers::IncomingHook>,
    pulls: Arc<FullPulls>,
}

pub async fn run_session<R, W>(ctx: SessionCtx, r: R, w: W, dialer: bool) -> SessionEnd
where
    R: AsyncRead + Unpin + Send,
    W: AsyncWrite + Unpin + Send,
{
    let SessionCtx {
        store,
        acc,
        mesh,
        me,
        peer,
        timings,
        wake,
        mut cmds,
        events,
        metrics,
        serve_paused,
        signout,
        incoming,
        pulls,
    } = ctx;
    let s = Session {
        ctx: Parts {
            store,
            acc,
            mesh,
            me,
            peer,
            timings,
            wake,
            events,
            metrics,
            serve_paused,
            signout,
            incoming,
            pulls,
        },
        st: Mutex::new(State::default()),
        kick: Notify::new(),
    };
    tokio::select! {
        end = s.read_loop(r) => end,
        end = s.write_loop(w, &mut cmds, dialer) => end,
    }
}

impl Session {
    fn lock(&self) -> MutexGuard<'_, State> {
        self.st.lock().unwrap_or_else(|e| e.into_inner())
    }

    fn paused(&self) -> bool {
        self.ctx.serve_paused.load(Ordering::SeqCst)
    }

    fn request_start(&self, why: Start) {
        let started = {
            let mut st = self.lock();
            let ok = self.may_start(&st.round, why);
            if ok {
                st.round = Round::start();
            }
            ok
        };
        if started {
            self.kick.notify_one();
        }
    }

    async fn call<T: Send + 'static>(
        &self,
        f: impl FnOnce(&crate::db::CoreStore) -> Result<T, StoreError> + Send + 'static,
    ) -> Result<T, SessionEnd> {
        self.ctx.store.call_raw(f).await.map_err(store_end)
    }

    async fn update_lag(&self) -> Result<(), SessionEnd> {
        let own = self.call(|s| s.version_vector()).await?;
        let lag = {
            let st = self.lock();
            own.0
                .iter()
                .map(|(o, &seq)| seq.saturating_sub(st.known.get(o)))
                .fold(0u64, u64::saturating_add)
        };
        self.ctx.metrics.lag.store(lag, Ordering::SeqCst);
        Ok(())
    }

    async fn maybe_complete(&self) -> Result<(), SessionEnd> {
        let (synced, partial, peer_fresh, stale_applied, hello_epoch) = {
            let mut st = self.lock();
            if !st.round.complete() {
                return Ok(());
            }
            let hello_epoch = st.round.hello_epoch;
            st.round = Round::default();
            let peer_fresh = st.peer_freshness.take();
            let stale_applied = st.stale_applied.take();
            (
                st.advertised.get(&self.ctx.me),
                st.peer_partial(),
                peer_fresh,
                stale_applied,
                hello_epoch,
            )
        };
        #[cfg(any(test, feature = "test-hooks"))]
        self.ctx.pulls.wait_record_hold().await;
        let pulls = self.ctx.pulls.clone();
        self.call(move |s| {
            let _decide = pulls.decide();
            if hello_epoch != pulls.current() {
                return Ok(());
            }
            record_round(s, synced, partial, peer_fresh, stale_applied)
        })
        .await?;
        self.ctx
            .metrics
            .rounds_completed
            .fetch_add(1, Ordering::SeqCst);
        debug!(peer = %self.ctx.peer.short(), synced, "sync round complete");
        let _ = self
            .ctx
            .events
            .send(NodeEvent::RoundComplete(self.ctx.peer));
        Ok(())
    }

    async fn read_loop<R: AsyncRead + Unpin>(&self, mut r: R) -> SessionEnd {
        let silence_ms = u64::try_from(self.ctx.timings.silence.as_millis()).unwrap_or(u64::MAX);
        loop {
            let msg = match read_frame::<_, SyncMsg>(&mut r, SYNC_MAX_FRAME).await {
                Ok(Some(m)) => m,
                Ok(None) | Err(FrameError::Io(_)) => return SessionEnd::Closed,
                Err(e) => return SessionEnd::Protocol(e.to_string()),
            };
            let now = now_ms();
            let prev = self.ctx.metrics.last_seen_ms.swap(now, Ordering::SeqCst);
            let after_silence = prev != 0 && now.saturating_sub(prev) > silence_ms;
            let is_hello = matches!(msg, SyncMsg::Hello { .. });
            if let Err(end) = self.on_message(msg).await {
                return end;
            }
            if let Some(hook) = &self.ctx.incoming {
                hook.traffic();
            }
            if after_silence && !is_hello {
                self.request_start(Start::Silence);
            }
        }
    }

    async fn on_message(&self, msg: SyncMsg) -> Result<(), SessionEnd> {
        self.check_spans_reset()?;
        match msg {
            SyncMsg::Hello {
                mesh,
                vv,
                scope,
                freshness,
            } => {
                if mesh != self.ctx.mesh {
                    return Err(SessionEnd::Protocol("Hello for another mesh".into()));
                }
                self.check_scope(&scope).await?;
                self.check_stale(&scope, freshness).await?;
                self.check_rebuild_source(Some(&scope), Some(freshness))?;
                self.on_hello(vv, scope, freshness);
                Ok(())
            }
            SyncMsg::Advertise { vv } => {
                let mut st = self.lock();
                if st.peer_scope.is_none() {
                    return Err(SessionEnd::Protocol("Advertise before Hello".into()));
                }
                self.ctx.signout.peer_hello(&self.ctx.me, &vv);
                for (o, &seq) in &vv.0 {
                    raise(&mut st.advertised, *o, seq);
                    raise(&mut st.known, *o, seq);
                }
                Ok(())
            }
            SyncMsg::Ops { ops } => {
                let (scope, fresh) = self.peer_view();
                self.check_rebuild_source(scope.as_ref(), fresh)?;
                let any = !ops.is_empty();
                self.on_ops(ops).await?;
                if let (true, Some(Freshness::Stale { since_ms })) = (any, fresh) {
                    let mut st = self.lock();
                    st.stale_applied = Some(st.stale_applied.map_or(since_ms, |t| t.min(since_ms)));
                }
                Ok(())
            }
            SyncMsg::Covered { origin, upto } => {
                let (advertised, partial, told_epoch) = {
                    let st = self.lock();
                    (st.advertised.get(&origin), st.peer_partial(), st.told_epoch)
                };
                if told_epoch != self.ctx.pulls.current() {
                    debug!(
                        peer = %self.ctx.peer.short(),
                        "marker against a Hello from before a reset; restarting the session"
                    );
                    return Err(SessionEnd::Closed);
                }
                let (scope, fresh) = self.peer_view();
                self.check_rebuild_source(scope.as_ref(), fresh)?;
                if partial {
                    debug!(
                        peer = %self.ctx.peer.short(),
                        origin = %origin.short(),
                        upto,
                        "ignoring Covered from a partial peer"
                    );
                    return Ok(());
                }
                let (acc, pulls) = (self.ctx.acc.clone(), self.ctx.pulls.clone());
                let first = self.lock().first_hello_epoch;
                let applied = self
                    .call(move |s| {
                        let _decide = pulls.decide();
                        if first.is_some_and(|e| e != pulls.current()) {
                            return Ok(false);
                        }
                        s.apply_covered(origin, upto, advertised, &*acc)?;
                        Ok(true)
                    })
                    .await?;
                if !applied {
                    return Err(SessionEnd::Reset);
                }
                if upto <= advertised {
                    raise(&mut self.lock().known, origin, upto);
                }
                Ok(())
            }
            SyncMsg::Done => {
                {
                    let mut st = self.lock();
                    if !st.round.hello_received || st.round.done_received {
                        debug!(peer = %self.ctx.peer.short(), "ignoring a Done outside a round");
                        return Ok(());
                    }
                    st.round.done_received = true;
                    if st.round.hello_sent
                        && !st.peer_partial()
                        && st.peer_freshness == Some(Freshness::Fresh)
                    {
                        self.ctx.pulls.note(st.round.hello_epoch);
                    }
                }
                self.maybe_complete().await
            }
        }
    }

    fn check_spans_reset(&self) -> Result<(), SessionEnd> {
        let st = self.lock();
        let spans = st
            .first_hello_epoch
            .is_some_and(|e| e != self.ctx.pulls.current());
        if spans && !st.peer_partial() {
            drop(st);
            debug!(
                peer = %self.ctx.peer.short(),
                "this store was reset since the session began; restarting the session"
            );
            return Err(SessionEnd::Reset);
        }
        Ok(())
    }

    async fn check_stale(&self, peer_scope: &Scope, peer: Freshness) -> Result<(), SessionEnd> {
        if matches!(peer_scope, Scope::Partial(_)) || peer != Freshness::Fresh {
            return Ok(());
        }
        let (acc, me) = (self.ctx.acc.clone(), self.ctx.me);
        let (paused, pulls) = (self.ctx.serve_paused.clone(), self.ctx.pulls.clone());
        let reset = self
            .call(move |s| {
                let _decide = pulls.decide();
                let is_paused = paused.load(Ordering::SeqCst);
                if is_paused && pulls.rebuilding.load(Ordering::SeqCst) {
                    return Ok(false);
                }
                let upgrade = !is_paused
                    && s.scope() != Scope::Full
                    && acc.role_of(s, &me)? == Some(Role::Host)
                    && s.set_contains(MESH_NS, MEMBERS, &member_bytes(&me, Role::Client))?
                    && !is_removed(s, &me)?;
                let reset = upgrade || s.is_stale()?;
                if reset {
                    paused.store(true, Ordering::SeqCst);
                }
                Ok(reset)
            })
            .await?;
        if reset {
            return Err(SessionEnd::Stale);
        }
        Ok(())
    }

    fn peer_view(&self) -> (Option<Scope>, Option<Freshness>) {
        let st = self.lock();
        (st.peer_scope.clone(), st.peer_freshness)
    }

    fn check_rebuild_source(
        &self,
        peer_scope: Option<&Scope>,
        peer: Option<Freshness>,
    ) -> Result<(), SessionEnd> {
        if !self.paused()
            || matches!(peer_scope, Some(Scope::Partial(_)))
            || peer == Some(Freshness::Fresh)
        {
            return Ok(());
        }
        debug!(
            peer = %self.ctx.peer.short(),
            "re-bootstrapping: not taking data from a peer that is not Fresh"
        );
        Err(SessionEnd::Closed)
    }

    async fn check_scope(&self, scope: &Scope) -> Result<(), SessionEnd> {
        let (acc, peer) = (self.ctx.acc.clone(), self.ctx.peer);
        let (role, upgrading) = self
            .call(move |s| {
                let role = acc.role_of(s, &peer)?;
                let upgrading = role == Some(Role::Host)
                    && s.set_contains(MESH_NS, MEMBERS, &member_bytes(&peer, Role::Client))?;
                Ok((role, upgrading))
            })
            .await?;
        match role {
            Some(_) if upgrading && *scope == scope_of_role(Role::Client) => Ok(()),
            Some(role) if scope_of_role(role) != *scope => Err(SessionEnd::Protocol(format!(
                "Hello scope {scope:?} contradicts the peer's role {role:?}"
            ))),
            _ => Ok(()),
        }
    }

    fn on_hello(&self, vv: VersionVector, scope: Scope, freshness: Freshness) {
        self.ctx.signout.peer_hello(&self.ctx.me, &vv);
        let mut st = self.lock();
        if st.round.awaiting_reply {
            let r = &mut st.round;
            r.awaiting_reply = false;
            r.hello_received = true;
            r.done_sent = false;
            r.done_received = false;
        } else {
            st.round = Round {
                hello_due: true,
                hello_received: true,
                began: Some(Instant::now()),
                ..Round::default()
            };
        }
        st.advertised = vv.clone();
        st.known = vv;
        st.peer_scope = Some(scope);
        st.peer_freshness = Some(freshness);
        st.hello_gen += 1;
        st.live = true;
        drop(st);
        self.kick.notify_one();
    }

    async fn on_ops(&self, ops: Vec<SignedOp>) -> Result<(), SessionEnd> {
        if ops.len() > MAX_BATCH_OPS {
            return Err(SessionEnd::Protocol(format!(
                "Ops with {} ops (limit {MAX_BATCH_OPS})",
                ops.len()
            )));
        }
        if ops.len() > 1 {
            let bytes: usize = ops.iter().map(|o| mesh_proto::encode(o).len()).sum();
            if bytes > MAX_BATCH_BYTES {
                return Err(SessionEnd::Protocol(format!(
                    "Ops of {bytes} bytes (limit {MAX_BATCH_BYTES})"
                )));
            }
        }
        {
            let mut st = self.lock();
            for o in &ops {
                raise(&mut st.known, o.body.origin, o.body.seq);
            }
        }
        let acc = self.ctx.acc.clone();
        self.call(move |s| s.apply_batch(ops, &*acc)).await?;
        self.update_lag().await
    }

    async fn write_loop<W: AsyncWrite + Unpin>(
        &self,
        mut w: W,
        cmds: &mut mpsc::Receiver<SessionCmd>,
        dialer: bool,
    ) -> SessionEnd {
        let every = self.ctx.timings.sync_interval;
        let mut tick = tokio::time::interval_at(Instant::now() + every, every);
        tick.set_missed_tick_behavior(MissedTickBehavior::Delay);
        let mut cmds_open = true;
        if dialer {
            self.request_start(Start::Requested);
        }
        loop {
            if let Err(end) = self.write_pending(&mut w).await {
                return end;
            }
            tokio::select! {
                _ = self.kick.notified() => {}
                _ = self.ctx.wake.notified() => {}
                cmd = cmds.recv(), if cmds_open => match cmd {
                    Some(SessionCmd::StartRound) => self.request_start(Start::Requested),
                    #[cfg(any(test, feature = "test-hooks"))]
                    Some(SessionCmd::RawFrame(bytes)) => {
                        use tokio::io::AsyncWriteExt;
                        let r = async { w.write_all(&bytes).await?; w.flush().await }.await;
                        if r.is_err() {
                            return SessionEnd::Closed;
                        }
                    }
                    None => cmds_open = false,
                },
                _ = tick.tick(), if dialer => self.request_start(Start::Tick),
            }
        }
    }

    async fn send<W: AsyncWrite + Unpin>(
        &self,
        w: &mut W,
        msg: &SyncMsg,
    ) -> Result<(), SessionEnd> {
        write_frame(w, msg).await.map_err(|e| {
            debug!(peer = %self.ctx.peer.short(), error = %e, "sync write failed");
            SessionEnd::Closed
        })
    }

    fn may_start(&self, round: &Round, why: Start) -> bool {
        if round.awaiting_reply || round.hello_due {
            return false;
        }
        if !round.in_progress() {
            return true;
        }
        match why {
            Start::Requested => false,
            Start::Tick => round
                .began
                .is_some_and(|t| t.elapsed() > self.ctx.timings.sync_interval),
            Start::Silence => true,
        }
    }

    async fn write_pending<W: AsyncWrite + Unpin>(&self, w: &mut W) -> Result<(), SessionEnd> {
        self.check_spans_reset()?;
        let send_hello = {
            let mut st = self.lock();
            let r = &mut st.round;
            let due = r.hello_due;
            if due {
                r.hello_due = false;
                r.hello_sent = true;
            }
            due
        };
        if send_hello {
            let epoch = self.ctx.pulls.current();
            let paused = self.paused();
            let full = self.ctx.pulls.rebuild_full();
            let (vv, scope, freshness) = self
                .call(move |s| {
                    let scope = if full { Scope::Full } else { s.scope() };
                    Ok((s.version_vector()?, scope, own_freshness(s, paused)?))
                })
                .await?;
            {
                let mut st = self.lock();
                st.round.hello_epoch = epoch;
                st.told_epoch = epoch;
                st.first_hello_epoch.get_or_insert(epoch);
                st.told_paused = paused;
                st.told = vv.clone();
            }
            let mesh = self.ctx.mesh;
            let hello = SyncMsg::Hello {
                mesh,
                vv,
                scope,
                freshness,
            };
            self.send(w, &hello).await?;
        }

        if self.paused() || !self.lock().live {
            return Ok(());
        }
        let stale_hello = {
            let st = self.lock();
            st.told_paused || st.told_epoch != self.ctx.pulls.current()
        };
        if stale_hello {
            debug!(
                peer = %self.ctx.peer.short(),
                "serving resumed; restarting the session to announce the new freshness"
            );
            return Err(SessionEnd::Closed);
        }
        let gated = {
            let st = self.lock();
            !st.peer_partial()
                && !matches!(
                    st.peer_freshness,
                    Some(Freshness::Empty | Freshness::Stale { .. })
                )
        };
        if gated && self.call(|s| s.is_stale()).await? {
            return Ok(());
        }
        let Some(gen_flushed) = self.flush(w).await? else {
            return Ok(());
        };
        let send_done = {
            let mut st = self.lock();
            let ready = st.hello_gen == gen_flushed
                && st.round.hello_received
                && st.round.hello_sent
                && !st.round.done_sent;
            if ready {
                st.round.done_sent = true;
            }
            ready
        };
        if send_done {
            self.send(w, &SyncMsg::Done).await?;
            self.maybe_complete().await?;
        }
        Ok(())
    }

    async fn flush<W: AsyncWrite + Unpin>(&self, w: &mut W) -> Result<Option<u64>, SessionEnd> {
        loop {
            if self.paused() {
                return Ok(None);
            }
            let (known, gen_now, scope) = {
                let st = self.lock();
                let scope = st.peer_scope.clone().unwrap_or_else(Scope::client);
                (st.known.clone(), st.hello_gen, scope)
            };
            let items = self
                .call(move |s| s.diff_since_scoped(&known, PAGE, &scope))
                .await?;
            if items.is_empty() {
                return Ok(Some(gen_now));
            }
            let mut ops = Vec::new();
            for item in items {
                match item {
                    SyncItem::Op(op) => ops.push(op),
                    SyncItem::Covered { origin, upto } => {
                        self.send_ops(w, std::mem::take(&mut ops)).await?;
                        if upto > self.lock().told.get(&origin) {
                            let vv = self.call(|s| s.version_vector()).await?;
                            self.send(w, &SyncMsg::Advertise { vv: vv.clone() }).await?;
                            self.lock().told = vv;
                        }
                        self.send(w, &SyncMsg::Covered { origin, upto }).await?;
                        raise(&mut self.lock().known, origin, upto);
                    }
                }
            }
            self.send_ops(w, ops).await?;
            self.update_lag().await?;
        }
    }

    async fn send_ops<W: AsyncWrite + Unpin>(
        &self,
        w: &mut W,
        ops: Vec<SignedOp>,
    ) -> Result<(), SessionEnd> {
        for msg in batch_ops(ops) {
            self.send(w, &msg).await?;
            if let SyncMsg::Ops { ops } = &msg {
                let mut st = self.lock();
                for op in ops {
                    raise(&mut st.known, op.body.origin, op.body.seq);
                }
            }
        }
        Ok(())
    }
}
