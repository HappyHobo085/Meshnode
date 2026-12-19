use std::collections::HashMap;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use bytes::Bytes;
use http::{Request, Response, StatusCode};
use iroh::endpoint::VarInt;
use mesh_core::frame::FrameError;
use mesh_core::{Connection, NodeError, NodeHandle};
use mesh_proto::{ALPN_HTTPFWD, NodeId, PING_SERVICE, ServiceManifest};
use tokio::sync::Semaphore;
use tokio::time::{Instant, timeout_at};
use tracing::warn;

use crate::frame::{FrameConvError, Unframeable, encode_request, exchange, to_response};
use crate::placement::{fetch_manifest, placed_hosts};

const MAX_ATTEMPTS: usize = 3;
const MAX_FORWARDS: usize = 64;
const CONNECT_CAP: Duration = Duration::from_secs(5);
const DROPPED: VarInt = VarInt::from_u32(0);

const RETRYABLE: [&str; 3] = [
    "Service not placed on this node",
    "Service not yet replicated",
    "Node re-bootstrapping",
];

#[derive(Debug, thiserror::Error)]
pub enum ForwardError {
    #[error("no host could serve the service")]
    NoHost,
    #[error("service not deployed")]
    NotDeployed,
    #[error("request cannot be forwarded: {0}")]
    Unframeable(#[from] Unframeable),
    #[error("connect failed: {0}")]
    Connect(#[from] NodeError),
    #[error("connect timed out after {0} ms")]
    ConnectTimeout(u64),
    #[error("stream failed: {0}")]
    Stream(String),
    #[error("bad response frame: {0}")]
    Frame(#[from] FrameError),
    #[error("stream ended without a response")]
    NoResponse,
    #[error("bad response: {0}")]
    Convert(#[from] FrameConvError),
    #[error("timed out after {0} ms")]
    Timeout(u64),
}

#[derive(Clone)]
pub struct RemoteForwarder {
    inner: Arc<Inner>,
}

struct Inner {
    node: NodeHandle,
    conns: Mutex<HashMap<NodeId, Connection>>,
    permits: Semaphore,
    attempts: AtomicU64,
    connects: AtomicU64,
    first: Mutex<Vec<NodeId>>,
    #[cfg_attr(not(any(test, feature = "test-hooks")), allow(dead_code))]
    hang: Mutex<Vec<NodeId>>,
}

impl RemoteForwarder {
    pub fn new(node: NodeHandle) -> RemoteForwarder {
        RemoteForwarder {
            inner: Arc::new(Inner {
                node,
                conns: Mutex::new(HashMap::new()),
                permits: Semaphore::new(MAX_FORWARDS),
                attempts: AtomicU64::new(0),
                connects: AtomicU64::new(0),
                first: Mutex::new(Vec::new()),
                hang: Mutex::new(Vec::new()),
            }),
        }
    }

    pub async fn forward(
        &self,
        service: &str,
        req: Request<Bytes>,
        slack: Duration,
    ) -> Result<Response<Bytes>, ForwardError> {
        self.inner.forward(service, req, slack).await
    }

    #[cfg(any(test, feature = "test-hooks"))]
    pub fn attempts(&self) -> u64 {
        self.inner.attempts.load(Ordering::SeqCst)
    }

    #[cfg(any(test, feature = "test-hooks"))]
    pub fn connects(&self) -> u64 {
        self.inner.connects.load(Ordering::SeqCst)
    }

    #[cfg(any(test, feature = "test-hooks"))]
    pub fn try_first(&self, ids: Vec<NodeId>) {
        *self.inner.first.lock().unwrap_or_else(|e| e.into_inner()) = ids;
    }

    #[cfg(any(test, feature = "test-hooks"))]
    pub fn hang_connect_to(&self, ids: Vec<NodeId>) {
        *self.inner.hang.lock().unwrap_or_else(|e| e.into_inner()) = ids;
    }
}

impl Inner {
    async fn forward(
        &self,
        name: &str,
        req: Request<Bytes>,
        slack: Duration,
    ) -> Result<Response<Bytes>, ForwardError> {
        let frame = encode_request(name, req).inspect_err(|e| {
            warn!(service = name, error = %e, "request cannot be forwarded");
        })?;
        let manifest = match fetch_manifest(&self.node, name).await {
            Ok(Some(m)) => m,
            Ok(None) => return Err(ForwardError::NotDeployed),
            Err(()) => return Err(ForwardError::NoHost),
        };
        let candidates = self.candidates(&manifest);
        if candidates.is_empty() {
            warn!(service = name, "no online host runs the service");
            return Err(ForwardError::NoHost);
        }
        let Ok(_permit) = self.permits.acquire().await else {
            return Err(ForwardError::NoHost);
        };
        let per_attempt = Duration::from_millis(manifest.limits.request_timeout_ms) + slack;
        let mut timed_out = None;
        for peer in candidates.into_iter().take(MAX_ATTEMPTS) {
            self.attempts.fetch_add(1, Ordering::SeqCst);
            match self.attempt(peer, &frame, per_attempt).await {
                Ok(resp) if retryable(&resp) => warn!(
                    service = name,
                    host = %peer.short(),
                    reason = %String::from_utf8_lossy(resp.body()),
                    "host cannot serve the service"
                ),
                Ok(resp) => return Ok(resp),
                Err(e) => {
                    warn!(
                        service = name,
                        host = %peer.short(),
                        error = %e,
                        "forward to host failed"
                    );
                    if let ForwardError::Timeout(ms) = e {
                        timed_out = Some(ms);
                    }
                }
            }
        }
        Err(timed_out.map_or(ForwardError::NoHost, ForwardError::Timeout))
    }

    fn candidates(&self, m: &ServiceManifest) -> Vec<NodeId> {
        let me = self.node.node_id();
        let hosts = placed_hosts(m, &self.node);
        let mut members: Vec<_> = self
            .node
            .members()
            .into_iter()
            .filter(|s| s.id != me && s.online && s.effective && hosts.contains(&s.id))
            .collect();
        let first = self.first.lock().unwrap_or_else(|e| e.into_inner()).clone();
        let rank = |id: &NodeId| first.iter().position(|f| f == id).unwrap_or(usize::MAX);
        members.sort_by_key(|s| (rank(&s.id), s.rtt_ms.is_none(), s.rtt_ms));
        members.into_iter().map(|s| s.id).collect()
    }

    async fn attempt(
        &self,
        peer: NodeId,
        frame: &[u8],
        limit: Duration,
    ) -> Result<Response<Bytes>, ForwardError> {
        let deadline = Instant::now() + limit;
        let ms = limit.as_millis() as u64;
        let cap = limit.min(CONNECT_CAP);
        let conn = timeout_at(Instant::now() + cap, self.conn(peer))
            .await
            .map_err(|_| ForwardError::ConnectTimeout(cap.as_millis() as u64))??;
        let result = match timeout_at(deadline, exchange(&conn, frame)).await {
            Ok(r) => r.and_then(to_response),
            Err(_) => Err(ForwardError::Timeout(ms)),
        };
        if result.is_err() {
            self.discard(peer, &conn);
        }
        result
    }

    async fn conn(&self, peer: NodeId) -> Result<Connection, ForwardError> {
        #[cfg(any(test, feature = "test-hooks"))]
        if self
            .hang
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .contains(&peer)
        {
            std::future::pending::<()>().await;
        }
        {
            let mut conns = self.conns.lock().unwrap_or_else(|e| e.into_inner());
            match conns.get(&peer) {
                Some(c) if c.close_reason().is_none() => return Ok(c.clone()),
                Some(_) => {
                    conns.remove(&peer);
                }
                None => {}
            }
        }
        let conn = self.node.connect(peer, ALPN_HTTPFWD).await?;
        self.connects.fetch_add(1, Ordering::SeqCst);
        let mut conns = self.conns.lock().unwrap_or_else(|e| e.into_inner());
        if let Some(c) = conns.get(&peer).filter(|c| c.close_reason().is_none()) {
            conn.close(DROPPED, b"duplicate");
            return Ok(c.clone());
        }
        conns.insert(peer, conn.clone());
        Ok(conn)
    }

    fn discard(&self, peer: NodeId, conn: &Connection) {
        let mut conns = self.conns.lock().unwrap_or_else(|e| e.into_inner());
        if conns
            .get(&peer)
            .is_some_and(|c| c.stable_id() == conn.stable_id())
        {
            conns.remove(&peer);
        }
        conn.close(DROPPED, b"httpfwd error");
    }
}

#[derive(Debug, PartialEq, Eq, thiserror::Error)]
pub enum PingError {
    #[error("timed out after {0} ms")]
    Timeout(u64),
    #[error("connect failed: {0}")]
    Connect(String),
    #[error("unexpected status {0}")]
    Status(u16),
    #[error("{0}")]
    Frame(String),
}

#[derive(Clone, Copy, Debug)]
pub struct PingTiming {
    pub connect: Duration,
    pub exchange: Duration,
    pub total: Duration,
}

struct CloseOnDrop(Connection);

impl Drop for CloseOnDrop {
    fn drop(&mut self) {
        self.0.close(DROPPED, b"ping done");
    }
}

pub async fn ping(
    node: &NodeHandle,
    peer: NodeId,
    limit: Duration,
) -> Result<PingTiming, PingError> {
    let req = Request::get("/")
        .body(Bytes::new())
        .map_err(|e| PingError::Frame(e.to_string()))?;
    let frame = encode_request(PING_SERVICE, req).map_err(|e| PingError::Frame(e.to_string()))?;
    let start = Instant::now();
    let deadline = start + limit;
    let timed_out = || PingError::Timeout(limit.as_millis() as u64);
    let dial = limit + Duration::from_secs(1);
    let conn = timeout_at(deadline, node.connect_within(peer, ALPN_HTTPFWD, dial))
        .await
        .map_err(|_| timed_out())?
        .map_err(|e| PingError::Connect(e.to_string()))?;
    let conn = CloseOnDrop(conn);
    let connected = Instant::now();
    let fr = timeout_at(deadline, exchange(&conn.0, &frame))
        .await
        .map_err(|_| timed_out())?
        .map_err(|e| PingError::Frame(e.to_string()))?;
    let done = Instant::now();
    if fr.status != 204 {
        return Err(PingError::Status(fr.status));
    }
    Ok(PingTiming {
        connect: connected - start,
        exchange: done - connected,
        total: done - start,
    })
}

fn retryable(resp: &Response<Bytes>) -> bool {
    resp.status() == StatusCode::SERVICE_UNAVAILABLE
        && RETRYABLE
            .iter()
            .any(|b| resp.body().as_ref() == b.as_bytes())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_listed_503_bodies_retry() {
        let resp = |code: u16, body: &'static str| {
            let mut r = Response::new(Bytes::from_static(body.as_bytes()));
            *r.status_mut() = StatusCode::from_u16(code).unwrap();
            r
        };
        for b in RETRYABLE {
            assert!(retryable(&resp(503, b)));
        }
        assert!(!retryable(&resp(503, "Memory budget exhausted")));
        assert!(!retryable(&resp(500, "Service not yet replicated")));
        assert!(!retryable(&resp(200, "")));
    }
}
