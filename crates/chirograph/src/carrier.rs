use std::task::{Context, Poll};

use super::*;

pub trait Carrier {
    fn request(&mut self, body: CarrierRequestBody) -> Result<CarrierResponseBody, CarrierError>;

    fn take_notice(&mut self) -> Option<CarrierNotice>;

    fn wait_for_notice(&mut self) -> Result<CarrierNotice, CarrierError>;

    fn poll_wait(
        &mut self,
        _cx: &mut Context<'_>,
    ) -> Poll<Option<Result<CarrierNotice, CarrierError>>> {
        Poll::Ready(None)
    }

    fn end_wait(&mut self) {}

    fn shutdown(&mut self) -> Result<(), CarrierError>;
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum SessionStatus {
    Live,
    Stale,
    Disconnected,
    Expired,
    Revoked,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct SessionOpen {
    pub version: ProtocolVersion,
    pub capabilities: CapabilityProfile,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct SessionOpened {
    pub version: ProtocolVersion,
    pub descriptor: EndpointDescriptor,
    pub status: SessionStatus,
    pub expires_at_ms: Option<u64>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub enum CarrierRequestBody {
    Discover,
    Snapshot(ProjectionRequest),
    Resource(ResourceRequest),
    ResourceChunk(ResourceChunkRequest),
    Resume(ResumeRequest),
    Intent(IntentInvocation),
    Open(Box<SessionOpen>),
    Close,
    Suspend,
    RetainedPages(RetainedPagesRequest),
    #[serde(rename = "QueryV2")]
    Query(QueryRequest),
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct CarrierRequest {
    pub id: u64,
    pub body: CarrierRequestBody,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub enum CarrierResponseBody {
    Descriptor(EndpointDescriptor),
    Snapshot(#[serde(with = "crate::envelope::keyframe")] Box<ProjectionSnapshot>),
    Resource(ResourceResponse),
    ResourceChunk(Box<ResourceChunkResponse>),
    Resume(ResumeReply),
    Intent(IntentResult),
    Opened(Box<SessionOpened>),
    Closed,
    Suspended,
    RetainedPages(Box<RetainedPagesResponse>),
    #[serde(rename = "QueryV2")]
    Query(Box<QueryResponse>),
    QueryV3(Box<QueryFragment>),
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct CarrierFailure {
    pub message: String,
    #[serde(default, skip_serializing_if = "FailureKind::is_refused")]
    pub kind: FailureKind,
    #[serde(default, skip_serializing_if = "core::ops::Not::not")]
    pub beyond: bool,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum FailureKind {
    #[default]
    Refused,
    Disconnected,
    Lapsed(SessionStatus),
}

impl FailureKind {
    pub fn is_refused(&self) -> bool {
        matches!(self, Self::Refused)
    }
}

impl core::fmt::Display for CarrierFailure {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        f.write_str(&self.message)
    }
}

impl std::error::Error for CarrierFailure {}

impl From<String> for CarrierFailure {
    fn from(message: String) -> Self {
        Self::refused(message)
    }
}

impl From<&str> for CarrierFailure {
    fn from(message: &str) -> Self {
        Self::refused(message)
    }
}

impl CarrierFailure {
    pub fn refused(message: impl Into<String>) -> Self {
        Self {
            message: message.into(),
            kind: FailureKind::Refused,
            beyond: false,
        }
    }

    pub fn of(error: &CarrierError, beyond: bool) -> Self {
        let kind = match error {
            CarrierError::Refused(_) => FailureKind::Refused,
            CarrierError::Disconnected(_) => FailureKind::Disconnected,
            CarrierError::Lapsed(status) => FailureKind::Lapsed(*status),
        };
        Self {
            message: error.message().to_string(),
            kind,
            beyond,
        }
    }

    pub fn into_error(self) -> CarrierError {
        match self.kind {
            FailureKind::Refused => CarrierError::Refused(self.message),
            FailureKind::Disconnected => CarrierError::Disconnected(self.message),
            FailureKind::Lapsed(status) => CarrierError::Lapsed(status),
        }
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct CarrierResponse {
    pub id: u64,
    pub body: Result<CarrierResponseBody, CarrierFailure>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct CarrierNotice {
    pub session: ProjectionSession,
    pub epoch: SceneEpoch,
    pub revision: Revision,
}

#[derive(Clone, Debug, PartialEq, Serialize)]
#[serde(untagged)]
pub enum CarrierOutput {
    Response(CarrierResponse),
    Notice(CarrierNotice),
}

impl<'de> Deserialize<'de> for CarrierOutput {
    fn deserialize<D: serde::Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        #[derive(Deserialize)]
        #[serde(deny_unknown_fields)]
        struct Fields {
            #[serde(default)]
            id: Option<u64>,
            #[serde(default)]
            body: Option<Result<CarrierResponseBody, CarrierFailure>>,
            #[serde(default)]
            session: Option<ProjectionSession>,
            #[serde(default)]
            epoch: Option<SceneEpoch>,
            #[serde(default)]
            revision: Option<Revision>,
        }
        match Fields::deserialize(deserializer)? {
            Fields {
                id: Some(id),
                body: Some(body),
                session: None,
                epoch: None,
                revision: None,
            } => Ok(Self::Response(CarrierResponse { id, body })),
            Fields {
                id: None,
                body: None,
                session: Some(session),
                epoch: Some(epoch),
                revision: Some(revision),
            } => Ok(Self::Notice(CarrierNotice {
                session,
                epoch,
                revision,
            })),
            _ => Err(serde::de::Error::custom(
                "a carrier output is a response or a notice",
            )),
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum CarrierError {
    Refused(String),
    Disconnected(String),
    Lapsed(SessionStatus),
}

impl CarrierError {
    pub fn is_disconnected(&self) -> bool {
        matches!(self, CarrierError::Disconnected(_))
    }

    pub fn message(&self) -> &str {
        match self {
            CarrierError::Refused(message) | CarrierError::Disconnected(message) => message,
            CarrierError::Lapsed(SessionStatus::Expired) => "the session's authority expired",
            CarrierError::Lapsed(_) => "the session's authority was revoked",
        }
    }

    pub fn lapse(&self) -> Option<SessionStatus> {
        match self {
            CarrierError::Lapsed(status) => Some(*status),
            _ => None,
        }
    }
}

impl core::fmt::Display for CarrierError {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        match self {
            CarrierError::Refused(message) => write!(f, "the endpoint refused: {message}"),
            CarrierError::Disconnected(message) => {
                write!(f, "the endpoint is no longer reachable: {message}")
            },
            CarrierError::Lapsed(_) => write!(f, "{}", self.message()),
        }
    }
}

impl std::error::Error for CarrierError {}

#[cfg(test)]
mod failure_wire {
    use serde::{Deserialize, Serialize};

    use super::{CarrierError, CarrierFailure, SessionStatus};
    use crate::wire;

    #[derive(Debug, PartialEq, Serialize, Deserialize)]
    struct Before {
        message: String,
    }

    #[test]
    fn a_refusal_is_written_as_before() {
        let now = wire::encode(&CarrierFailure::refused("no")).unwrap();
        let then = wire::encode(&Before {
            message: "no".into(),
        })
        .unwrap();
        assert_eq!(now, then);
    }

    #[test]
    fn an_older_failure_reads_as_a_refusal() {
        let then = wire::encode(&Before {
            message: "no".into(),
        })
        .unwrap();
        let read: CarrierFailure = wire::decode(&then).unwrap();
        assert_eq!(read, CarrierFailure::refused("no"));
    }

    #[test]
    fn an_older_reader_keeps_the_message_of_a_newer_failure() {
        let lapse = CarrierFailure::of(&CarrierError::Lapsed(SessionStatus::Revoked), true);
        let read: Before = wire::decode(&wire::encode(&lapse).unwrap()).unwrap();
        assert_eq!(read.message, lapse.message);
    }

    #[test]
    fn every_kind_crosses_and_comes_back() {
        for error in [
            CarrierError::Refused("no".into()),
            CarrierError::Disconnected("gone".into()),
            CarrierError::Lapsed(SessionStatus::Expired),
        ] {
            let failure = CarrierFailure::of(&error, true);
            let read: CarrierFailure = wire::decode(&wire::encode(&failure).unwrap()).unwrap();
            assert!(read.beyond);
            assert_eq!(read.kind, failure.kind);
            assert_eq!(read.into_error(), error);
        }
    }
}

impl SessionOpened {
    /// A gate can narrow what was requested. The owner must also
    /// advertise support. An echoed Open alone cannot upgrade a session.
    pub fn negotiate(&mut self, requested: ProtocolVersion) -> Result<(), String> {
        let fail = || "incompatible projection protocol".to_string();
        let mut version = requested.common(self.version).ok_or_else(fail)?;
        if self.descriptor.projections.is_empty() {
            version = version.common(ProtocolVersion::V1).ok_or_else(fail)?;
        }
        for offer in &self.descriptor.projections {
            version = version.common(offer.request.version).ok_or_else(fail)?;
        }
        self.version = version;
        self.descriptor.at_version(version)
    }

    pub fn check_version(&self, requested: ProtocolVersion) -> Result<(), String> {
        if self.version.common(requested) != Some(self.version)
            || self
                .descriptor
                .projections
                .iter()
                .any(|p| p.request.version != self.version)
            || self.version == ProtocolVersion::V1_4 && self.descriptor.projections.is_empty()
        {
            return Err("projection agreement disagrees with descriptor".into());
        }
        Ok(())
    }
}

impl EndpointDescriptor {
    pub fn at_version(&mut self, version: ProtocolVersion) -> Result<(), String> {
        for offer in &mut self.projections {
            if offer.request.version.common(version) != Some(version) {
                return Err("projection version unavailable".into());
            }
            offer.request.version = version;
        }
        Ok(())
    }
}

impl ResumeReply {
    pub fn agrees(&self, version: ProtocolVersion, session: &ProjectionSession) -> bool {
        match self {
            Self::Current(ack) => &ack.session == session,
            Self::Diffs(ds) => ds
                .iter()
                .all(|d| d.version == version && &d.session == session),
            Self::Snapshot(s) => s.version == version && &s.session == session,
        }
    }
}
