use crate::error::StoreError;
use mesh_hlc::Hlc;
use mesh_proto::SignedOp;
use redb::{TableDefinition, WriteTransaction};
use serde::{Deserialize, Serialize, de::DeserializeOwned};

pub(crate) type Def = TableDefinition<'static, &'static [u8], &'static [u8]>;

pub(crate) const META: Def = TableDefinition::new("meta");
pub(crate) const REG: Def = TableDefinition::new("reg");
pub(crate) const SET: Def = TableDefinition::new("set");
pub(crate) const OPS: Def = TableDefinition::new("ops");
pub(crate) const VV: Def = TableDefinition::new("vv");
pub(crate) const PENDING: Def = TableDefinition::new("pending");
pub(crate) const REMOVED: Def = TableDefinition::new("removed");
pub(crate) const SUPERSEDED: Def = TableDefinition::new("superseded");
pub(crate) const SVC_LOCAL: Def = TableDefinition::new("svc_local");
pub(crate) const SVC_LOCAL_COUNT: Def = TableDefinition::new("svc_local_count");

pub(crate) const ALL: [Def; 10] = [
    META,
    REG,
    SET,
    OPS,
    VV,
    PENDING,
    REMOVED,
    SUPERSEDED,
    SVC_LOCAL,
    SVC_LOCAL_COUNT,
];

pub(crate) mod meta {
    pub const MESH: &str = "mesh";
    pub const NODE: &str = "node";
    pub const NEXT_SEQ: &str = "next_seq";
    pub const LAST_HLC: &str = "last_hlc";
    pub const SCHEMA: &str = "schema";
    pub const LAST_FULL_SYNC_MS: &str = "last_full_sync_ms";
    pub const SYNCED_SELF_SEQ: &str = "synced_self_seq";
}

pub const SCHEMA_VERSION: u64 = 1;

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) struct RegRow {
    pub order: Vec<u8>,
    pub hlc: Hlc,
    pub seq: u64,
    pub value: Option<Vec<u8>>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) struct SetRow {
    pub hlc: Hlc,
    pub seq: u64,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) struct OpRow {
    pub op: SignedOp,
    pub received_ms: u64,
    pub invalid: bool,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) struct PendingRow {
    pub op: SignedOp,
    pub reason: u8,
    pub first_seen_ms: u64,
}

pub(crate) fn encode<T: Serialize>(table: &'static str, v: &T) -> Result<Vec<u8>, StoreError> {
    postcard::to_allocvec(v).map_err(|e| StoreError::corrupt(table, format!("encode: {e}")))
}

pub(crate) fn decode<T: DeserializeOwned>(table: &'static str, b: &[u8]) -> Result<T, StoreError> {
    postcard::from_bytes(b).map_err(|e| StoreError::corrupt(table, format!("decode: {e}")))
}

pub(crate) fn create_all(tx: &WriteTransaction) -> Result<(), StoreError> {
    for def in ALL {
        tx.open_table(def)?;
    }
    Ok(())
}
