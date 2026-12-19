use std::collections::BTreeMap;
use std::future::Future;
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::path::{Path, PathBuf};
#[cfg(feature = "test-hooks")]
use std::sync::atomic::AtomicBool;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex, MutexGuard, OnceLock};
use std::time::{Duration, Instant};

use futures_util::{FutureExt, StreamExt};
use mesh_admin::{
    AdminRequest, AdminResponse, DaemonState, DeployOpts, ErrorCode, FileMeta, InProcessAdmin,
};
use mesh_host::logging::LoggingGuard;
use mesh_host::{
    Daemon, DaemonError, HostConfig, HostOptions, HostStatus, Periodic, PowerPolicy, PowerState,
    WakeLockSink, WakeReason,
};
use tracing::{error, info, warn};

const WORKER_THREADS: usize = 2;
const RELEASE_POLL: Duration = Duration::from_millis(20);
const RELEASE_WARN: Duration = Duration::from_secs(15);

#[derive(Debug, thiserror::Error, uniffi::Error)]
#[uniffi(flat_error)]
pub enum FfiError {
    #[error("the Android context is not initialised (call MeshNative.initAndroid first)")]
    NotInitialised,
    #[error("already running: {message}")]
    AlreadyRunning { message: String },
    #[error("cannot start the host: {message}")]
    Start { message: String },
    #[error("{message}")]
    Incompatible { message: String },
    #[error("the host is not running")]
    NotRunning,
    #[error("invalid bytes: {message}")]
    Decode { message: String },
    #[error("{message}")]
    Panic { message: String },
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, uniffi::Enum, serde::Serialize)]
pub enum FfiState {
    Stopped,
    Uninitialised,
    Running,
    Removed,
    Rebootstrapping,
}

#[derive(Clone, Debug, PartialEq, Eq, uniffi::Record, serde::Serialize)]
pub struct FfiStatus {
    pub state: FfiState,
    pub node_id: Option<String>,
    pub mesh_name: Option<String>,
    pub services_hosted: u32,
    pub peers_online: u32,
    pub gateway_ports: Vec<u16>,
    pub last_error: Option<String>,
    pub power_policy: Option<FfiPowerPolicy>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, uniffi::Enum)]
pub enum FfiWakeReason {
    Alarm,
    Network,
    Boot,
    Incoming,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, uniffi::Enum, serde::Serialize)]
pub enum FfiPowerPolicy {
    Balanced,
    AlwaysOn,
    Saver,
}

#[derive(Clone, Debug, PartialEq, Eq, uniffi::Record)]
pub struct FfiFile {
    pub path: String,
    pub data: Vec<u8>,
}

#[uniffi::export(with_foreign)]
pub trait FfiWakeLockSink: Send + Sync {
    fn acquire(&self, tag: String, max_ms: u64);
    fn release(&self, tag: String);
}

#[uniffi::export(with_foreign)]
pub trait FfiServiceControl: Send + Sync {
    fn start_service(&self);
    fn stop_service(&self);
}

#[uniffi::export(with_foreign)]
pub trait FfiLineSink: Send + Sync {
    fn line(&self, line: String) -> bool;
    fn end(&self, response: Vec<u8>);
}

#[derive(Default)]
struct SinkSlot(Mutex<SinkSt>);

#[derive(Default)]
struct SinkSt {
    sink: Option<Arc<dyn FfiWakeLockSink>>,
    held: BTreeMap<String, Option<Instant>>,
}

fn remaining_ms(deadline: Option<Instant>, now: Instant) -> u64 {
    match deadline {
        None => u64::MAX,
        Some(d) => {
            let ms = d.saturating_duration_since(now).as_millis();
            u64::try_from(ms).unwrap_or(u64::MAX - 1).max(1)
        }
    }
}

impl SinkSlot {
    fn set(&self, sink: Arc<dyn FfiWakeLockSink>) {
        let mut st = lock(&self.0);
        if let Some(old) = &st.sink {
            if Arc::ptr_eq(old, &sink) {
                return;
            }
            for tag in st.held.keys() {
                old.release(tag.clone());
            }
        }
        let now = Instant::now();
        for (tag, deadline) in &st.held {
            sink.acquire(tag.clone(), remaining_ms(*deadline, now));
        }
        st.sink = Some(sink);
    }
}

impl WakeLockSink for SinkSlot {
    fn acquire(&self, tag: &str, max_ms: u64) {
        let mut st = lock(&self.0);
        let deadline = if max_ms == u64::MAX {
            None
        } else {
            Instant::now().checked_add(Duration::from_millis(max_ms))
        };
        st.held.insert(tag.to_owned(), deadline);
        if let Some(sink) = &st.sink {
            sink.acquire(tag.to_owned(), max_ms);
        }
    }

    fn release(&self, tag: &str) {
        let mut st = lock(&self.0);
        st.held.remove(tag);
        if let Some(sink) = &st.sink {
            sink.release(tag.to_owned());
        }
    }
}

struct Running {
    daemon: Arc<Daemon>,
    data_dir: PathBuf,
}

struct Host {
    rt: tokio::runtime::Runtime,
    daemon: tokio::sync::Mutex<Option<Running>>,
    live: Mutex<Option<Arc<Daemon>>>,
    live_stops: AtomicU64,
    last_error: Mutex<Option<String>>,
    stops: tokio::sync::watch::Sender<u64>,
    power: Mutex<Option<PlatformPower>>,
    sink: Arc<SinkSlot>,
    control: Mutex<Option<Arc<dyn FfiServiceControl>>>,
    log: Mutex<Option<LoggingGuard>>,
    #[cfg(feature = "test-hooks")]
    test: TestHooks,
}

#[cfg(feature = "test-hooks")]
#[derive(Default)]
struct TestHooks {
    starts: AtomicU64,
    panic_next: AtomicBool,
    pause_next: AtomicBool,
    paused: tokio::sync::Notify,
    resume: tokio::sync::Notify,
}

static HOST: OnceLock<Host> = OnceLock::new();

fn host() -> &'static Host {
    HOST.get_or_init(|| Host {
        rt: tokio::runtime::Builder::new_multi_thread()
            .worker_threads(WORKER_THREADS)
            .thread_name("meshnode")
            .enable_all()
            .build()
            .expect("cannot build the host runtime"),
        daemon: tokio::sync::Mutex::new(None),
        live: Mutex::new(None),
        live_stops: AtomicU64::new(0),
        last_error: Mutex::new(None),
        stops: tokio::sync::watch::Sender::new(0),
        power: Mutex::new(None),
        sink: Arc::new(SinkSlot::default()),
        control: Mutex::new(None),
        log: Mutex::new(None),
        #[cfg(feature = "test-hooks")]
        test: TestHooks::default(),
    })
}

fn lock<T>(m: &Mutex<T>) -> MutexGuard<'_, T> {
    m.lock().unwrap_or_else(|e| e.into_inner())
}

fn panic_message(p: &(dyn std::any::Any + Send)) -> String {
    if let Some(s) = p.downcast_ref::<&str>() {
        (*s).to_owned()
    } else if let Some(s) = p.downcast_ref::<String>() {
        s.clone()
    } else {
        "unknown panic".to_owned()
    }
}

fn record_panic(what: &str, msg: &str) -> String {
    let msg = format!("{what} panicked: {msg}");
    error!("{msg}");
    if let Some(h) = HOST.get() {
        *lock(&h.last_error) = Some(msg.clone());
    }
    msg
}

async fn on_host<F, Fut, T>(make: F) -> Result<T, String>
where
    F: FnOnce(&'static Host) -> Fut,
    Fut: Future<Output = T> + Send + 'static,
    T: Send + 'static,
{
    let task = catch_unwind(AssertUnwindSafe(|| {
        let h = host();
        h.rt.spawn(AssertUnwindSafe(make(h)).catch_unwind())
    }))
    .map_err(|p| panic_message(&*p))?;
    match task.await {
        Ok(Ok(v)) => Ok(v),
        Ok(Err(p)) => Err(panic_message(&*p)),
        Err(e) => Err(e.to_string()),
    }
}

fn guarded<T>(what: &str, f: impl FnOnce() -> T, fallback: impl FnOnce(String) -> T) -> T {
    match catch_unwind(AssertUnwindSafe(f)) {
        Ok(v) => v,
        Err(p) => fallback(record_panic(what, &panic_message(&*p))),
    }
}

fn panicked<T>(what: &str) -> impl FnOnce(String) -> Result<T, FfiError> + '_ {
    move |msg| {
        Err(FfiError::Panic {
            message: record_panic(what, &msg),
        })
    }
}

impl Host {
    fn status(&self) -> FfiStatus {
        let live = lock(&self.live).clone();
        let last_error = lock(&self.last_error).clone();
        match live {
            Some(d) => status_of(d.status(), d.power_state().policy, last_error),
            None => stopped(last_error),
        }
    }

    fn admin(&self) -> Result<InProcessAdmin, FfiError> {
        lock(&self.live)
            .as_ref()
            .map(|d| d.in_process_admin())
            .ok_or(FfiError::NotRunning)
    }

    fn init_logging(&self, dir: &Path, level: &str) {
        if cfg!(feature = "test-hooks") {
            return;
        }
        let mut log = lock(&self.log);
        if log.is_none() {
            #[cfg(target_os = "android")]
            let extra = crate::android::log_layer();
            #[cfg(not(target_os = "android"))]
            let extra = None;
            *log = Some(mesh_host::logging::init_with(dir, level, extra));
        }
    }

    async fn start(&'static self, data_dir: String, stops: u64) -> Result<FfiStatus, FfiError> {
        #[cfg(target_os = "android")]
        if !crate::android::initialised() {
            return Err(FfiError::NotInitialised);
        }
        let dir = PathBuf::from(data_dir);
        let mut slot = self.daemon.lock().await;
        if let Some(run) = slot.as_ref() {
            if run.data_dir != dir {
                return Err(FfiError::AlreadyRunning {
                    message: format!("the host runs with {}", run.data_dir.display()),
                });
            }
            return Ok(self.status());
        }
        if *self.stops.borrow() != stops {
            info!("a stop was asked for after this start: not starting");
            return Ok(self.status());
        }
        let daemon = match self.start_daemon(&dir).await {
            Ok(d) => Arc::new(d),
            Err(e) => {
                warn!("cannot start the host: {e}");
                *lock(&self.last_error) = Some(e.to_string());
                return Err(e);
            }
        };
        if *self.stops.borrow() != stops {
            info!("a stop was asked for while starting: stopping again");
            shutdown(daemon).await;
            return Ok(self.status());
        }
        let published = catch_unwind(AssertUnwindSafe(|| {
            #[cfg(feature = "test-hooks")]
            if self.test.panic_next.swap(false, Ordering::SeqCst) {
                panic!("test panic in start");
            }
            let power = lock(&self.power);
            if let Some(reported) = *power {
                daemon.set_power(reported.with_policy(daemon.power_state().policy));
            }
            let mut live = lock(&self.live);
            *live = Some(daemon.clone());
            self.live_stops.store(stops, Ordering::SeqCst);
        }));
        if let Err(p) = published {
            *lock(&self.live) = None;
            shutdown(daemon).await;
            std::panic::resume_unwind(p);
        }
        *slot = Some(Running {
            daemon,
            data_dir: dir,
        });
        *lock(&self.last_error) = None;
        drop(slot);
        let st = self.status();
        info!(state = ?st.state, "host started");
        Ok(st)
    }

    async fn start_daemon(&self, dir: &Path) -> Result<Daemon, FfiError> {
        let cfg = HostConfig::load_or_default(dir).map_err(|e| {
            let e = DaemonError::from(e);
            mesh_host::record_start_failure(dir, &e);
            start_error(e)
        })?;
        self.init_logging(dir, &cfg.log_level);
        let sink: Arc<dyn WakeLockSink> = self.sink.clone();
        let opts = HostOptions {
            admin_socket: false,
            periodic: Periodic::Driven,
            power: Some(sink),
            product_version: env!("CARGO_PKG_VERSION").into(),
        };
        let daemon = Daemon::start_opts(dir.to_owned(), cfg, opts)
            .await
            .map_err(start_error)?;
        #[cfg(feature = "test-hooks")]
        self.test.starts.fetch_add(1, Ordering::SeqCst);
        #[cfg(feature = "test-hooks")]
        if self.test.pause_next.swap(false, Ordering::SeqCst) {
            self.test.paused.notify_one();
            self.test.resume.notified().await;
        }
        Ok(daemon)
    }

    async fn stop(&'static self) {
        let mut slot = self.daemon.lock().await;
        let Some(run) = slot.take() else { return };
        *lock(&self.live) = None;
        shutdown(run.daemon).await;
        info!("host stopped");
    }
}

async fn shutdown(mut daemon: Arc<Daemon>) {
    let mut waited = Duration::ZERO;
    loop {
        match Arc::try_unwrap(daemon) {
            Ok(d) => return d.shutdown().await,
            Err(shared) => {
                daemon = shared;
                if waited == RELEASE_WARN {
                    warn!("stop is still waiting for a wake to end");
                }
                tokio::time::sleep(RELEASE_POLL).await;
                waited += RELEASE_POLL;
            }
        }
    }
}

fn stopped(last_error: Option<String>) -> FfiStatus {
    FfiStatus {
        state: FfiState::Stopped,
        node_id: None,
        mesh_name: None,
        services_hosted: 0,
        peers_online: 0,
        gateway_ports: Vec::new(),
        last_error,
        power_policy: None,
    }
}

fn status_of(s: HostStatus, policy: PowerPolicy, last_error: Option<String>) -> FfiStatus {
    FfiStatus {
        state: match s.state {
            DaemonState::Uninitialised => FfiState::Uninitialised,
            DaemonState::Running => FfiState::Running,
            DaemonState::Removed => FfiState::Removed,
            DaemonState::Rebootstrapping => FfiState::Rebootstrapping,
        },
        node_id: s.node_id,
        mesh_name: s.mesh_name,
        services_hosted: s.services_hosted,
        peers_online: s.peers_online,
        gateway_ports: s.gateway_ports,
        last_error,
        power_policy: Some(policy.into()),
    }
}

impl From<FfiWakeReason> for WakeReason {
    fn from(r: FfiWakeReason) -> Self {
        match r {
            FfiWakeReason::Alarm => WakeReason::Alarm,
            FfiWakeReason::Network => WakeReason::Network,
            FfiWakeReason::Boot => WakeReason::Boot,
            FfiWakeReason::Incoming => WakeReason::Incoming,
        }
    }
}

impl From<PowerPolicy> for FfiPowerPolicy {
    fn from(p: PowerPolicy) -> Self {
        match p {
            PowerPolicy::Balanced => FfiPowerPolicy::Balanced,
            PowerPolicy::AlwaysOn => FfiPowerPolicy::AlwaysOn,
            PowerPolicy::Saver => FfiPowerPolicy::Saver,
        }
    }
}

impl From<FfiPowerPolicy> for PowerPolicy {
    fn from(p: FfiPowerPolicy) -> Self {
        match p {
            FfiPowerPolicy::Balanced => PowerPolicy::Balanced,
            FfiPowerPolicy::AlwaysOn => PowerPolicy::AlwaysOn,
            FfiPowerPolicy::Saver => PowerPolicy::Saver,
        }
    }
}

fn start_error(e: DaemonError) -> FfiError {
    match e {
        DaemonError::AlreadyRunning(_) => FfiError::AlreadyRunning {
            message: e.to_string(),
        },
        e if e.is_incompatible() => FfiError::Incompatible {
            message: e.to_string(),
        },
        e => FfiError::Start {
            message: e.to_string(),
        },
    }
}

fn decode<T: serde::de::DeserializeOwned>(bytes: &[u8]) -> Result<T, FfiError> {
    postcard::from_bytes(bytes).map_err(|e| FfiError::Decode {
        message: e.to_string(),
    })
}

fn encode(resp: &AdminResponse) -> Result<Vec<u8>, FfiError> {
    postcard::to_allocvec(resp).map_err(|e| FfiError::Decode {
        message: format!("cannot encode the response: {e}"),
    })
}

#[uniffi::export]
pub async fn start(data_dir: String) -> Result<FfiStatus, FfiError> {
    on_host(move |h| {
        let stops = *h.stops.borrow();
        h.start(data_dir, stops)
    })
    .await
    .unwrap_or_else(panicked("start"))
}

#[uniffi::export]
pub async fn stop() {
    let r = on_host(|h| {
        h.stops.send_modify(|n| *n += 1);
        h.stop()
    })
    .await;
    if let Err(msg) = r {
        record_panic("stop", &msg);
    }
}

#[uniffi::export]
pub fn status() -> FfiStatus {
    guarded("status", || host().status(), |msg| stopped(Some(msg)))
}

#[uniffi::export]
pub async fn wake(reason: FfiWakeReason) {
    let r = on_host(move |h| {
        let daemon = lock(&h.live).clone();
        async move {
            if let Some(d) = daemon {
                d.wake(reason.into()).await;
            }
        }
    })
    .await;
    if let Err(msg) = r {
        record_panic("wake", &msg);
    }
}

#[uniffi::export]
pub fn network_changed() {
    guarded(
        "network_changed",
        || {
            if let Some(d) = lock(&host().live).clone() {
                d.network_changed();
            }
        },
        drop,
    )
}

#[derive(Clone, Copy, Debug)]
struct PlatformPower {
    charging: bool,
    screen_on: bool,
}

impl PlatformPower {
    fn with_policy(self, policy: PowerPolicy) -> PowerState {
        PowerState {
            policy,
            charging: self.charging,
            screen_on: self.screen_on,
        }
    }
}

#[uniffi::export]
pub fn set_power_state(charging: bool, screen_on: bool) {
    guarded(
        "set_power_state",
        || {
            let h = host();
            let reported = PlatformPower {
                charging,
                screen_on,
            };
            let mut power = lock(&h.power);
            *power = Some(reported);
            let daemon = lock(&h.live).clone();
            if let Some(d) = daemon {
                d.set_power(reported.with_policy(d.power_state().policy));
            }
        },
        drop,
    )
}

#[uniffi::export]
pub fn set_power_policy(policy: FfiPowerPolicy) -> Result<(), FfiError> {
    guarded(
        "set_power_policy",
        || {
            let h = host();
            let _power = lock(&h.power);
            let daemon = lock(&h.live).clone().ok_or(FfiError::NotRunning)?;
            let state = PowerState {
                policy: policy.into(),
                ..daemon.power_state()
            };
            daemon.set_power(state);
            Ok(())
        },
        |msg| Err(FfiError::Panic { message: msg }),
    )
}

#[uniffi::export]
pub fn set_wake_lock_sink(sink: Arc<dyn FfiWakeLockSink>) {
    guarded("set_wake_lock_sink", || host().sink.set(sink), drop)
}

#[uniffi::export]
pub fn set_service_control(ctl: Arc<dyn FfiServiceControl>) {
    guarded(
        "set_service_control",
        || *lock(&host().control) = Some(ctl),
        drop,
    )
}

pub fn service_control() -> Option<Arc<dyn FfiServiceControl>> {
    HOST.get().and_then(|h| lock(&h.control).clone())
}

pub fn in_process_admin() -> Option<InProcessAdmin> {
    catch_unwind(|| {
        let h = host();
        let current = *h.stops.borrow();
        let live = lock(&h.live);
        match live.as_ref() {
            Some(d) if h.live_stops.load(Ordering::SeqCst) == current => Some(d.in_process_admin()),
            _ => None,
        }
    })
    .ok()
    .flatten()
}

pub fn host_runtime() -> tokio::runtime::Handle {
    host().rt.handle().clone()
}

#[uniffi::export]
pub async fn admin(request: Vec<u8>) -> Result<Vec<u8>, FfiError> {
    on_host(|h| {
        let admin = h.admin();
        async move {
            let admin = admin?;
            let req: AdminRequest = decode(&request)?;
            encode(&admin.request(req).await)
        }
    })
    .await
    .unwrap_or_else(panicked("admin"))
}

#[uniffi::export]
pub async fn admin_deploy_static(
    name: String,
    opts: Vec<u8>,
    files: Vec<FfiFile>,
) -> Result<Vec<u8>, FfiError> {
    on_host(|h| {
        let admin = h.admin();
        async move {
            let admin = admin?;
            let opts: DeployOpts = decode(&opts)?;
            let files = files
                .into_iter()
                .map(|f| {
                    let meta = FileMeta {
                        path: f.path,
                        size: f.data.len() as u64,
                    };
                    (meta, f.data)
                })
                .collect();
            encode(&admin.deploy_static(name, opts, files).await)
        }
    })
    .await
    .unwrap_or_else(panicked("admin_deploy_static"))
}

#[uniffi::export]
pub fn admin_logs(request: Vec<u8>, sink: Arc<dyn FfiLineSink>) {
    let end_with = |sink: &dyn FfiLineSink, resp: AdminResponse| {
        if let Ok(bytes) = encode(&resp) {
            sink.end(bytes);
        }
    };
    let started = catch_unwind(AssertUnwindSafe(|| {
        let h = host();
        let mut stopping = h.stops.subscribe();
        let current = *stopping.borrow_and_update();
        let admin = {
            let live = lock(&h.live);
            match live.as_ref() {
                Some(d) if h.live_stops.load(Ordering::SeqCst) == current => d.in_process_admin(),
                _ => return Err((ErrorCode::NotRunning, FfiError::NotRunning.to_string())),
            }
        };
        let req: AdminRequest = match decode(&request) {
            Ok(r) => r,
            Err(e) => {
                return Err((ErrorCode::InvalidArgument, e.to_string()));
            }
        };
        let sink = sink.clone();
        h.rt.spawn(async move {
            let run = AssertUnwindSafe(async {
                let mut lines = std::pin::pin!(admin.logs_tail(req));
                loop {
                    tokio::select! {
                        next = lines.next() => match next {
                            Some(Ok(line)) => {
                                if !sink.line(line) {
                                    break AdminResponse::Ok;
                                }
                            }
                            Some(Err(resp)) => break resp,
                            None => break AdminResponse::Ok,
                        },
                        _ = stopping.changed() => {
                            break AdminResponse::error(ErrorCode::NotRunning, "the host stopped");
                        }
                    }
                }
            });
            let resp = match run.catch_unwind().await {
                Ok(resp) => resp,
                Err(p) => {
                    let msg = record_panic("admin_logs", &panic_message(&*p));
                    AdminResponse::error(ErrorCode::Internal, msg)
                }
            };
            let _ = catch_unwind(AssertUnwindSafe(|| end_with(&*sink, resp)));
        });
        Ok(())
    }));
    let resp = match started {
        Ok(Ok(())) => return,
        Ok(Err((code, msg))) => AdminResponse::error(code, msg),
        Err(p) => {
            let msg = record_panic("admin_logs", &panic_message(&*p));
            AdminResponse::error(ErrorCode::Internal, msg)
        }
    };
    let _ = catch_unwind(AssertUnwindSafe(|| end_with(&*sink, resp)));
}

#[cfg(feature = "test-hooks")]
pub fn starts_for_test() -> u64 {
    host().test.starts.load(Ordering::SeqCst)
}

#[cfg(feature = "test-hooks")]
pub fn panic_in_next_start_for_test() {
    host().test.panic_next.store(true, Ordering::SeqCst);
}

#[cfg(feature = "test-hooks")]
pub fn pause_next_start_for_test() {
    host().test.pause_next.store(true, Ordering::SeqCst);
}

#[cfg(feature = "test-hooks")]
pub async fn start_paused_for_test() {
    host().test.paused.notified().await;
}

#[cfg(feature = "test-hooks")]
pub fn resume_start_for_test() {
    host().test.resume.notify_one();
}

#[cfg(target_os = "android")]
pub(crate) fn record_error(msg: String) {
    error!("{msg}");
    *lock(&host().last_error) = Some(msg);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[derive(Default)]
    struct Rec(Mutex<Vec<(String, u64)>>);

    impl FfiWakeLockSink for Rec {
        fn acquire(&self, tag: String, max_ms: u64) {
            lock(&self.0).push((tag, max_ms));
        }
        fn release(&self, _tag: String) {}
    }

    #[test]
    fn a_new_sink_gets_the_time_left() {
        let slot = SinkSlot::default();
        slot.acquire("request", 60_000);
        slot.acquire("always", u64::MAX);
        slot.acquire("alarm", 0);
        std::thread::sleep(Duration::from_millis(20));
        let rec = Arc::new(Rec::default());
        slot.set(rec.clone());
        let got: BTreeMap<_, _> = lock(&rec.0).iter().cloned().collect();
        assert_eq!(got["always"], u64::MAX);
        assert_eq!(got["alarm"], 1, "expired: at least 1 ms");
        assert!((1..60_000).contains(&got["request"]), "{got:?}");
        assert!(got["request"] > 50_000, "{got:?}");
        let now = Instant::now();
        assert_eq!(remaining_ms(Some(now), now + Duration::from_secs(1)), 1);
        assert_eq!(remaining_ms(None, now), u64::MAX);
    }
}
