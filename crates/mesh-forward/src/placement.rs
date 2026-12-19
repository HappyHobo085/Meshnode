use mesh_core::membership::MESH_NS;
use mesh_core::{MemberStatus, NodeHandle};
use mesh_proto::{NodeId, Placement, Role, ServiceManifest, decode_raw};
use tracing::warn;

const PAGE: u32 = 256;
const MANIFEST_PREFIX: &str = "service/";

pub fn manifest_key(name: &str) -> String {
    format!("{MANIFEST_PREFIX}{name}")
}

pub async fn read_manifest(node: &NodeHandle, name: &str) -> Option<ServiceManifest> {
    fetch_manifest(node, name).await.ok().flatten()
}

pub(crate) async fn fetch_manifest(
    node: &NodeHandle,
    name: &str,
) -> Result<Option<ServiceManifest>, ()> {
    match node.store().get(MESH_NS, &manifest_key(name)).await {
        Ok(Some(raw)) => decode_raw(&raw).map(Some).map_err(|e| {
            warn!(service = name, error = %e, "cannot read the service manifest");
        }),
        Ok(None) => Ok(None),
        Err(e) => {
            warn!(service = name, error = %e, "cannot read the service manifest");
            Err(())
        }
    }
}

pub async fn list_manifests(node: &NodeHandle) -> Vec<ServiceManifest> {
    let store = node.store();
    let mut names = Vec::new();
    let mut after: Option<String> = None;
    loop {
        let page = match store
            .list_keys(MESH_NS, MANIFEST_PREFIX, after.take(), PAGE)
            .await
        {
            Ok(p) => p,
            Err(e) => {
                warn!(error = %e, "cannot list the service manifests");
                break;
            }
        };
        let full = page.len() == PAGE as usize;
        after = page.last().cloned();
        names.extend(
            page.iter()
                .filter_map(|k| k.strip_prefix(MANIFEST_PREFIX).map(str::to_owned)),
        );
        if !full {
            break;
        }
    }
    names.sort();
    names.dedup();
    let mut out = Vec::with_capacity(names.len());
    for name in names {
        if let Some(m) = read_manifest(node, &name).await {
            out.push(m);
        }
    }
    out
}

pub fn placed(m: &ServiceManifest, node: &NodeHandle) -> bool {
    placed_among(m, node.node_id(), &node.members())
}

pub fn placed_hosts(m: &ServiceManifest, node: &NodeHandle) -> Vec<NodeId> {
    hosts_among(m, &node.members())
}

pub fn placed_among(m: &ServiceManifest, me: NodeId, members: &[MemberStatus]) -> bool {
    members.iter().any(|s| s.id == me && selects(m, s))
}

pub fn hosts_among(m: &ServiceManifest, members: &[MemberStatus]) -> Vec<NodeId> {
    members
        .iter()
        .filter(|s| selects(m, s))
        .map(|s| s.id)
        .collect()
}

fn selects(m: &ServiceManifest, s: &MemberStatus) -> bool {
    if !s.effective || s.role != Role::Host {
        return false;
    }
    match &m.placement {
        Placement::AllHosts => true,
        Placement::Tags(want) => s
            .info
            .as_ref()
            .is_some_and(|i| i.tags.iter().any(|t| want.contains(t))),
        Placement::Nodes(ids) => ids.contains(&s.id),
    }
}
