use mesh_proto::NodeId;

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum NodeEvent {
    PeerUp(NodeId),
    PeerDown(NodeId),
    MembersChanged,
    RoundComplete(NodeId),
    FirstSyncComplete,
    RemovedSelf {
        by: NodeId,
    },
    RefusedAsRemoved(NodeId),
    NoEffectiveHost,
    RebootstrapStarting,
    RebootstrapDone,
    ExpiredOfflineEdits {
        count: usize,
        keys: Vec<(String, String)>,
    },
    ClockFloorAhead {
        ms: u64,
    },
    RetractionUnrestorable {
        origin: NodeId,
        keys: usize,
    },
}
