use crate::error::StoreError;
use crate::removal::is_cutoff_exempt;
use crate::tables::{
    self, META, OPS, OpRow, PENDING, PendingRow, REG, REMOVED, SET, SUPERSEDED, VV, meta,
};
use crate::{Store, keys, merge, meta_u64_req, read};
use mesh_hlc::{Clock, WallClock};
use mesh_proto::{MeshId, NodeId, OpBody, Payload, SignedOp};
use redb::{ReadableTable, WriteTransaction};

pub const PENDING_TTL_MS: u64 = 86_400_000;

pub(crate) const EVENT_CAPACITY: usize = 1024;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Verdict {
    Valid,
    UnknownOrigin,
}

pub trait Acceptor: Send + Sync {
    fn judge(&self, op: &OpBody, view: &ReadView<'_>) -> Verdict;
}

pub struct ReadView<'a> {
    tx: &'a WriteTransaction,
}

impl ReadView<'_> {
    pub fn get(&self, ns: &str, key: &str) -> Result<Option<Vec<u8>>, StoreError> {
        let reg = self.tx.open_table(REG)?;
        Ok(read::reg_entry_in(&reg, ns, key)?.and_then(|e| e.value))
    }

    pub fn set_contains(&self, ns: &str, set: &str, member: &[u8]) -> Result<bool, StoreError> {
        let table = self.tx.open_table(SET)?;
        read::set_contains_in(&table, ns, set, member)
    }

    pub fn set_members(
        &self,
        ns: &str,
        set: &str,
        start_after: Option<&[u8]>,
        limit: u32,
    ) -> Result<Vec<Vec<u8>>, StoreError> {
        let table = self.tx.open_table(SET)?;
        read::set_members_in(&table, ns, set, start_after, limit)
    }

    pub fn list_keys(
        &self,
        ns: &str,
        prefix: &str,
        start_after: Option<&str>,
        limit: u32,
    ) -> Result<Vec<String>, StoreError> {
        let reg = self.tx.open_table(REG)?;
        read::list_keys_in(&reg, ns, prefix, start_after, limit)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Outcome {
    Applied,
    Duplicate,
    Deferred(DeferReason),
    Ignored,
    Rejected(RejectReason),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DeferReason {
    Gap,
    UnknownOrigin,
    Skew,
}

impl DeferReason {
    pub(crate) fn code(self) -> u8 {
        match self {
            DeferReason::Gap => 0,
            DeferReason::UnknownOrigin => 1,
            DeferReason::Skew => 2,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RejectReason {
    BadSig,
    WrongMesh,
    Equivocation,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Change {
    pub ns: String,
    pub kind: ChangeKind,
    pub local: bool,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ChangeKind {
    Key(String),
    Set(String),
}

pub(crate) fn change_for(op: &OpBody, local: bool) -> Change {
    match &op.payload {
        Payload::Set { ns, key, .. } => Change {
            ns: ns.clone(),
            kind: ChangeKind::Key(key.clone()),
            local,
        },
        Payload::SetAdd { ns, set, .. } => Change {
            ns: ns.clone(),
            kind: ChangeKind::Set(set.clone()),
            local,
        },
    }
}

pub(crate) fn vv_get(tx: &WriteTransaction, origin: &NodeId) -> Result<u64, StoreError> {
    let vv = tx.open_table(VV)?;
    match vv.get(keys::origin_key(origin).as_slice())? {
        Some(g) => keys::read_u64_value("vv", g.value()),
        None => Ok(0),
    }
}

pub(crate) fn vv_set(tx: &WriteTransaction, origin: &NodeId, seq: u64) -> Result<(), StoreError> {
    let mut vv = tx.open_table(VV)?;
    vv.insert(
        keys::origin_key(origin).as_slice(),
        keys::u64_value(seq).as_slice(),
    )?;
    Ok(())
}

pub(crate) fn removed_get(
    tx: &WriteTransaction,
    origin: &NodeId,
) -> Result<Option<u64>, StoreError> {
    let removed = tx.open_table(REMOVED)?;
    match removed.get(keys::origin_key(origin).as_slice())? {
        Some(g) => keys::read_u64_value("removed", g.value()).map(Some),
        None => Ok(None),
    }
}

pub(crate) fn insert_op(
    tx: &WriteTransaction,
    op: &SignedOp,
    received_ms: u64,
    invalid: bool,
) -> Result<(), StoreError> {
    let row = OpRow {
        op: op.clone(),
        received_ms,
        invalid,
    };
    let mut ops = tx.open_table(OPS)?;
    ops.insert(
        keys::op_key(&op.body.origin, op.body.seq).as_slice(),
        tables::encode("ops", &row)?.as_slice(),
    )?;
    Ok(())
}

pub(crate) struct Pipeline<'a, W: WallClock> {
    tx: &'a WriteTransaction,
    clock: &'a mut Clock<W>,
    acc: &'a dyn Acceptor,
    mesh: MeshId,
    node: NodeId,
    now_ms: u64,
    pub(crate) changes: Vec<Change>,
    pub(crate) applied: usize,
}

impl<'a, W: WallClock> Pipeline<'a, W> {
    pub(crate) fn new(
        tx: &'a WriteTransaction,
        clock: &'a mut Clock<W>,
        acc: &'a dyn Acceptor,
        mesh: MeshId,
        node: NodeId,
    ) -> Self {
        let now_ms = clock.wall().now_ms();
        Pipeline {
            tx,
            clock,
            acc,
            mesh,
            node,
            now_ms,
            changes: Vec::new(),
            applied: 0,
        }
    }

    pub(crate) fn admit(&mut self, op: SignedOp) -> Result<Outcome, StoreError> {
        if op.body.mesh != self.mesh {
            return Ok(Outcome::Rejected(RejectReason::WrongMesh));
        }
        if op.verify().is_err() {
            return Ok(Outcome::Rejected(RejectReason::BadSig));
        }
        op.body.validate()?;

        let (origin, seq) = (op.body.origin, op.body.seq);
        if let Some(first) = self.stored_or_pending(&origin, seq)? {
            if first == op {
                return Ok(Outcome::Duplicate);
            }
            tracing::error!(
                origin = %origin.short(),
                seq,
                "equivocation: a different op with this (origin, seq) is already held; keeping the first"
            );
            return Ok(Outcome::Rejected(RejectReason::Equivocation));
        }

        let out = self.step(op, self.now_ms)?;
        if matches!(out, Outcome::Applied | Outcome::Ignored) {
            self.drain(origin)?;
        }
        Ok(out)
    }

    fn stored_or_pending(&self, origin: &NodeId, seq: u64) -> Result<Option<SignedOp>, StoreError> {
        let k = keys::op_key(origin, seq);
        {
            let ops = self.tx.open_table(OPS)?;
            if let Some(g) = ops.get(k.as_slice())? {
                return Ok(Some(tables::decode::<OpRow>("ops", g.value())?.op));
            }
        }
        let pending = self.tx.open_table(PENDING)?;
        match pending.get(k.as_slice())? {
            Some(g) => Ok(Some(tables::decode::<PendingRow>("pending", g.value())?.op)),
            None => Ok(None),
        }
    }

    fn step(&mut self, op: SignedOp, first_seen_ms: u64) -> Result<Outcome, StoreError> {
        let (origin, seq) = (op.body.origin, op.body.seq);
        let vv = vv_get(self.tx, &origin)?;
        if seq <= vv {
            return Ok(Outcome::Duplicate);
        }

        let own_replay = origin == self.node && op.body.hlc <= self.clock.last();
        if !own_replay && let Err(skew) = self.clock.observe(op.body.hlc) {
            tracing::debug!(origin = %origin.short(), seq, "deferring op: {skew}");
            return self.defer(op, DeferReason::Skew, first_seen_ms);
        }
        {
            let mut m = self.tx.open_table(META)?;
            m.insert(
                meta::LAST_HLC.as_bytes(),
                keys::u64_value(self.clock.last().as_u64()).as_slice(),
            )?;
        }

        if !is_cutoff_exempt(&op.body.payload)
            && removed_get(self.tx, &origin)?.is_some_and(|cutoff| seq > cutoff)
        {
            self.record(&op, true)?;
            self.tx.open_table(SUPERSEDED)?.insert(
                keys::op_key(&origin, seq).as_slice(),
                keys::u64_value(self.now_ms).as_slice(),
            )?;
            if seq == vv.saturating_add(1) {
                vv_set(self.tx, &origin, seq)?;
            }
            return Ok(Outcome::Ignored);
        }

        let verdict = self.acc.judge(&op.body, &ReadView { tx: self.tx });
        if verdict == Verdict::UnknownOrigin {
            return self.defer(op, DeferReason::UnknownOrigin, first_seen_ms);
        }

        if seq > vv.saturating_add(1) {
            return self.defer(op, DeferReason::Gap, first_seen_ms);
        }

        let changed = merge::merge_op(self.tx, &op, self.now_ms)?;
        self.record(&op, false)?;
        vv_set(self.tx, &origin, seq)?;
        if changed {
            self.changes.push(change_for(&op.body, false));
        }
        self.applied += 1;
        Ok(Outcome::Applied)
    }

    fn record(&mut self, op: &SignedOp, invalid: bool) -> Result<(), StoreError> {
        insert_op(self.tx, op, self.now_ms, invalid)?;
        self.raise_next_seq(op)
    }

    fn raise_next_seq(&mut self, op: &SignedOp) -> Result<(), StoreError> {
        if op.body.origin == self.node {
            let mut m = self.tx.open_table(META)?;
            if op.body.seq >= meta_u64_req(&m, meta::NEXT_SEQ)? {
                let next = op
                    .body
                    .seq
                    .checked_add(1)
                    .ok_or_else(|| StoreError::corrupt("meta", "next_seq overflow"))?;
                m.insert(meta::NEXT_SEQ.as_bytes(), keys::u64_value(next).as_slice())?;
            }
        }
        Ok(())
    }

    fn defer(
        &mut self,
        op: SignedOp,
        reason: DeferReason,
        first_seen_ms: u64,
    ) -> Result<Outcome, StoreError> {
        self.raise_next_seq(&op)?;
        let k = keys::op_key(&op.body.origin, op.body.seq);
        let row = PendingRow {
            op,
            reason: reason.code(),
            first_seen_ms,
        };
        let mut pending = self.tx.open_table(PENDING)?;
        pending.insert(k.as_slice(), tables::encode("pending", &row)?.as_slice())?;
        Ok(Outcome::Deferred(reason))
    }

    pub(crate) fn drain(&mut self, origin: NodeId) -> Result<(), StoreError> {
        let mut vv = vv_get(self.tx, &origin)?;
        self.drop_covered_pending(&origin, vv)?;
        while let Some(next) = vv.checked_add(1) {
            let k = keys::op_key(&origin, next);
            let stored = self.tx.open_table(OPS)?.get(k.as_slice())?.is_some();
            if stored {
                vv_set(self.tx, &origin, next)?;
                vv = next;
                continue;
            }
            let row = {
                let mut pending = self.tx.open_table(PENDING)?;
                let removed = pending.remove(k.as_slice())?;
                match removed {
                    Some(g) => tables::decode::<PendingRow>("pending", g.value())?,
                    None => break,
                }
            };
            match self.step(row.op, row.first_seen_ms)? {
                Outcome::Applied | Outcome::Ignored => vv = vv_get(self.tx, &origin)?,
                _ => break,
            }
        }
        Ok(())
    }

    fn drop_covered_pending(&mut self, origin: &NodeId, vv: u64) -> Result<(), StoreError> {
        if vv == 0 {
            return Ok(());
        }
        let (lo, hi) = (keys::op_key(origin, 0), keys::op_key(origin, vv));
        let mut pending = self.tx.open_table(PENDING)?;
        let covered: Vec<Vec<u8>> = pending
            .range::<&[u8]>(lo.as_slice()..=hi.as_slice())?
            .map(|item| item.map(|(k, _)| k.value().to_vec()))
            .collect::<Result<_, _>>()?;
        for k in covered {
            pending.remove(k.as_slice())?;
        }
        Ok(())
    }

    pub(crate) fn retry_all(&mut self) -> Result<(), StoreError> {
        let all: Vec<Vec<u8>> = {
            let pending = self.tx.open_table(PENDING)?;
            pending
                .iter()?
                .map(|item| item.map(|(k, _)| k.value().to_vec()))
                .collect::<Result<_, _>>()?
        };
        for k in all {
            let row = {
                let mut pending = self.tx.open_table(PENDING)?;
                let removed = pending.remove(k.as_slice())?;
                match removed {
                    Some(g) => tables::decode::<PendingRow>("pending", g.value())?,
                    None => continue,
                }
            };
            let (origin, seq) = (row.op.body.origin, row.op.body.seq);
            let age_ms = self.now_ms.saturating_sub(row.first_seen_ms);
            if age_ms > PENDING_TTL_MS {
                tracing::warn!(
                    origin = %origin.short(),
                    seq,
                    reason = row.reason,
                    age_ms,
                    "dropping pending op held for more than 24 h"
                );
                continue;
            }
            let out = self.step(row.op, row.first_seen_ms)?;
            if matches!(out, Outcome::Applied | Outcome::Ignored) {
                self.drain(origin)?;
            }
        }
        Ok(())
    }
}

impl<W: WallClock> Store<W> {
    pub fn apply(&self, op: SignedOp, acc: &dyn Acceptor) -> Result<Outcome, StoreError> {
        let mut clock = self.lock_clock();
        let tx = self.db.begin_write()?;
        let (out, changes) = {
            let mut p = Pipeline::new(&tx, &mut clock, acc, self.mesh, self.node);
            let out = p.admit(op)?;
            (out, p.changes)
        };
        if matches!(out, Outcome::Duplicate | Outcome::Rejected(_)) && changes.is_empty() {
            tx.abort()?;
        } else {
            tx.commit()?;
        }
        self.publish(changes);
        Ok(out)
    }

    pub fn apply_batch(
        &self,
        ops: Vec<SignedOp>,
        acc: &dyn Acceptor,
    ) -> Result<Vec<Outcome>, StoreError> {
        if ops.is_empty() {
            return Ok(Vec::new());
        }
        let mut clock = self.lock_clock();
        let tx = self.db.begin_write()?;
        let (outs, changes) = {
            let mut p = Pipeline::new(&tx, &mut clock, acc, self.mesh, self.node);
            let mut outs = Vec::with_capacity(ops.len());
            for op in ops {
                outs.push(p.admit(op)?);
            }
            (outs, p.changes)
        };
        let wrote = outs
            .iter()
            .any(|o| !matches!(o, Outcome::Duplicate | Outcome::Rejected(_)));
        if !wrote && changes.is_empty() {
            tx.abort()?;
        } else {
            tx.commit()?;
        }
        self.publish(changes);
        Ok(outs)
    }

    pub fn retry_pending(&self, acc: &dyn Acceptor) -> Result<usize, StoreError> {
        let mut clock = self.lock_clock();
        let tx = self.db.begin_write()?;
        let (applied, changes) = {
            let mut p = Pipeline::new(&tx, &mut clock, acc, self.mesh, self.node);
            p.retry_all()?;
            (p.applied, p.changes)
        };
        tx.commit()?;
        self.publish(changes);
        Ok(applied)
    }

    pub fn subscribe(&self) -> tokio::sync::broadcast::Receiver<Change> {
        self.events.subscribe()
    }

    pub(crate) fn publish(&self, changes: Vec<Change>) {
        for c in changes {
            let _ = self.events.send(c);
        }
    }

    #[cfg(any(test, feature = "test-hooks"))]
    #[doc(hidden)]
    pub fn vv_of(&self, origin: NodeId) -> Result<u64, StoreError> {
        use redb::ReadableDatabase;
        let tx = self.db.begin_read()?;
        let vv = tx.open_table(VV)?;
        match vv.get(keys::origin_key(&origin).as_slice())? {
            Some(g) => keys::read_u64_value("vv", g.value()),
            None => Ok(0),
        }
    }

    #[cfg(any(test, feature = "test-hooks"))]
    #[doc(hidden)]
    pub fn pending_len(&self) -> Result<u64, StoreError> {
        use redb::{ReadableDatabase, ReadableTableMetadata};
        let tx = self.db.begin_read()?;
        Ok(tx.open_table(PENDING)?.len()?)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use ed25519_dalek::SigningKey;
    use mesh_hlc::{Hlc, ManualClock};
    use redb::ReadableDatabase;

    struct All;
    impl Acceptor for All {
        fn judge(&self, _: &OpBody, _: &ReadView<'_>) -> Verdict {
            Verdict::Valid
        }
    }

    fn op(key: &SigningKey, seq: u64, k: &str) -> SignedOp {
        SignedOp::sign(
            OpBody {
                mesh: MeshId([7; 32]),
                origin: NodeId(key.verifying_key().to_bytes()),
                seq,
                hlc: Hlc::new(1_000 + seq, 0),
                payload: Payload::Set {
                    ns: "s".into(),
                    key: k.into(),
                    order: Vec::new(),
                    value: Some(vec![seq as u8]),
                },
            },
            key,
        )
    }

    #[test]
    fn ops_above_removal_cutoff_are_ignored_but_covered() {
        let dir = tempfile::tempdir().unwrap();
        let clock = ManualClock::new(10_000);
        let s = Store::open(
            &dir.path().join("b.redb"),
            MeshId([7; 32]),
            SigningKey::from_bytes(&[2; 32]),
            clock,
        )
        .unwrap();
        let x = SigningKey::from_bytes(&[1; 32]);
        let xid = NodeId(x.verifying_key().to_bytes());
        {
            let tx = s.db.begin_write().unwrap();
            tx.open_table(REMOVED)
                .unwrap()
                .insert(
                    keys::origin_key(&xid).as_slice(),
                    keys::u64_value(1).as_slice(),
                )
                .unwrap();
            tx.commit().unwrap();
        }
        assert_eq!(s.apply(op(&x, 3, "c"), &All).unwrap(), Outcome::Ignored);
        assert_eq!(s.vv_of(xid).unwrap(), 0);
        assert_eq!(s.apply(op(&x, 1, "a"), &All).unwrap(), Outcome::Applied);
        assert_eq!(s.vv_of(xid).unwrap(), 1);
        assert_eq!(s.apply(op(&x, 2, "b"), &All).unwrap(), Outcome::Ignored);
        assert_eq!(s.vv_of(xid).unwrap(), 3);
        assert_eq!(s.get("s", "a").unwrap(), Some(vec![1]));
        assert_eq!(s.get("s", "b").unwrap(), None);
        assert_eq!(s.get("s", "c").unwrap(), None);
        assert_eq!(s.apply(op(&x, 3, "c"), &All).unwrap(), Outcome::Duplicate);
        let tx = s.db.begin_read().unwrap();
        let ops = tx.open_table(OPS).unwrap();
        for (seq, invalid) in [(1, false), (2, true), (3, true)] {
            let g = ops
                .get(keys::op_key(&xid, seq).as_slice())
                .unwrap()
                .unwrap();
            let row: OpRow = tables::decode("ops", g.value()).unwrap();
            assert_eq!(row.invalid, invalid, "seq {seq}");
            assert_eq!(row.received_ms, 10_000);
        }
    }
}
