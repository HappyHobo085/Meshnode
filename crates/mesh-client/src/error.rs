use mesh_core::{NodeError, StoreError};
use mesh_proto::RefuseReason;

#[derive(Clone, Debug, PartialEq, Eq, thiserror::Error)]
pub enum ClientError {
    #[error("not a valid client invite ticket")]
    InvalidTicket,
    #[error("this directory already holds a joined node")]
    AlreadyJoined,
    #[error("this directory holds no joined client")]
    NotJoined,
    #[error("another client has this directory open")]
    AlreadyOpen,
    #[error("this client has been removed from the mesh")]
    Removed,
    #[error("no host could serve the request")]
    NoHost,
    #[error("the request timed out")]
    Timeout,
    #[error("i/o error: {0}")]
    Io(String),
    #[error("internal error: {0}")]
    Internal(String),
}

impl ClientError {
    pub(crate) fn io(e: std::io::Error) -> ClientError {
        ClientError::Io(e.to_string())
    }

    pub(crate) fn node(e: NodeError) -> ClientError {
        match e {
            NodeError::Removed => ClientError::Removed,
            NodeError::Store(StoreError::Io(m)) if m == "database already open" => {
                ClientError::AlreadyOpen
            }
            NodeError::Io(e) => ClientError::io(e),
            NodeError::NotInitialised => ClientError::NotJoined,
            e => ClientError::Internal(e.to_string()),
        }
    }

    pub(crate) fn join(e: NodeError) -> ClientError {
        match e {
            NodeError::JoinRefused(RefuseReason::InviterUnavailable)
            | NodeError::InviterUnreachable => ClientError::NoHost,
            NodeError::JoinRefused(_) => ClientError::InvalidTicket,
            NodeError::AlreadyInMesh => ClientError::AlreadyJoined,
            e => ClientError::node(e),
        }
    }
}
