use std::time::SystemTime;

use mesh_proto::{NodeId, ServiceManifest};

use crate::Services;
use crate::placement::hosts_among;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ServiceStatus {
    pub manifest: ServiceManifest,
    pub generation: u64,
    pub local: LocalStatus,
    pub placed_hosts: Vec<NodeId>,
    pub data_bytes: u64,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum LocalStatus {
    NotPlaced,
    Fetching,
    Ready { version: u64 },
    Failed { error: String, retry_at: SystemTime },
}

impl Services {
    pub fn services(&self) -> Vec<ServiceStatus> {
        let members = self.shared.node.members();
        self.shared.with_known(|known| {
            known
                .values()
                .map(|k| ServiceStatus {
                    manifest: k.manifest.clone(),
                    generation: k.generation,
                    local: k.local.clone(),
                    placed_hosts: hosts_among(&k.manifest, &members),
                    data_bytes: k.data_bytes,
                })
                .collect()
        })
    }
}
