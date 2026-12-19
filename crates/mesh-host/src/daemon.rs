use std::future::Future;
use std::io;
use std::net::SocketAddr;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, MutexGuard, Weak};
use std::time::Duration;

use async_trait::async_trait;
use mesh_admin::{
    Access, AdminBackend, AdminError, AdminRequest, AdminResponse, AdminServer, DaemonState,
    Endpoint, ErrorCode, InProcessAdmin, RequestIo, connect_raw, endpoint_for,
};
use mesh_core::local::read_genesis;
use mesh_core::{Node, NodeConfig, NodeError, NodeHandle, NodeStatus, Timings, WakeOutcome};
use mesh_gateway::{Forwarder, Gateway, GatewayConfig, GatewayError, HttpFwdHandler, HttpFwdSlot};
use mesh_proto::{ALPN_HTTPFWD, InviteTicket};
use mesh_services::{LocalStatus, Services, ServicesConfig, ServicesError};
use tokio::sync::{RwLock, RwLockReadGuard};
use tokio::time::{Instant, sleep, timeout};
use tracing::{error, info, warn};

use crate::config::{CONFIG_FILE, ConfigError, HostConfig};
use crate::lock::{DataLock, LOCK_FILE, LockError};
use crate::options::HostOptions;
use crate::paths::{self, logs_dir, tmp_dir};
use crate::power::{CATCH_UP_AFTER, Periodic, Power, PowerState, WakeReason, saver_paused};

mod requests;

use requests::Fail;

const SHUTDOWN_LIMIT: Duration = Duration::from_secs(20);
const ADMIN_STOP: Duration = Duration::from_secs(3);
const GATEWAY_STOP: Duration = Duration::from_secs(6);
const SERVICES_RELEASE: Duration = Duration::from_secs(3);
const SERVICES_STOP: Duration = Duration::from_secs(3);
const WAKE_LIMIT: Duration = Duration::from_secs(10);
const POLICY_SAVE: Duration = Duration::from_secs(3);
const KEPT_ON_RESET: [&str; 4] = [CONFIG_FILE, "logs", "admin.sock", LOCK_FILE];

#[derive(Debug, thiserror::Error)]
pub enum DaemonError {
    #[error("another meshd is already running for {}", .0.display())]
    AlreadyRunning(PathBuf),
    #[error(transparent)]
    Config(#[from] ConfigError),
    #[error("data directory {}: {source}", .path.display())]
    DataDir { path: PathBuf, source: io::Error },
    #[error("cannot start the node: {0}")]
    Node(#[from] NodeError),
    #[error("cannot start the services: {0}")]
    Services(#[from] ServicesError),
    #[error("cannot start the gateway: {0}")]
    Gateway(#[from] GatewayError),
    #[error("cannot serve the admin API: {0}")]
    Admin(#[from] AdminError),
}

impl DaemonError {
    pub fn is_incompatible(&self) -> bool {
        matches!(
            self,
            DaemonError::Node(NodeError::Incompatible { .. })
                | DaemonError::Config(ConfigError::Parse { .. } | ConfigError::Invalid { .. })
        )
    }
}

pub fn record_start_failure(data_dir: &Path, err: &DaemonError) {
    let r = if err.is_incompatible() {
        paths::write_start_error(data_dir, &err.to_string())
    } else {
        paths::clear_start_error(data_dir)
    };
    if let Err(e) = r {
        warn!("cannot update {}: {e}", paths::START_ERROR_FILE);
    }
}

#[derive(Clone, Default)]
struct StartOptions {
    timings: Timings,
    bind_addr: Option<SocketAddr>,
    host: HostOptions,
    #[cfg(feature = "test-hooks")]
    deployer: Option<mesh_services::DeployerTimings>,
    #[cfg(feature = "test-hooks")]
    wall: Option<mesh_core::DynClock>,
}

#[cfg(feature = "test-hooks")]
#[derive(Clone)]
pub struct TestOptions {
    pub timings: Timings,
    pub bind_addr: Option<SocketAddr>,
    pub deployer: mesh_services::DeployerTimings,
    pub host: HostOptions,
    pub wall: Option<mesh_core::DynClock>,
}

#[cfg(feature = "test-hooks")]
impl TestOptions {
    pub fn fast() -> TestOptions {
        TestOptions {
            timings: Timings::fast_for_tests(),
            bind_addr: Some(SocketAddr::from(([127, 0, 0, 1], 0))),
            deployer: mesh_services::DeployerTimings {
                rescan_every: Duration::from_secs(2),
                retry_min: Duration::from_millis(200),
                retry_max: Duration::from_secs(1),
            },
            host: HostOptions::default(),
            wall: None,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct HostStatus {
    pub state: DaemonState,
    pub node_id: Option<String>,
    pub mesh_name: Option<String>,
    pub services_hosted: u32,
    pub peers_online: u32,
    pub gateway_ports: Vec<u16>,
}

pub struct Daemon {
    inner: Arc<Inner>,
}

struct Inner {
    _lock: DataLock,
    data_dir: PathBuf,
    endpoint: Endpoint,
    opts: StartOptions,
    cfg: tokio::sync::Mutex<HostConfig>,
    transition: tokio::sync::Mutex<()>,
    run: RwLock<Option<Running>>,
    handle: Mutex<Option<NodeHandle>>,
    gateway_addrs: Mutex<Vec<(SocketAddr, Option<String>)>>,
    admin: Mutex<Option<AdminServer>>,
    rt: tokio::runtime::Handle,
    power: Arc<Power>,
    periodic_wake_s: u32,
    policy_save: Mutex<Option<tokio::task::JoinHandle<()>>>,
}

impl Drop for Inner {
    fn drop(&mut self) {
        self.power.close();
    }
}

struct Running {
    node: Node,
    services: Arc<Services>,
    gateway: Option<Gateway>,
    slot: HttpFwdSlot,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Stopped {
    Clean,
    ServicesInUse,
    Busy,
}

enum How {
    Open,
    Create,
    Join(InviteTicket),
}

fn lock<T>(m: &Mutex<T>) -> MutexGuard<'_, T> {
    m.lock().unwrap_or_else(|e| e.into_inner())
}

impl Daemon {
    pub async fn start(data_dir: PathBuf, cfg: HostConfig) -> Result<Daemon, DaemonError> {
        Self::start_opts(data_dir, cfg, HostOptions::default()).await
    }

    pub async fn start_opts(
        data_dir: PathBuf,
        cfg: HostConfig,
        host: HostOptions,
    ) -> Result<Daemon, DaemonError> {
        let opts = StartOptions {
            host,
            ..StartOptions::default()
        };
        Self::start_inner(data_dir, cfg, opts).await
    }

    #[cfg(feature = "test-hooks")]
    pub async fn start_with(
        data_dir: PathBuf,
        cfg: HostConfig,
        test: TestOptions,
    ) -> Result<Daemon, DaemonError> {
        let opts = StartOptions {
            timings: test.timings,
            bind_addr: test.bind_addr,
            host: test.host,
            deployer: Some(test.deployer),
            wall: test.wall,
        };
        Self::start_inner(data_dir, cfg, opts).await
    }

    async fn start_inner(
        data_dir: PathBuf,
        cfg: HostConfig,
        opts: StartOptions,
    ) -> Result<Daemon, DaemonError> {
        let r = Self::start_serving(data_dir.clone(), cfg, opts).await;
        match &r {
            Ok(_) => {
                if let Err(e) = paths::clear_start_error(&data_dir) {
                    warn!("cannot remove {}: {e}", paths::START_ERROR_FILE);
                }
            }
            Err(e) => record_start_failure(&data_dir, e),
        }
        r
    }

    async fn start_serving(
        data_dir: PathBuf,
        cfg: HostConfig,
        opts: StartOptions,
    ) -> Result<Daemon, DaemonError> {
        cfg.validate()?;
        std::fs::create_dir_all(&data_dir).map_err(|e| dir_error(&data_dir, e))?;
        let data_lock = DataLock::acquire(&data_dir).map_err(|e| match e {
            LockError::Held(_) => DaemonError::AlreadyRunning(data_dir.clone()),
            LockError::Io { path, source } => DaemonError::DataDir { path, source },
        })?;
        let endpoint = endpoint_for(&data_dir);
        if served(&endpoint).await {
            return Err(DaemonError::AlreadyRunning(data_dir));
        }
        prepare_dirs(&data_dir).map_err(|e| dir_error(&data_dir, e))?;
        if !data_dir.join(CONFIG_FILE).exists() {
            cfg.save(&data_dir)?;
        }
        let access = access_for(&cfg);
        let initialised = read_genesis(&data_dir)?.is_some();
        let rt = tokio::runtime::Handle::current();
        let power_state = PowerState {
            policy: cfg.android.power,
            charging: false,
            screen_on: true,
        };
        let power = Arc::new(Power::new(opts.host.power.clone(), rt.clone(), power_state));
        let inner = Arc::new(Inner {
            _lock: data_lock,
            data_dir,
            endpoint,
            opts,
            cfg: tokio::sync::Mutex::new(cfg.clone()),
            transition: tokio::sync::Mutex::new(()),
            run: RwLock::new(None),
            handle: Mutex::new(None),
            gateway_addrs: Mutex::new(Vec::new()),
            admin: Mutex::new(None),
            rt,
            power,
            periodic_wake_s: cfg.android.periodic_wake_s,
            policy_save: Mutex::new(None),
        });
        if initialised {
            let gateway = inner.start_node(&cfg, How::Open).await?;
            if let Some(e) = gateway {
                inner.stop_node(Instant::now() + SHUTDOWN_LIMIT).await;
                return Err(e.into());
            }
        }
        if inner.opts.host.admin_socket {
            let backend = Arc::new(Backend(Arc::downgrade(&inner)));
            match AdminServer::bind(&inner.endpoint, access, backend) {
                Ok(server) => *lock(&inner.admin) = Some(server),
                Err(e) => {
                    inner.stop_node(Instant::now() + SHUTDOWN_LIMIT).await;
                    return Err(match e {
                        AdminError::InUse(_) => DaemonError::AlreadyRunning(inner.data_dir.clone()),
                        e => e.into(),
                    });
                }
            }
        }
        inner.power.apply_standing();
        info!(
            data = %inner.data_dir.display(),
            endpoint = %inner.endpoint,
            state = %Backend::state_of(&inner),
            "meshd started"
        );
        Ok(Daemon { inner })
    }

    pub fn endpoint(&self) -> &Endpoint {
        &self.inner.endpoint
    }

    pub fn gateway_addr(&self) -> Option<SocketAddr> {
        lock(&self.inner.gateway_addrs).first().map(|(a, _)| *a)
    }

    pub async fn run_until(self, shutdown: impl Future<Output = ()>) {
        shutdown.await;
        self.shutdown().await;
    }

    pub async fn shutdown(self) {
        let deadline = Instant::now() + SHUTDOWN_LIMIT;
        let inner = self.inner;
        let server = lock(&inner.admin).take();
        if let Some(server) = server
            && timeout(ADMIN_STOP, server.shutdown()).await.is_err()
        {
            warn!("the admin server did not stop in time");
        }
        let left = deadline.saturating_duration_since(Instant::now());
        let _t = match timeout(left, inner.transition.lock()).await {
            Ok(t) => Some(t),
            Err(_) => {
                warn!("an Init or Join did not end in time; stopping anyway");
                None
            }
        };
        inner.stop_node(deadline).await;
        inner.power.close();
        let save = lock(&inner.policy_save).take();
        if let Some(save) = save
            && timeout(POLICY_SAVE, save).await.is_err()
        {
            warn!("the power policy was not saved in time");
        }
        info!("meshd stopped");
    }

    pub async fn wake(&self, reason: WakeReason) -> WakeOutcome {
        let inner = &self.inner;
        let run = inner.run.read().await;
        let Some(run) = run.as_ref() else {
            return WakeOutcome {
                peers: 0,
                rounds_completed: 0,
                timed_out: false,
            };
        };
        if reason == WakeReason::Alarm {
            inner.power.alarm(inner.periodic_wake_s);
        }
        let _lock = inner.power.catch_up_lock();
        let outcome = run.node.wake(WAKE_LIMIT).await;
        info!(?reason, ?outcome, "wake");
        outcome
    }

    pub fn network_changed(&self) {
        self.inner.with_node(|_, run| run.node.network_change());
    }

    pub fn set_power(&self, state: PowerState) {
        let old = self.inner.power.set_state(state);
        self.inner.with_node(Inner::apply_power);
        if old.policy != state.policy {
            self.inner.save_policy();
        }
    }

    pub fn power_state(&self) -> PowerState {
        self.inner.power.state()
    }

    pub fn in_process_admin(&self) -> InProcessAdmin {
        InProcessAdmin::new(Arc::new(Backend(Arc::downgrade(&self.inner))))
    }

    pub fn status(&self) -> HostStatus {
        let inner = &*self.inner;
        let run = inner.run.try_read().ok();
        let cfg = inner.cfg.try_lock().ok();
        let running = run.as_deref().and_then(Option::as_ref);
        let s = self.status_info(running, cfg.as_deref());
        let hosted = running.map_or(0, |r| {
            let all = r.services.services();
            all.iter()
                .filter(|s| matches!(s.local, LocalStatus::Ready { .. }))
                .count() as u32
        });
        let main = s
            .gateway
            .as_deref()
            .and_then(|a| a.parse::<SocketAddr>().ok())
            .map(|a| a.port());
        HostStatus {
            state: s.state,
            node_id: s.node_id.map(|id| hex::encode(id.0)),
            mesh_name: s.mesh_id.map(|id| hex::encode(id.0)),
            services_hosted: hosted,
            peers_online: s.members_online.saturating_sub(1),
            gateway_ports: main
                .into_iter()
                .chain(s.ports.iter().map(|p| p.0))
                .collect(),
        }
    }

    #[cfg(feature = "test-hooks")]
    pub fn requests_in_flight(&self) -> u32 {
        self.inner.power.in_flight()
    }

    #[cfg(feature = "test-hooks")]
    pub fn node_handle_for_test(&self) -> Option<NodeHandle> {
        lock(&self.inner.handle).clone()
    }

    #[cfg(feature = "test-hooks")]
    pub async fn network_changes_for_test(&self) -> u64 {
        let run = self.inner.run.read().await;
        run.as_ref()
            .map_or(0, |r| r.node.network_changes_for_test())
    }

    #[cfg(feature = "test-hooks")]
    pub async fn httpfwd_served_for_test(&self) -> u64 {
        let run = self.inner.run.read().await;
        run.as_ref().map_or(0, |r| r.slot.served())
    }
}

pub fn wipe_identity(dir: &Path) -> io::Result<()> {
    requests::wipe(dir)
}

fn dir_error(path: &Path, source: io::Error) -> DaemonError {
    DaemonError::DataDir {
        path: path.to_path_buf(),
        source,
    }
}

fn prepare_dirs(data: &Path) -> io::Result<()> {
    std::fs::create_dir_all(logs_dir(data))?;
    let tmp = tmp_dir(data);
    match std::fs::remove_dir_all(&tmp) {
        Err(e) if e.kind() != io::ErrorKind::NotFound => {
            warn!("cannot clean {}: {e}", tmp.display());
        }
        _ => {}
    }
    std::fs::create_dir_all(&tmp)
}

async fn served(endpoint: &Endpoint) -> bool {
    matches!(
        connect_raw(endpoint).await,
        Ok(_) | Err(AdminError::Untrusted { .. } | AdminError::Busy)
    )
}

fn access_for(cfg: &HostConfig) -> Access {
    #[cfg(windows)]
    {
        match &cfg.admin.windows_user_sid {
            Some(sid) => Access::WindowsUser { sid: sid.clone() },
            None => Access::CurrentUserOnly,
        }
    }
    #[cfg(target_os = "macos")]
    {
        let _ = cfg;
        if unsafe { libc::geteuid() } == 0 {
            Access::UnixGroup {
                group: "admin".into(),
            }
        } else {
            Access::CurrentUserOnly
        }
    }
    #[cfg(all(unix, not(target_os = "macos")))]
    {
        let _ = cfg;
        if current_user_name().as_deref() == Some("meshnode") {
            Access::UnixGroup {
                group: "meshnode".into(),
            }
        } else {
            Access::CurrentUserOnly
        }
    }
}

#[cfg(all(unix, not(target_os = "macos")))]
fn current_user_name() -> Option<String> {
    let mut pwd: libc::passwd = unsafe { std::mem::zeroed() };
    let mut buf = vec![0 as libc::c_char; 4096];
    let mut result: *mut libc::passwd = std::ptr::null_mut();
    let rc = unsafe {
        libc::getpwuid_r(
            libc::geteuid(),
            &mut pwd,
            buf.as_mut_ptr(),
            buf.len(),
            &mut result,
        )
    };
    if rc != 0 || result.is_null() || pwd.pw_name.is_null() {
        return None;
    }
    let name = unsafe { std::ffi::CStr::from_ptr(pwd.pw_name) };
    Some(name.to_string_lossy().into_owned())
}

impl Inner {
    async fn start_node(
        &self,
        cfg: &HostConfig,
        how: How,
    ) -> Result<Option<GatewayError>, DaemonError> {
        let (handler, slot) = HttpFwdHandler::new();
        if self.power.has_sink() {
            let power = self.power.clone();
            slot.set_activity(Arc::new(move |a| power.activity(a)));
        }
        let power_state = self.power.state();
        slot.set_paused(saver_paused(&power_state));
        let mut nc = NodeConfig::new(&self.data_dir, cfg.name.clone());
        nc.tags = cfg.tags.clone();
        nc.relay = cfg.relay_choice();
        nc.discovery = cfg.discovery;
        nc.bind_addr = self.opts.bind_addr;
        nc.timings = self.opts.timings.clone();
        nc.catch_up_on_incoming_after = self.catch_up_after(&power_state);
        nc.product_version = self.opts.host.product_version.clone();
        if self.power.has_sink() {
            let power = self.power.clone();
            nc.on_catch_up = Some(Arc::new(move || Box::new(power.catch_up_lock())));
        }
        #[cfg(feature = "test-hooks")]
        if let Some(wall) = &self.opts.wall {
            nc.wall = Arc::new(wall.clone());
        }
        nc.extra_protocols
            .push((ALPN_HTTPFWD.to_vec(), Arc::new(handler)));
        let node = match how {
            How::Open => Node::open(nc).await,
            How::Create => Node::create_mesh(nc).await,
            How::Join(ticket) => Node::join(nc, ticket).await,
        }?;
        let services = match self.start_services(&node, cfg).await {
            Ok(s) => Arc::new(s),
            Err(e) => {
                node.shutdown().await;
                return Err(e.into());
            }
        };
        slot.attach(&services);
        let forwarder = Forwarder::new(node.handle(), services.clone());
        let gw_cfg = GatewayConfig {
            listen: cfg.gateway.listen,
            ports: cfg.gateway.ports.clone(),
        };
        let (gateway, failed) =
            match Gateway::start(gw_cfg, forwarder, node.handle(), services.clone()).await {
                Ok(g) => (Some(g), None),
                Err(e) => {
                    error!("{e}");
                    (None, Some(e))
                }
            };
        let addrs = gateway.as_ref().map(Gateway::local_addrs);
        let handle = node.handle();
        let mut run = self.run.write().await;
        let running = Running {
            node,
            services,
            gateway,
            slot,
        };
        self.apply_power(&running);
        *run = Some(running);
        *lock(&self.gateway_addrs) = addrs.unwrap_or_default();
        *lock(&self.handle) = Some(handle);
        Ok(failed)
    }

    async fn start_services(
        &self,
        node: &Node,
        cfg: &HostConfig,
    ) -> Result<Services, ServicesError> {
        let sc = ServicesConfig {
            max_memory_mb: cfg.services.max_memory_mb,
            ..ServicesConfig::default()
        };
        #[cfg(feature = "test-hooks")]
        if let Some(t) = self.opts.deployer {
            return Services::start_with_timings(node, sc, t).await;
        }
        Services::start(node, sc).await
    }

    async fn stop_node(&self, deadline: Instant) -> Stopped {
        let left = deadline.saturating_duration_since(Instant::now());
        let Ok(mut run) = timeout(left, self.run.write()).await else {
            error!("the node is still in use; it cannot be stopped in time");
            return Stopped::Busy;
        };
        lock(&self.handle).take();
        lock(&self.gateway_addrs).clear();
        let running = run.take();
        drop(run);
        let Some(running) = running else {
            return Stopped::Clean;
        };
        let Running {
            node,
            services,
            gateway,
            slot,
        } = running;
        if let Some(g) = gateway
            && timeout(GATEWAY_STOP, g.shutdown()).await.is_err()
        {
            warn!("the gateway did not stop in time");
        }
        slot.detach();
        let released = match release(services, Instant::now() + SERVICES_RELEASE).await {
            Some(s) => {
                if timeout(SERVICES_STOP, s.shutdown()).await.is_err() {
                    warn!("the services did not stop in time");
                }
                Stopped::Clean
            }
            None => {
                error!("the services are still in use; stopping the node without them");
                Stopped::ServicesInUse
            }
        };
        let left = deadline.saturating_duration_since(Instant::now());
        if timeout(left, node.shutdown()).await.is_err() {
            error!("the node did not stop in time");
            return Stopped::Busy;
        }
        released
    }

    fn catch_up_after(&self, state: &PowerState) -> Option<Duration> {
        (self.opts.host.periodic == Periodic::Driven && !saver_paused(state))
            .then_some(CATCH_UP_AFTER)
    }

    fn apply_power(&self, run: &Running) {
        let state = self.power.state();
        run.slot.set_paused(saver_paused(&state));
        run.node
            .set_catch_up_on_incoming(self.catch_up_after(&state));
    }

    fn with_node(self: &Arc<Self>, f: impl FnOnce(&Inner, &Running) + Send + 'static) {
        if let Ok(run) = self.run.try_read() {
            if let Some(run) = run.as_ref() {
                let _rt = self.rt.enter();
                f(self, run);
            }
            return;
        }
        let me = Arc::downgrade(self);
        self.rt.spawn(async move {
            if let Some(inner) = me.upgrade()
                && let Some(run) = inner.run.read().await.as_ref()
            {
                f(&inner, run);
            }
        });
    }

    fn save_policy(self: &Arc<Self>) {
        let me = Arc::downgrade(self);
        let task = self.rt.spawn(async move {
            let Some(inner) = me.upgrade() else { return };
            let mut cfg = inner.cfg.lock().await;
            let policy = inner.power.state().policy;
            if cfg.android.power == policy {
                return;
            }
            let mut new = cfg.clone();
            new.android.power = policy;
            match requests::save_config(&new, &inner.data_dir).await {
                Ok(()) => *cfg = new,
                Err(e) => warn!("cannot save the power policy: {e}"),
            }
        });
        *lock(&self.policy_save) = Some(task);
    }

    fn running_or<'a>(
        &self,
        guard: RwLockReadGuard<'a, Option<Running>>,
    ) -> Result<RwLockReadGuard<'a, Running>, Fail> {
        RwLockReadGuard::try_map(guard, Option::as_ref)
            .map_err(|_| Fail(ErrorCode::NotRunning, "the node is not running".into()))
    }
}

async fn release(mut services: Arc<Services>, until: Instant) -> Option<Services> {
    loop {
        match Arc::try_unwrap(services) {
            Ok(s) => return Some(s),
            Err(s) if Instant::now() < until => {
                services = s;
                sleep(Duration::from_millis(20)).await;
            }
            Err(_) => return None,
        }
    }
}

struct Backend(Weak<Inner>);

impl Backend {
    fn state_of(inner: &Inner) -> DaemonState {
        match lock(&inner.handle).as_ref().map(NodeHandle::status) {
            None => DaemonState::Uninitialised,
            Some(NodeStatus::Running) => DaemonState::Running,
            Some(NodeStatus::Rebootstrapping { .. }) => DaemonState::Rebootstrapping,
            Some(NodeStatus::Removed { .. } | NodeStatus::RefusedAsRemoved { .. }) => {
                DaemonState::Removed
            }
        }
    }
}

#[async_trait]
impl AdminBackend for Backend {
    fn state(&self) -> DaemonState {
        self.0
            .upgrade()
            .map_or(DaemonState::Uninitialised, |i| Backend::state_of(&i))
    }

    async fn handle(&self, req: AdminRequest, io: &mut RequestIo<'_>) -> AdminResponse {
        match self.0.upgrade() {
            Some(inner) => Daemon { inner }.handle(req, io).await,
            None => AdminResponse::error(ErrorCode::NotRunning, mesh_admin::DAEMON_STOPPING),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn reset_refused_while_the_node_is_busy() {
        let dir = tempfile::tempdir().unwrap();
        let cfg = HostConfig {
            relay: "disabled".into(),
            discovery: false,
            ..HostConfig::default()
        };
        let daemon = Daemon::start(dir.path().to_path_buf(), cfg).await.unwrap();
        let inner = daemon.inner.clone();
        let marker = dir.path().join("keep-me");
        std::fs::write(&marker, b"x").unwrap();
        {
            let _busy = inner.run.read().await;
            let soon = Instant::now() + Duration::from_millis(200);
            assert_eq!(inner.stop_node(soon).await, Stopped::Busy);
            let soon = Instant::now() + Duration::from_millis(200);
            match daemon.reset_identity_by(soon).await {
                AdminResponse::Error { message, .. } => {
                    assert!(message.contains("reset refused"), "{message}")
                }
                other => panic!("expected a refusal, got {other:?}"),
            }
            assert!(marker.exists(), "the data directory was wiped");
        }
        let soon = Instant::now() + Duration::from_secs(5);
        assert_eq!(daemon.reset_identity_by(soon).await, AdminResponse::Ok);
        assert!(!marker.exists());
        daemon.shutdown().await;
    }
}
