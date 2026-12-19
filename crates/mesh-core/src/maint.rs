use std::sync::atomic::Ordering;
use std::time::Duration;

use tokio::time::{Instant, MissedTickBehavior, interval_at};
use tracing::{debug, warn};

use crate::error::NodeError;
use crate::node::{Inner, NodeStatus, join_err, lock};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MaintJob {
    RetryPending,
    Compact,
    Gc,
    PruneInvites,
}

pub(crate) async fn run_job(inner: &Inner, job: MaintJob) -> Result<(), NodeError> {
    let store = &inner.store;
    match job {
        MaintJob::RetryPending => {
            let acc = inner.acc.clone();
            store
                .call_raw(move |s| s.retry_pending(&*acc))
                .await
                .map(drop)
        }
        MaintJob::Compact => store.call_raw(|s| s.compact()).await.map(drop),
        MaintJob::Gc => store.call_raw(|s| s.gc()).await.map(drop),
        MaintJob::PruneInvites => {
            let invites = inner.invites.clone();
            let now = inner.cfg.wall.now_ms();
            tokio::task::spawn_blocking(move || lock(&invites).prune(now))
                .await
                .map_err(join_err)?
        }
    }
}

fn rebootstrapping(inner: &Inner) -> bool {
    matches!(*inner.status.borrow(), NodeStatus::Rebootstrapping { .. })
        || inner.serve_paused.load(Ordering::SeqCst)
}

pub(crate) async fn run(inner: std::sync::Arc<Inner>) {
    let t = &inner.cfg.timings;
    let start = Instant::now();
    let timer = |every: Duration| {
        let every = every.max(Duration::from_millis(1));
        let mut tm = interval_at(start + every, every);
        tm.set_missed_tick_behavior(MissedTickBehavior::Delay);
        tm
    };
    let mut retry = timer(t.retry_pending);
    let mut compact = timer(t.compact);
    let mut gc = timer(t.gc);
    let mut prune = timer(t.invite_prune);
    loop {
        let job = tokio::select! {
            _ = inner.cancel.cancelled() => return,
            _ = retry.tick() => MaintJob::RetryPending,
            _ = compact.tick() => MaintJob::Compact,
            _ = gc.tick() => MaintJob::Gc,
            _ = prune.tick() => MaintJob::PruneInvites,
        };
        if matches!(job, MaintJob::Compact | MaintJob::Gc) && rebootstrapping(&inner) {
            debug!(?job, "skipped: store is being re-bootstrapped");
            continue;
        }
        if let Err(e) = run_job(&inner, job).await {
            warn!(?job, error = %e, "maintenance job failed");
        }
    }
}
