// Copyright 2026 Mark Alan Boykin
// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.
// SPDX-License-Identifier: MPL-2.0

//! One relay as both an endpoint and a session gate.
//!
//! A server such as `WitServer` holds its endpoint and its gate apart, while a
//! relay's sessions are both: the gate opens them and the endpoint serves
//! them. [`SharedRelay`] is a handle to one [`Relay`], cloned into both places.
//! Single-threaded on purpose, as a server and its channel are.

use std::cell::RefCell;
use std::rc::Rc;

use chirograph::{
    CarrierFailure, CarrierNotice, EndpointDescriptor, IntentInvocation, IntentResult,
    ProjectionRequest, ProjectionSession, ProjectionSnapshot, QueryRequest, QueryResponse,
    ResourceChunkRequest, ResourceChunkResponse, ResourceRequest, ResourceResponse, ResumeReply,
    ResumeRequest, RetainedPagesRequest, RetainedPagesResponse,
};

use super::{Connect, Relay, RelayError};
use crate::{
    IntentSink, PresentationSource, ProjectionCatalog, ProjectionNoticeSource, ProjectionSource,
    ResumableProjectionSource,
};

/// A handle to one relay, for a server that wants an endpoint and a gate.
pub struct SharedRelay<K: Connect>(Rc<RefCell<Relay<K>>>);

impl<K: Connect> Clone for SharedRelay<K> {
    fn clone(&self) -> Self {
        Self(Rc::clone(&self.0))
    }
}

impl<K: Connect> SharedRelay<K> {
    pub fn new(relay: Relay<K>) -> Self {
        Self(Rc::new(RefCell::new(relay)))
    }

    /// The relay itself, for a caller that inspects or closes sessions.
    pub fn relay(&self) -> &RefCell<Relay<K>> {
        &self.0
    }
}

impl<K: Connect> ProjectionCatalog for SharedRelay<K> {
    fn describe(&self) -> EndpointDescriptor {
        self.0.borrow().describe()
    }
}

impl<K: Connect> ProjectionSource for SharedRelay<K> {
    type Error = RelayError;
    fn failure(error: &RelayError) -> CarrierFailure {
        error.failure()
    }
    fn snapshot(&mut self, request: ProjectionRequest) -> Result<ProjectionSnapshot, RelayError> {
        self.0.borrow_mut().snapshot(request)
    }
}

impl<K: Connect> PresentationSource for SharedRelay<K> {
    type Error = RelayError;
    fn failure(error: &RelayError) -> CarrierFailure {
        error.failure()
    }
    fn resource(&mut self, request: ResourceRequest) -> Result<ResourceResponse, RelayError> {
        self.0.borrow_mut().resource(request)
    }
    fn resource_chunk(
        &mut self,
        request: ResourceChunkRequest,
    ) -> Result<ResourceChunkResponse, RelayError> {
        self.0.borrow_mut().resource_chunk(request)
    }
    fn retained_pages(
        &mut self,
        request: RetainedPagesRequest,
    ) -> Result<Option<RetainedPagesResponse>, RelayError> {
        self.0.borrow_mut().retained_pages(request)
    }
    fn query(&mut self, request: QueryRequest) -> Result<Option<QueryResponse>, RelayError> {
        self.0.borrow_mut().query(request)
    }
}

impl<K: Connect> ResumableProjectionSource for SharedRelay<K> {
    type Error = RelayError;
    fn failure(error: &RelayError) -> CarrierFailure {
        error.failure()
    }
    fn resume(&mut self, request: ResumeRequest) -> Result<ResumeReply, RelayError> {
        self.0.borrow_mut().resume(request)
    }
}

impl<K: Connect> IntentSink for SharedRelay<K> {
    type Error = RelayError;
    fn failure(error: &RelayError) -> CarrierFailure {
        error.failure()
    }
    fn invoke(&mut self, intent: IntentInvocation) -> Result<IntentResult, RelayError> {
        self.0.borrow_mut().invoke(intent)
    }
}

impl<K: Connect> ProjectionNoticeSource for SharedRelay<K> {
    type Error = RelayError;
    fn failure(error: &RelayError) -> CarrierFailure {
        error.failure()
    }
    fn poll_notice(&mut self) -> Result<Option<CarrierNotice>, RelayError> {
        self.0.borrow_mut().poll_notice()
    }
    fn poll_wait(
        &mut self,
        session: &ProjectionSession,
        cx: &mut std::task::Context<'_>,
    ) -> std::task::Poll<Result<Option<CarrierNotice>, RelayError>> {
        self.0.borrow_mut().poll_wait(session, cx)
    }
    fn end_wait(&mut self, session: &ProjectionSession) {
        self.0.borrow_mut().end_wait(session);
    }
}

/// The relay as a WIT server's gate, behind the server's own door.
///
/// The door admits the host and mints the session's id, as any server's gate
/// does; only then does the relay open a guest session under that id. Every
/// recheck asks the door first and the guest's state second, and a closed
/// session is closed on both sides (D13, D19).
#[cfg(feature = "wit")]
pub struct GatedRelay<K: Connect, G> {
    pub relay: SharedRelay<K>,
    pub door: G,
}

#[cfg(feature = "wit")]
mod gate {
    use std::task::Waker;

    use chirograph::{CarrierError, ProjectionSession, SessionOpen, SessionOpened, SessionStatus};

    use super::{Connect, GatedRelay, RelayError};
    use crate::wit::{Failure, SessionGate};

    fn failure(error: RelayError) -> Failure {
        match error.0 {
            CarrierError::Lapsed(SessionStatus::Expired) => Failure::Expired,
            CarrierError::Lapsed(SessionStatus::Disconnected) | CarrierError::Disconnected(_) => {
                Failure::Disconnected(error.0.message().to_string())
            },
            CarrierError::Lapsed(_) => Failure::Revoked,
            CarrierError::Refused(message) => Failure::Refused(message),
        }
    }

    /// The earlier of two optional deadlines; `None` is unbounded.
    fn earlier(a: Option<u64>, b: Option<u64>) -> Option<u64> {
        match (a, b) {
            (Some(a), Some(b)) => Some(a.min(b)),
            (a, b) => a.or(b),
        }
    }

    /// What the host is told about a relayed session: the guest's endpoint,
    /// under both the door's terms and the guest's. Both answered the host's
    /// one `SessionOpen`, and the relay passes frames through unchanged, so
    /// the session speaks the older of the two versions: minor versions are
    /// additive, and a guest one minor behind still mounts. Different majors
    /// share no wire and are refused. The status is the door's unless the
    /// door is live, then the guest's; the session ends at the earlier bound.
    fn joined(door: SessionOpened, guest: SessionOpened) -> Result<SessionOpened, String> {
        if door.version.major != guest.version.major {
            return Err(format!(
                "relay cannot join protocol {}.x with {}.x",
                door.version.major, guest.version.major
            ));
        }
        Ok(SessionOpened {
            version: if door.version.minor <= guest.version.minor {
                door.version
            } else {
                guest.version
            },
            status: if door.status == SessionStatus::Live {
                guest.status
            } else {
                door.status
            },
            expires_at_ms: earlier(door.expires_at_ms, guest.expires_at_ms),
            descriptor: guest.descriptor,
        })
    }

    #[test]
    fn a_guest_one_minor_behind_mounts_at_its_version() {
        let guest = SessionOpened {
            version: chirograph::ProtocolVersion::V1_2,
            descriptor: chirograph::EndpointDescriptor {
                label: "guest".into(),
                projections: Vec::new(),
            },
            status: SessionStatus::Live,
            expires_at_ms: None,
        };
        let mut door = guest.clone();
        door.version = chirograph::ProtocolVersion::V1;
        assert_eq!(
            joined(door.clone(), guest.clone()).unwrap().version,
            chirograph::ProtocolVersion::V1_2
        );
        assert_eq!(
            joined(guest.clone(), door.clone()).unwrap().version,
            chirograph::ProtocolVersion::V1_2
        );
        door.version = chirograph::ProtocolVersion { major: 2, minor: 0 };
        assert!(joined(door, guest).is_err(), "majors share no wire");
    }

    #[test]
    fn the_door_status_wins_unless_it_is_live() {
        let guest = SessionOpened {
            version: chirograph::ProtocolVersion::V1,
            descriptor: chirograph::EndpointDescriptor {
                label: "guest".into(),
                projections: Vec::new(),
            },
            status: SessionStatus::Stale,
            expires_at_ms: Some(9),
        };
        let mut door = guest.clone();
        door.status = SessionStatus::Live;
        door.expires_at_ms = Some(5);
        let both = joined(door.clone(), guest.clone()).unwrap();
        assert_eq!(both.status, SessionStatus::Stale);
        assert_eq!(both.expires_at_ms, Some(5));
        door.status = SessionStatus::Revoked;
        assert_eq!(joined(door, guest).unwrap().status, SessionStatus::Revoked);
    }

    #[test]
    fn the_session_ends_at_the_earlier_bound() {
        assert_eq!(earlier(Some(5), Some(9)), Some(5));
        assert_eq!(earlier(Some(9), Some(5)), Some(5));
        assert_eq!(earlier(None, Some(5)), Some(5));
        assert_eq!(earlier(Some(5), None), Some(5));
        assert_eq!(earlier(None, None), None);
    }

    impl<K: Connect, G: SessionGate> SessionGate for GatedRelay<K, G> {
        fn open(
            &mut self,
            open: SessionOpen,
        ) -> Result<(ProjectionSession, SessionOpened), Failure> {
            let (id, admitted) = self.door.open(open.clone())?;
            match self.relay.0.borrow_mut().open_as(id.clone(), open) {
                Ok(opened) => match joined(admitted, opened) {
                    Ok(opened) => Ok((id, opened)),
                    Err(message) => {
                        self.relay.0.borrow_mut().close(&id);
                        self.door.closed(&id);
                        Err(Failure::Refused(message))
                    },
                },
                Err(error) => {
                    self.door.closed(&id);
                    Err(failure(error))
                },
            }
        }

        fn recheck(&mut self, session: &ProjectionSession) -> Result<(), Failure> {
            self.door.recheck(session)?;
            self.relay.0.borrow().status(session).map_err(failure)
        }

        /// The guest's own lapse ends the wait on its carrier.
        fn wake_on_lapse(&mut self, session: &ProjectionSession, waker: &Waker) -> bool {
            self.door.wake_on_lapse(session, waker)
        }

        fn closed(&mut self, session: &ProjectionSession) {
            self.relay.0.borrow_mut().close(session);
            self.door.closed(session);
        }
    }
}
