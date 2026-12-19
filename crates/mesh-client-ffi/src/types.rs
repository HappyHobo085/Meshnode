use bytes::Bytes;
use http::{HeaderName, HeaderValue, Method, Request, Response, StatusCode};
use mesh_client::{
    ClientError, ClientEvent, ClientOptions, ClientStatus, Member, Role, ServiceInfo,
};

#[derive(Clone, Debug, PartialEq, Eq, thiserror::Error, uniffi::Error)]
#[uniffi(flat_error)]
pub enum MeshClientError {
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
    #[error("i/o error: {message}")]
    Io { message: String },
    #[error("internal error: {message}")]
    Internal { message: String },
    #[error("invalid argument: {message}")]
    InvalidArgument { message: String },
    #[error("the client has been shut down")]
    Closed,
    #[error("the Android context is not initialised: {message}")]
    NotInitialised { message: String },
}

impl From<ClientError> for MeshClientError {
    fn from(e: ClientError) -> Self {
        match e {
            ClientError::InvalidTicket => MeshClientError::InvalidTicket,
            ClientError::AlreadyJoined => MeshClientError::AlreadyJoined,
            ClientError::NotJoined => MeshClientError::NotJoined,
            ClientError::AlreadyOpen => MeshClientError::AlreadyOpen,
            ClientError::Removed => MeshClientError::Removed,
            ClientError::NoHost => MeshClientError::NoHost,
            ClientError::Timeout => MeshClientError::Timeout,
            ClientError::Io(message) => MeshClientError::Io { message },
            ClientError::Internal(message) => MeshClientError::Internal { message },
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq, uniffi::Record)]
pub struct MeshClientOptions {
    #[uniffi(default = "mesh-client")]
    pub name: String,
    #[uniffi(default = "")]
    pub platform: String,
    #[uniffi(default = 30000)]
    pub request_timeout_ms: u64,
}

impl MeshClientOptions {
    pub(crate) fn check(&self) -> Result<(), MeshClientError> {
        if self.request_timeout_ms == 0 {
            return Err(MeshClientError::InvalidArgument {
                message: "requestTimeoutMs must be greater than 0".into(),
            });
        }
        Ok(())
    }
}

impl From<MeshClientOptions> for ClientOptions {
    fn from(o: MeshClientOptions) -> Self {
        let def = ClientOptions::default();
        ClientOptions {
            name: o.name,
            platform: if o.platform.is_empty() {
                def.platform
            } else {
                o.platform
            },
            request_timeout: std::time::Duration::from_millis(o.request_timeout_ms),
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq, uniffi::Record)]
pub struct MeshHeader {
    pub name: String,
    pub value: String,
}

#[derive(Clone, Debug, PartialEq, Eq, uniffi::Record)]
pub struct MeshRequest {
    pub method: String,
    pub path: String,
    pub headers: Vec<MeshHeader>,
    pub body: Vec<u8>,
}

#[derive(Clone, Debug, PartialEq, Eq, uniffi::Record)]
pub struct MeshResponse {
    pub status: u16,
    pub headers: Vec<MeshHeader>,
    pub body: Vec<u8>,
}

#[derive(Clone, Debug, PartialEq, Eq, uniffi::Record)]
pub struct MeshStatus {
    pub mesh: String,
    pub id: String,
    pub online_hosts: u32,
    pub first_sync_done: bool,
    pub removed: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, uniffi::Enum)]
pub enum MeshRole {
    Host,
    Client,
}

#[derive(Clone, Debug, PartialEq, Eq, uniffi::Record)]
pub struct MeshMember {
    pub id: String,
    pub name: String,
    pub role: MeshRole,
    pub platform: String,
    pub online: bool,
    pub rtt_ms: Option<u64>,
}

#[derive(Clone, Debug, PartialEq, Eq, uniffi::Record)]
pub struct MeshService {
    pub name: String,
    pub kind: String,
    pub hosts: Vec<String>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, uniffi::Enum)]
pub enum MeshEvent {
    MembersChanged,
    ServicesChanged,
    Removed,
    Online,
    Offline,
}

impl From<ClientEvent> for MeshEvent {
    fn from(e: ClientEvent) -> Self {
        match e {
            ClientEvent::MembersChanged => MeshEvent::MembersChanged,
            ClientEvent::ServicesChanged => MeshEvent::ServicesChanged,
            ClientEvent::Removed => MeshEvent::Removed,
            ClientEvent::Online => MeshEvent::Online,
            ClientEvent::Offline => MeshEvent::Offline,
        }
    }
}

impl From<MeshRole> for Role {
    fn from(r: MeshRole) -> Self {
        match r {
            MeshRole::Host => Role::Host,
            MeshRole::Client => Role::Client,
        }
    }
}

impl From<Role> for MeshRole {
    fn from(r: Role) -> Self {
        match r {
            Role::Host => MeshRole::Host,
            Role::Client => MeshRole::Client,
        }
    }
}

impl From<ClientStatus> for MeshStatus {
    fn from(s: ClientStatus) -> Self {
        MeshStatus {
            mesh: s.mesh,
            id: s.id,
            online_hosts: u32::try_from(s.online_hosts).unwrap_or(u32::MAX),
            first_sync_done: s.first_sync_done,
            removed: s.removed,
        }
    }
}

impl From<Member> for MeshMember {
    fn from(m: Member) -> Self {
        MeshMember {
            id: hex::encode(m.id.0),
            name: m.name,
            role: m.role.into(),
            platform: m.platform,
            online: m.online,
            rtt_ms: m.rtt_ms,
        }
    }
}

impl From<ServiceInfo> for MeshService {
    fn from(s: ServiceInfo) -> Self {
        MeshService {
            name: s.name,
            kind: s.kind,
            hosts: s.hosts,
        }
    }
}

pub(crate) fn to_http(r: MeshRequest) -> Option<Request<Bytes>> {
    let mut req = Request::builder()
        .method(Method::from_bytes(r.method.as_bytes()).ok()?)
        .uri(r.path)
        .body(Bytes::from(r.body))
        .ok()?;
    for h in r.headers {
        let name = HeaderName::from_bytes(h.name.as_bytes()).ok()?;
        let value = HeaderValue::from_str(&h.value).ok()?;
        req.headers_mut().append(name, value);
    }
    Some(req)
}

pub(crate) fn from_http(resp: Response<Bytes>) -> MeshResponse {
    let (parts, body) = resp.into_parts();
    MeshResponse {
        status: parts.status.as_u16(),
        headers: parts
            .headers
            .iter()
            .map(|(n, v)| MeshHeader {
                name: n.as_str().to_owned(),
                value: String::from_utf8_lossy(v.as_bytes()).into_owned(),
            })
            .collect(),
        body: body.to_vec(),
    }
}

pub(crate) fn bad_request() -> MeshResponse {
    let code = StatusCode::BAD_REQUEST;
    MeshResponse {
        status: code.as_u16(),
        headers: vec![MeshHeader {
            name: "content-type".into(),
            value: "text/plain; charset=utf-8".into(),
        }],
        body: code.canonical_reason().unwrap_or("").as_bytes().to_vec(),
    }
}
