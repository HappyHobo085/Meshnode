use std::sync::Arc;
use std::time::Duration;

use bytes::Bytes;
use http::{HeaderValue, Request, Response, StatusCode, header};
use mesh_core::{NodeHandle, NodeStatus};
use mesh_forward::{ForwardError, RemoteForwarder};
#[cfg(any(test, feature = "test-hooks"))]
use mesh_proto::NodeId;
use mesh_proto::{Role, Scope};
use mesh_services::{LocalState, Services};

pub use mesh_forward::{PingError, PingTiming, ping};

const ATTEMPT_SLACK: Duration = Duration::from_secs(5);

const NOT_DEPLOYED: &str = "Service not deployed";

#[derive(Clone)]
pub struct Forwarder {
    inner: Arc<Inner>,
}

struct Inner {
    node: NodeHandle,
    services: Arc<Services>,
    remote: RemoteForwarder,
}

impl Forwarder {
    pub fn new(node: NodeHandle, services: Arc<Services>) -> Forwarder {
        Forwarder {
            inner: Arc::new(Inner {
                remote: RemoteForwarder::new(node.clone()),
                node,
                services,
            }),
        }
    }

    pub async fn dispatch(&self, name: &str, req: Request<Bytes>) -> Response<Bytes> {
        let inner = &self.inner;
        match inner.services.local_state(name).await {
            LocalState::Active if !inner.is_client() => {
                return inner.services.handle(name, req).await;
            }
            LocalState::NotDeployed => return text(StatusCode::NOT_FOUND, NOT_DEPLOYED.into()),
            _ => {}
        }
        match inner.remote.forward(name, req, ATTEMPT_SLACK).await {
            Ok(resp) => resp,
            Err(ForwardError::NotDeployed) => text(StatusCode::NOT_FOUND, NOT_DEPLOYED.into()),
            Err(ForwardError::Unframeable(e)) => {
                let code = e.status();
                text(code, code.canonical_reason().unwrap_or("").into())
            }
            Err(_) => no_host(name),
        }
    }

    #[cfg(any(test, feature = "test-hooks"))]
    pub fn attempts(&self) -> u64 {
        self.inner.remote.attempts()
    }

    #[cfg(any(test, feature = "test-hooks"))]
    pub fn connects(&self) -> u64 {
        self.inner.remote.connects()
    }

    #[cfg(any(test, feature = "test-hooks"))]
    pub fn try_first(&self, ids: Vec<NodeId>) {
        self.inner.remote.try_first(ids);
    }
}

impl Inner {
    fn is_client(&self) -> bool {
        if self.node.scope() != Scope::Full
            || matches!(self.node.status(), NodeStatus::Rebootstrapping { .. })
        {
            return true;
        }
        let me = self.node.node_id();
        self.node
            .members()
            .iter()
            .any(|m| m.id == me && m.role == Role::Client)
    }
}

fn no_host(name: &str) -> Response<Bytes> {
    text(
        StatusCode::BAD_GATEWAY,
        format!("No host could serve {name}"),
    )
}

fn text(code: StatusCode, body: String) -> Response<Bytes> {
    let mut resp = Response::new(Bytes::from(body));
    *resp.status_mut() = code;
    resp.headers_mut().insert(
        header::CONTENT_TYPE,
        HeaderValue::from_static("text/plain; charset=utf-8"),
    );
    resp
}
