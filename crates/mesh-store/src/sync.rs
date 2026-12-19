use crate::apply::{Acceptor, Pipeline, vv_get, vv_set};
use crate::error::StoreError;
use crate::tables::{self, META, OPS, OpRow, VV, meta};
use crate::{Store, keys, meta_u64};
use mesh_hlc::WallClock;
use mesh_proto::{NodeId, Scope, SignedOp, VersionVector};
use redb::{ReadableDatabase, ReadableTable};
use serde::{Deserialize, Serialize};

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum SyncItem {
    Op(SignedOp),
    Covered { origin: NodeId, upto: u64 },
}

impl<W: WallClock> Store<W> {
    pub fn version_vector(&self) -> Result<VersionVector, StoreError> {
        let tx = self.db.begin_read()?;
        let vv = tx.open_table(VV)?;
        let mut out = VersionVector::default();
        for row in vv.iter()? {
            let (k, v) = row?;
            let origin = keys::split_origin_key("vv", k.value())?;
            out.set(origin, keys::read_u64_value("vv", v.value())?);
        }
        Ok(out)
    }

    pub fn diff_since(
        &self,
        theirs: &VersionVector,
        limit: usize,
    ) -> Result<Vec<SyncItem>, StoreError> {
        self.diff_since_scoped(theirs, limit, &Scope::Full)
    }

    pub fn diff_since_scoped(
        &self,
        theirs: &VersionVector,
        limit: usize,
        scope: &Scope,
    ) -> Result<Vec<SyncItem>, StoreError> {
        let mut items = Vec::new();
        if limit == 0 {
            return Ok(items);
        }
        let budget = limit.saturating_mul(4);
        let mut walked = 0usize;
        let tx = self.db.begin_read()?;
        let vv = tx.open_table(VV)?;
        let ops = tx.open_table(OPS)?;
        for row in vv.iter()? {
            let (k, v) = row?;
            let origin = keys::split_origin_key("vv", k.value())?;
            let ours = keys::read_u64_value("vv", v.value())?;
            let have = theirs.get(&origin);
            if ours <= have {
                continue;
            }
            let mut expected = have + 1;
            let lo = keys::op_key(&origin, expected);
            let hi = keys::op_key(&origin, ours);
            for r in ops.range(lo.as_slice()..=hi.as_slice())? {
                let (ok, ov) = r?;
                let (_, seq) = keys::split_op_key("ops", ok.value())?;
                let row: OpRow = tables::decode("ops", ov.value())?;
                walked += 1;
                if !scope.admits(row.op.body.payload.ns()) {
                    if walked >= budget {
                        items.push(SyncItem::Covered { origin, upto: seq });
                        return Ok(items);
                    }
                    continue;
                }
                if seq > expected {
                    items.push(SyncItem::Covered {
                        origin,
                        upto: seq - 1,
                    });
                    if items.len() >= limit {
                        return Ok(items);
                    }
                }
                items.push(SyncItem::Op(row.op));
                if items.len() >= limit || walked >= budget {
                    return Ok(items);
                }
                expected = seq + 1;
            }
            if expected <= ours {
                items.push(SyncItem::Covered { origin, upto: ours });
                if items.len() >= limit {
                    return Ok(items);
                }
            }
        }
        Ok(items)
    }

    pub fn apply_covered(
        &self,
        origin: NodeId,
        upto: u64,
        advertised: u64,
        acc: &dyn Acceptor,
    ) -> Result<(), StoreError> {
        if upto > advertised {
            tracing::warn!(
                origin = %origin.short(),
                upto,
                advertised,
                "ignoring a Covered marker above the sender's advertised version vector"
            );
            return Ok(());
        }
        if origin == self.node && upto > u64::MAX / 2 {
            tracing::warn!(
                upto,
                "ignoring a Covered marker for this node's own origin above u64::MAX / 2"
            );
            return Ok(());
        }
        let mut clock = self.lock_clock();
        let tx = self.db.begin_write()?;
        if upto <= vv_get(&tx, &origin)? {
            tx.abort()?;
            return Ok(());
        }
        vv_set(&tx, &origin, upto)?;
        if origin == self.node {
            let mut m = tx.open_table(META)?;
            let next = crate::meta_u64_req(&m, meta::NEXT_SEQ)?;
            if upto >= next {
                let new = upto
                    .checked_add(1)
                    .ok_or_else(|| StoreError::corrupt("meta", "next_seq overflow"))?;
                m.insert(meta::NEXT_SEQ.as_bytes(), keys::u64_value(new).as_slice())?;
            }
        }
        let changes = {
            let mut p = Pipeline::new(&tx, &mut clock, acc, self.mesh, self.node);
            p.drain(origin)?;
            p.changes
        };
        tx.commit()?;
        self.publish(changes);
        Ok(())
    }

    pub fn mark_full_sync(&self, synced_self_seq: u64) -> Result<(), StoreError> {
        let clock = self.lock_clock();
        let now = clock.wall().now_ms();
        let tx = self.db.begin_write()?;
        {
            let mut m = tx.open_table(META)?;
            let last_used = crate::meta_u64_req(&m, meta::NEXT_SEQ)?.saturating_sub(1);
            let old = meta_u64(&m, meta::SYNCED_SELF_SEQ)?.unwrap_or(0);
            let seq = synced_self_seq.min(last_used).max(old);
            m.insert(
                meta::LAST_FULL_SYNC_MS.as_bytes(),
                keys::u64_value(now).as_slice(),
            )?;
            m.insert(
                meta::SYNCED_SELF_SEQ.as_bytes(),
                keys::u64_value(seq).as_slice(),
            )?;
        }
        tx.commit()?;
        Ok(())
    }

    pub fn inherit_full_sync(&self, at_ms: u64) -> Result<(), StoreError> {
        let clock = self.lock_clock();
        let latest_stale = clock
            .wall()
            .now_ms()
            .saturating_sub(crate::STALE_MS)
            .saturating_sub(1);
        let tx = self.db.begin_write()?;
        {
            let mut m = tx.open_table(META)?;
            if meta_u64(&m, meta::LAST_FULL_SYNC_MS)?.is_none() {
                m.insert(
                    meta::LAST_FULL_SYNC_MS.as_bytes(),
                    keys::u64_value(at_ms.min(latest_stale)).as_slice(),
                )?;
            }
        }
        tx.commit()?;
        Ok(())
    }

    pub fn taint_full_sync(&self, at_ms: u64) -> Result<(), StoreError> {
        let clock = self.lock_clock();
        let latest_stale = clock
            .wall()
            .now_ms()
            .saturating_sub(crate::STALE_MS)
            .saturating_sub(1);
        let tx = self.db.begin_write()?;
        {
            let mut m = tx.open_table(META)?;
            let t = at_ms.min(latest_stale);
            let t = meta_u64(&m, meta::LAST_FULL_SYNC_MS)?.map_or(t, |cur| cur.min(t));
            m.insert(
                meta::LAST_FULL_SYNC_MS.as_bytes(),
                keys::u64_value(t).as_slice(),
            )?;
        }
        tx.commit()?;
        Ok(())
    }

    pub fn refresh_full_sync_time(&self) -> Result<(), StoreError> {
        let clock = self.lock_clock();
        let now = clock.wall().now_ms();
        let tx = self.db.begin_write()?;
        {
            let mut m = tx.open_table(META)?;
            m.insert(
                meta::LAST_FULL_SYNC_MS.as_bytes(),
                keys::u64_value(now).as_slice(),
            )?;
        }
        tx.commit()?;
        Ok(())
    }

    pub fn last_full_sync_ms(&self) -> Result<Option<u64>, StoreError> {
        let tx = self.db.begin_read()?;
        let m = tx.open_table(META)?;
        meta_u64(&m, meta::LAST_FULL_SYNC_MS)
    }

    pub fn next_seq(&self) -> Result<u64, StoreError> {
        let tx = self.db.begin_read()?;
        let m = tx.open_table(META)?;
        crate::meta_u64_req(&m, meta::NEXT_SEQ)
    }

    pub fn synced_self_seq(&self) -> Result<Option<u64>, StoreError> {
        let tx = self.db.begin_read()?;
        let m = tx.open_table(META)?;
        meta_u64(&m, meta::SYNCED_SELF_SEQ)
    }

    #[cfg(any(test, feature = "test-hooks"))]
    #[doc(hidden)]
    pub fn __test_drop_op(&self, origin: NodeId, seq: u64) -> Result<(), StoreError> {
        let _clock = self.lock_clock();
        let tx = self.db.begin_write()?;
        {
            let mut ops = tx.open_table(OPS)?;
            ops.remove(keys::op_key(&origin, seq).as_slice())?;
        }
        tx.commit()?;
        Ok(())
    }

    #[cfg(any(test, feature = "test-hooks"))]
    #[doc(hidden)]
    pub fn __test_set_meta_u64(&self, name: &str, v: u64) -> Result<(), StoreError> {
        let _clock = self.lock_clock();
        let tx = self.db.begin_write()?;
        {
            let mut m = tx.open_table(META)?;
            m.insert(name.as_bytes(), keys::u64_value(v).as_slice())?;
        }
        tx.commit()?;
        Ok(())
    }
}
