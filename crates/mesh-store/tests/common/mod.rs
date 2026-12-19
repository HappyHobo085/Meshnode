#![allow(dead_code)]

use ed25519_dalek::SigningKey;
use mesh_hlc::ManualClock;
use mesh_proto::{MeshId, NodeId};
use mesh_store::Store;
use std::path::{Path, PathBuf};

pub const MESH: MeshId = MeshId([7; 32]);

pub fn key(n: u8) -> SigningKey {
    SigningKey::from_bytes(&[n; 32])
}

pub fn node(n: u8) -> NodeId {
    NodeId(key(n).verifying_key().to_bytes())
}

pub fn db_path(dir: &Path, n: u8) -> PathBuf {
    dir.join(format!("node{n}.redb"))
}

pub fn store(dir: &Path, n: u8, clock: &ManualClock) -> Store<ManualClock> {
    Store::open(&db_path(dir, n), MESH, key(n), clock.clone()).expect("open store")
}

pub struct AcceptAll;

impl mesh_store::Acceptor for AcceptAll {
    fn judge(
        &self,
        _op: &mesh_proto::OpBody,
        _view: &mesh_store::ReadView<'_>,
    ) -> mesh_store::Verdict {
        mesh_store::Verdict::Valid
    }
}

pub struct MembersOnly(pub std::collections::HashSet<NodeId>);

impl mesh_store::Acceptor for MembersOnly {
    fn judge(
        &self,
        op: &mesh_proto::OpBody,
        _view: &mesh_store::ReadView<'_>,
    ) -> mesh_store::Verdict {
        if self.0.contains(&op.origin) {
            mesh_store::Verdict::Valid
        } else {
            mesh_store::Verdict::UnknownOrigin
        }
    }
}
