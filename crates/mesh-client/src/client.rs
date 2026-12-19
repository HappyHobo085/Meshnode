use std::fs::{File, OpenOptions, TryLockError};
use std::path::Path;
use std::sync::Arc;
use std::time::Duration;

use bytes::Bytes;
use http::{HeaderValue, Request, Response, StatusCode, header};
use mesh_core::local::{read_genesis, read_own_role};
use mesh_core::{Node, NodeConfig};
use mesh_forward::{ForwardError, RemoteForwarder, placed_hosts};
use mesh_proto::{InviteTicket, NodeId, Role, ServiceKind};
use tokio::runtime::Handle;
use tokio::task::JoinHandle;

use crate::error::ClientError;
use crate::events::{self, ClientEvent, Receivers, Shared};

const KEY_FILE: &str = "node.key";
const LOCK_FILE: &str = "client.lock";
const MAX_BODY: usize = 16 * 1024 * 1024;
const ATTEMPT_SLACK: Duration = Duration::from_secs(5);

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ClientOptions {
    pub name: String,
    pub platform: String,
    pub request_timeout: Duration,
}

impl Default for ClientOptions {
    fn default() -> Self {
        ClientOptions {
            name: "mesh-client".into(),
            platform: std::env::consts::OS.into(),
            request_timeout: Duration::from_secs(30),
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ClientStatus {
    pub mesh: String,
    pub id: String,
    pub online_hosts: usize,
    pub first_sync_done: bool,
    pub removed: bool,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Member {
    pub id: NodeId,
    pub name: String,
    pub role: Role,
    pub platform: String,
    pub online: bool,
    pub rtt_ms: Option<u64>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ServiceInfo {
    pub name: String,
    pub kind: String,
    pub hosts: Vec<String>,
}

pub struct MeshClient {
    owned: Option<Owned>,
    shared: Arc<Shared>,
    request_timeout: Duration,
}

struct Owned {
    node: Node,
    fwd: RemoteForwarder,
    task: JoinHandle<()>,
    lock: File,
    rt: Handle,
}

impl Owned {
    async fn teardown(self) {
        let Owned {
            node,
            fwd,
            task,
            lock,
            rt: _,
        } = self;
        task.abort();
        let _ = task.await;
        drop(fwd);
        node.shutdown().await;
        drop(lock);
    }
}

impl Drop for MeshClient {
    fn drop(&mut self) {
        let Some(owned) = self.owned.take() else {
            return;
        };
        let rt = owned.rt.clone();
        rt.spawn(owned.teardown());
    }
}

#[derive(Clone, Copy)]
enum Net {
    Normal,
    #[cfg(feature = "test-hooks")]
    LoopbackForTest,
}

impl MeshClient {
    pub async fn join(
        dir: &Path,
        ticket: &str,
        opts: ClientOptions,
    ) -> Result<MeshClient, ClientError> {
        Self::join_with(dir, ticket, opts, Net::Normal).await
    }

    pub async fn open(dir: &Path, opts: ClientOptions) -> Result<MeshClient, ClientError> {
        Self::open_with(dir, opts, Net::Normal).await
    }

    #[cfg(feature = "test-hooks")]
    #[doc(hidden)]
    pub async fn join_for_test(
        dir: &Path,
        ticket: &str,
        opts: ClientOptions,
    ) -> Result<MeshClient, ClientError> {
        Self::join_with(dir, ticket, opts, Net::LoopbackForTest).await
    }

    #[cfg(feature = "test-hooks")]
    #[doc(hidden)]
    pub async fn open_for_test(dir: &Path, opts: ClientOptions) -> Result<MeshClient, ClientError> {
        Self::open_with(dir, opts, Net::LoopbackForTest).await
    }

    async fn join_with(
        dir: &Path,
        ticket: &str,
        opts: ClientOptions,
        net: Net,
    ) -> Result<MeshClient, ClientError> {
        let ticket = InviteTicket::from_text(ticket).map_err(|_| ClientError::InvalidTicket)?;
        if ticket.role != Role::Client {
            return Err(ClientError::InvalidTicket);
        }
        std::fs::create_dir_all(dir).map_err(ClientError::io)?;
        let lock = lock_dir(dir)?;
        if read_genesis(dir).map_err(ClientError::node)?.is_some() {
            return Err(ClientError::AlreadyJoined);
        }
        let node = Node::join(node_config(dir, &opts, net), ticket)
            .await
            .map_err(ClientError::join)?;
        Ok(Self::start(node, &opts, lock).await)
    }

    async fn open_with(
        dir: &Path,
        opts: ClientOptions,
        net: Net,
    ) -> Result<MeshClient, ClientError> {
        let joined = || {
            dir.join(KEY_FILE).is_file()
                && matches!(read_genesis(dir), Ok(Some(_)))
                && matches!(read_own_role(dir), Ok(Some(Role::Client)))
        };
        if !joined() {
            return Err(ClientError::NotJoined);
        }
        let lock = lock_dir(dir)?;
        let node = Node::open(node_config(dir, &opts, net))
            .await
            .map_err(ClientError::node)?;
        Ok(Self::start(node, &opts, lock).await)
    }

    async fn start(node: Node, opts: &ClientOptions, lock: File) -> MeshClient {
        let handle = node.handle();
        let shared = Arc::new(Shared::new());
        let rx = Receivers::new(&handle);
        shared.refresh_manifests(&handle).await;
        let task = tokio::spawn(events::run(handle.clone(), shared.clone(), rx));
        MeshClient {
            owned: Some(Owned {
                fwd: RemoteForwarder::new(handle),
                node,
                task,
                lock,
                rt: Handle::current(),
            }),
            shared,
            request_timeout: opts.request_timeout,
        }
    }

    pub async fn request(
        &self,
        service: &str,
        req: Request<Bytes>,
    ) -> Result<Response<Bytes>, ClientError> {
        self.check_removed()?;
        let path_ok = req
            .uri()
            .path_and_query()
            .is_some_and(|p| p.as_str().starts_with('/'));
        if !path_ok {
            return Ok(local(StatusCode::BAD_REQUEST));
        }
        if req.body().len() > MAX_BODY {
            return Ok(local(StatusCode::PAYLOAD_TOO_LARGE));
        }
        let sent = self.fwd().forward(service, req, ATTEMPT_SLACK);
        match tokio::time::timeout(self.request_timeout, sent).await {
            Err(_) => Err(ClientError::Timeout),
            Ok(Ok(resp)) => Ok(resp),
            Ok(Err(ForwardError::Unframeable(e))) => Ok(local(e.status())),
            Ok(Err(ForwardError::Timeout(_))) => Err(ClientError::Timeout),
            Ok(Err(ForwardError::NoHost | ForwardError::NotDeployed)) => {
                self.check_removed()?;
                Err(ClientError::NoHost)
            }
            Ok(Err(e)) => Err(ClientError::Internal(e.to_string())),
        }
    }

    pub fn status(&self) -> ClientStatus {
        let handle = self.node().handle();
        ClientStatus {
            mesh: hex::encode(self.node().mesh().0),
            id: hex::encode(self.node().node_id().0),
            online_hosts: events::online_hosts(&handle),
            first_sync_done: self.node().first_sync_complete(),
            removed: self.shared.is_removed(&handle),
        }
    }

    pub fn members(&self) -> Vec<Member> {
        self.node()
            .members()
            .into_iter()
            .map(|m| {
                let (name, platform) = m.info.map(|i| (i.name, i.platform)).unwrap_or_default();
                Member {
                    id: m.id,
                    name,
                    role: m.role,
                    platform,
                    online: m.online,
                    rtt_ms: m.rtt_ms,
                }
            })
            .collect()
    }

    pub fn services(&self) -> Vec<ServiceInfo> {
        let handle = self.node().handle();
        self.shared
            .manifests()
            .iter()
            .map(|m| ServiceInfo {
                name: m.name.clone(),
                kind: match m.kind {
                    ServiceKind::Wasm { .. } => "wasm",
                    ServiceKind::Static { .. } => "static",
                }
                .into(),
                hosts: placed_hosts(m, &handle)
                    .into_iter()
                    .map(|id| hex::encode(id.0))
                    .collect(),
            })
            .collect()
    }

    pub fn subscribe(&self) -> tokio::sync::broadcast::Receiver<ClientEvent> {
        self.shared.subscribe()
    }

    pub async fn invite(&self, role: Role, ttl: Duration) -> Result<String, ClientError> {
        self.check_removed()?;
        let ticket = self
            .node()
            .invite(role, ttl)
            .await
            .map_err(ClientError::node)?;
        Ok(ticket.to_text())
    }

    pub async fn remove(&self, id: NodeId) -> Result<(), ClientError> {
        self.check_removed()?;
        self.node().remove(id).await.map_err(ClientError::node)
    }

    pub async fn shutdown(mut self) {
        if let Some(owned) = self.owned.take() {
            owned.teardown().await;
        }
    }

    fn owned(&self) -> &Owned {
        self.owned.as_ref().expect("client not shut down")
    }

    fn node(&self) -> &Node {
        &self.owned().node
    }

    fn fwd(&self) -> &RemoteForwarder {
        &self.owned().fwd
    }

    #[cfg(feature = "test-hooks")]
    #[doc(hidden)]
    pub fn try_first(&self, ids: Vec<NodeId>) {
        self.fwd().try_first(ids);
    }

    #[cfg(feature = "test-hooks")]
    #[doc(hidden)]
    pub fn attempts(&self) -> u64 {
        self.fwd().attempts()
    }

    fn check_removed(&self) -> Result<(), ClientError> {
        if self.shared.is_removed(&self.node().handle()) {
            Err(ClientError::Removed)
        } else {
            Ok(())
        }
    }
}

fn node_config(dir: &Path, opts: &ClientOptions, net: Net) -> NodeConfig {
    let mut cfg = NodeConfig::new(dir, opts.name.clone());
    cfg.platform = opts.platform.clone();
    match net {
        Net::Normal => {}
        #[cfg(feature = "test-hooks")]
        Net::LoopbackForTest => {
            cfg.relay = mesh_core::RelayChoice::Disabled;
            cfg.discovery = false;
            cfg.bind_addr = Some(std::net::SocketAddr::from(([127, 0, 0, 1], 0)));
            cfg.timings = mesh_core::Timings::fast_for_tests();
        }
    }
    cfg
}

fn lock_dir(dir: &Path) -> Result<File, ClientError> {
    let file = OpenOptions::new()
        .create(true)
        .truncate(false)
        .write(true)
        .open(dir.join(LOCK_FILE))
        .map_err(ClientError::io)?;
    match file.try_lock() {
        Ok(()) => Ok(file),
        Err(TryLockError::WouldBlock) => Err(ClientError::AlreadyOpen),
        Err(TryLockError::Error(e)) => Err(ClientError::io(e)),
    }
}

fn local(code: StatusCode) -> Response<Bytes> {
    let mut resp = Response::new(Bytes::from(code.canonical_reason().unwrap_or("")));
    *resp.status_mut() = code;
    resp.headers_mut().insert(
        header::CONTENT_TYPE,
        HeaderValue::from_static("text/plain; charset=utf-8"),
    );
    resp
}
