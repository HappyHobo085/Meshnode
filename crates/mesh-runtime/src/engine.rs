use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Condvar, Mutex, MutexGuard, PoisonError};
use std::time::Duration;

use wasmtime::{Config, Engine, Strategy};

use crate::RuntimeError;

pub(crate) const EPOCH_TICK: Duration = Duration::from_millis(10);

const COMPACT_GUARD: u64 = 64 << 10;
const COMPACT_GROWTH: u64 = 16 << 20;

pub(crate) fn new_engine(compact: bool) -> Result<Engine, RuntimeError> {
    let mut cfg = Config::new();
    cfg.strategy(Strategy::Cranelift);
    cfg.epoch_interruption(true);
    if compact {
        cfg.memory_reservation(0)
            .memory_may_move(true)
            .memory_reservation_for_growth(COMPACT_GROWTH)
            .memory_guard_size(COMPACT_GUARD);
    }
    Engine::new(&cfg).map_err(|e| RuntimeError::Compile(format!("create engine: {e:#}")))
}

pub(crate) struct EpochTicker {
    ctl: Arc<Ctl>,
}

struct Ctl {
    state: Mutex<TickState>,
    wake: Condvar,
    ticks: AtomicU64,
}

#[derive(Default)]
struct TickState {
    busy: usize,
    stop: bool,
}

impl Ctl {
    fn lock(&self) -> MutexGuard<'_, TickState> {
        self.state.lock().unwrap_or_else(PoisonError::into_inner)
    }
}

impl EpochTicker {
    pub(crate) fn start(engine: &Engine) -> Result<Self, RuntimeError> {
        let ctl = Arc::new(Ctl {
            state: Mutex::default(),
            wake: Condvar::new(),
            ticks: AtomicU64::new(0),
        });
        let thread_ctl = ctl.clone();
        let engine = engine.weak();
        std::thread::Builder::new()
            .name("mesh-runtime-epoch".into())
            .spawn(move || {
                let ctl = thread_ctl;
                loop {
                    {
                        let mut st = ctl.lock();
                        while st.busy == 0 && !st.stop {
                            st = ctl.wake.wait(st).unwrap_or_else(PoisonError::into_inner);
                        }
                        if st.stop {
                            break;
                        }
                    }
                    std::thread::sleep(EPOCH_TICK);
                    let Some(engine) = engine.upgrade() else {
                        break;
                    };
                    engine.increment_epoch();
                    ctl.ticks.fetch_add(1, Ordering::Relaxed);
                }
            })
            .map_err(|e| RuntimeError::Compile(format!("start epoch ticker: {e}")))?;
        Ok(EpochTicker { ctl })
    }

    pub(crate) fn handle(&self) -> TickerHandle {
        TickerHandle(self.ctl.clone())
    }
}

impl Drop for EpochTicker {
    fn drop(&mut self) {
        self.ctl.lock().stop = true;
        self.ctl.wake.notify_all();
    }
}

#[derive(Clone)]
pub(crate) struct TickerHandle(Arc<Ctl>);

impl TickerHandle {
    pub(crate) fn busy(&self) -> Busy {
        let mut st = self.0.lock();
        st.busy += 1;
        if st.busy == 1 {
            self.0.wake.notify_all();
        }
        Busy(self.0.clone())
    }

    #[cfg(any(test, feature = "test-hooks"))]
    pub(crate) fn ticks(&self) -> u64 {
        self.0.ticks.load(Ordering::Relaxed)
    }
}

pub(crate) struct Busy(Arc<Ctl>);

impl Drop for Busy {
    fn drop(&mut self) {
        self.0.lock().busy -= 1;
    }
}
