// Copyright 2026 Mark Alan Boykin
// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.
// SPDX-License-Identifier: MPL-2.0

use std::task::{Context, Poll};

use super::*;

/// How a host reaches one endpoint, whatever sits between them.
///
/// The protocol has always described itself as running over an *unspecified*
/// carrier; this is that seam made real. A carrier moves request and response
/// bodies and surfaces notices, and knows nothing about what they mean.
///
/// Deliberately not `Send + Sync`: a browser carrier is single-threaded, and
/// requiring thread-safety here would exclude the target the protocol most
/// needs to reach. A host that wants a carrier on another thread owns that
/// choice; the trait does not impose it.
///
/// The surface is blocking, which is what the first carrier is. A network
/// carrier will want either an async sibling or a worker thread behind this
/// same shape, and that is a decision to make when one is written rather than
/// guessed at now.
pub trait Carrier {
    /// Send one request and wait for its response.
    fn request(&mut self, body: CarrierRequestBody) -> Result<CarrierResponseBody, CarrierError>;

    /// Take one already-received notice, if any is queued. Never blocks.
    fn take_notice(&mut self) -> Option<CarrierNotice>;

    /// Block until a notice arrives.
    fn wait_for_notice(&mut self) -> Result<CarrierNotice, CarrierError>;

    /// [`wait_for_notice`](Self::wait_for_notice) as a poll: `Pending` has registered `cx`
    /// to be woken when a notice may be ready. `Ready(None)`, the default, is a carrier
    /// that cannot wake anyone; its caller polls [`take_notice`](Self::take_notice).
    fn poll_wait(
        &mut self,
        _cx: &mut Context<'_>,
    ) -> Poll<Option<Result<CarrierNotice, CarrierError>>> {
        Poll::Ready(None)
    }

    /// Let go of the wait [`poll_wait`](Self::poll_wait) has under way, if any.
    fn end_wait(&mut self) {}

    /// Release whatever the carrier holds open.
    ///
    /// `&mut self` rather than `self` so this is callable on a boxed carrier,
    /// which is the whole point of the seam. Implementations should tolerate a
    /// second call rather than assuming exactly one.
    fn shutdown(&mut self) -> Result<(), CarrierError>;
}

/// The session status a client may render without inferring authority.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum SessionStatus {
    Live,
    Stale,
    Disconnected,
    Expired,
    Revoked,
}

/// Open a session **after** the carrier has admitted it.
///
/// This message carries no principal, and that absence is the design. The
/// carrier's own handshake (`notochord`) is the sole admission step: it
/// binds a Personae subject, its attested signer, its delegation chain, the
/// requested action, and a nonce to *this* connection, and withholds the
/// application stream until that verifies. A principal repeated here would be
/// a claim bound to nothing — a second, weaker admission path beside the real
/// one, which is how an identity ends up trusted because it was asserted twice
/// rather than proved once.
///
/// So the session plane spans two layers: the carrier establishes **who**, and
/// this message negotiates **what we can both speak**. On a carrier that
/// cannot authenticate (loopback, stdio), there is no principal to have, and
/// `open` is refused rather than answered.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct SessionOpen {
    pub version: ProtocolVersion,
    /// What the client can render, so an endpoint may refuse early rather than
    /// after a snapshot it cannot present.
    pub capabilities: CapabilityProfile,
}

/// An accepted session.
///
/// Carries no endpoint key either: the peer's identity is whatever the
/// carrier authenticated, and a key asserted in this frame would be
/// unverified by construction. A client pins the peer its transport proved,
/// never a field its peer chose.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct SessionOpened {
    pub version: ProtocolVersion,
    pub descriptor: EndpointDescriptor,
    pub status: SessionStatus,
    /// When the admitting grant expires, if it is bounded. A hint for
    /// pre-emptive renewal — never a substitute for the endpoint's own check,
    /// since a grant can be revoked long before it expires.
    pub expires_at_ms: Option<u64>,
}

/// Carrier-neutral requests used by the local process proof and future
/// transports. The carrier supplies framing; these variants supply meaning.
///
/// Section 4.1's five session verbs map here as: `open` →
/// [`CarrierRequestBody::Open`], `close` → [`CarrierRequestBody::Close`],
/// `suspend` → [`CarrierRequestBody::Suspend`], and **both** `resume` and
/// `resynchronize` → [`CarrierRequestBody::Resume`]. That last pairing is not
/// a shortcut: a client that finds its epoch or base revision disagreeing
/// emits a `ResumeRequest` and the endpoint answers with diffs, an ack, or a
/// full snapshot — `graphshell-client` already names that path
/// `Resynchronize(ResumeRequest)`. [`CarrierRequestBody::Snapshot`] is the
/// projection plane's request and carries a score, so it selects a projection
/// rather than recovering a session.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub enum CarrierRequestBody {
    Discover,
    Snapshot(ProjectionRequest),
    Resource(ResourceRequest),
    /// Read part of a resource. Requesting the next chunk is what
    /// acknowledges the last one, so flow control is the client's outstanding
    /// request count and needs no separate ack frame.
    ResourceChunk(ResourceChunkRequest),
    Resume(ResumeRequest),
    Intent(IntentInvocation),
    /// Negotiate version and capabilities on an already-admitted carrier.
    Open(Box<SessionOpen>),
    /// Tear the session down; the endpoint may release its state.
    Close,
    /// Going away, but keep the session resumable.
    Suspend,
    /// A bounded, read-only read of the page text the mere has retained, for
    /// the graph session the client holds. Appended last: older peers never
    /// send it, and an endpoint that keeps no page text refuses it.
    RetainedPages(RetainedPagesRequest),
    /// A SPARQL query over the endpoint's dataset, or a later page of its
    /// result (graphshell:mere-cli D4). Appended last, like `RetainedPages`; an
    /// endpoint that holds no dataset refuses it.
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
    /// A keyframe envelope on the wire (D219).
    Snapshot(#[serde(with = "crate::envelope::keyframe")] Box<ProjectionSnapshot>),
    Resource(ResourceResponse),
    ResourceChunk(Box<ResourceChunkResponse>),
    Resume(ResumeReply),
    Intent(IntentResult),
    Opened(Box<SessionOpened>),
    Closed,
    Suspended,
    RetainedPages(Box<RetainedPagesResponse>),
    Query(Box<QueryResponse>),
}

/// A failure reported by an endpoint without exposing its native error type.
///
/// `kind` and `beyond` are additive: a reader that predates them ignores
/// them and reads every failure as a refusal, which is what they all were
/// (hosting relay P2).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct CarrierFailure {
    pub message: String,
    /// Which [`CarrierError`] this was. Absent on the wire for a refusal.
    #[serde(default, skip_serializing_if = "FailureKind::is_refused")]
    pub kind: FailureKind,
    /// The failure came from beyond the endpoint that answered: a guest that
    /// a relay re-offers. Says nothing of which hop (hosting contract, R5).
    #[serde(default, skip_serializing_if = "core::ops::Not::not")]
    pub beyond: bool,
}

/// The kind of a [`CarrierFailure`], mirroring [`CarrierError`].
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

/// A caller's own words are a refusal.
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
    /// A refusal: the session is intact.
    pub fn refused(message: impl Into<String>) -> Self {
        Self {
            message: message.into(),
            kind: FailureKind::Refused,
            beyond: false,
        }
    }

    /// The failure that reports `error`, marked as from beyond when it is.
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

    /// The error a host acts on.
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

/// Payload-free signal that a mounted projection has advanced.
///
/// The host still resumes from its own last acknowledgement before receiving
/// any scene or presentation data.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct CarrierNotice {
    pub session: ProjectionSession,
    pub epoch: SceneEpoch,
    pub revision: Revision,
}

/// One item emitted by a carrier endpoint: a response, or a notice. Written
/// untagged; the two are told apart by their fields.
#[derive(Clone, Debug, PartialEq, Serialize)]
#[serde(untagged)]
pub enum CarrierOutput {
    Response(CarrierResponse),
    Notice(CarrierNotice),
}

/// Read field by field rather than as serde's untagged enum, which buffers
/// the item and loses whether the format is binary: a keyframe inside must
/// be read as its envelope on the CBOR wire (D210).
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

/// Why a carrier did not return an answer.
///
/// The distinction is the whole reason this is not a `String`. A host holding
/// a mounted scene has to act differently depending on which happened, and for
/// a long time it could not tell: both arrived as an opaque message, so
/// nothing could mark a session disconnected without also marking it
/// disconnected every time an endpoint declined a request.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum CarrierError {
    /// The endpoint answered, and its answer was a refusal.
    ///
    /// The session is intact. The peer is still there and still admitted; it
    /// declined this request, and the next one may well succeed.
    Refused(String),
    /// The exchange could not complete.
    ///
    /// The session is gone. Nothing further will be answered on it, and a host
    /// still presenting its scene as live is showing something it can no
    /// longer save to.
    Disconnected(String),
    /// The session's authority ran out: `Expired` on schedule, `Revoked` by
    /// its issuer (capability door D20). Nothing more is disclosed on it; the
    /// host marks the scene as the status says and purges per its cache
    /// policy. Any other status here is a carrier's bug.
    Lapsed(SessionStatus),
}

impl CarrierError {
    /// Whether the session behind this error is finished.
    pub fn is_disconnected(&self) -> bool {
        matches!(self, CarrierError::Disconnected(_))
    }

    /// The human-readable half, without asking which kind it was.
    pub fn message(&self) -> &str {
        match self {
            CarrierError::Refused(message) | CarrierError::Disconnected(message) => message,
            CarrierError::Lapsed(SessionStatus::Expired) => "the session's authority expired",
            CarrierError::Lapsed(_) => "the session's authority was revoked",
        }
    }

    /// The status a lapse leaves the session in, if this is one.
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

    /// The failure as protocol 1.3 wrote it.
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
