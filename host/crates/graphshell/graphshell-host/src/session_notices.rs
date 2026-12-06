// Copyright 2026 Mark Alan Boykin
// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.
// SPDX-License-Identifier: MPL-2.0

//! C3: the revision bell on an admitted session.
//!
//! [`crate::session_loop`] answers what a peer asks. This adds the half a
//! remote projection needs and a request/response loop cannot express: telling
//! a client the scene moved when nothing was asked.
//!
//! Stdio has had this since `serve_resumable_notifying`, and the admitted loop
//! did not, which meant a remote client's `wait_for_notice` waited on a frame
//! that was never going to come. Two peers editing one document is exactly the
//! case that needs it: without a bell, the second peer sees the first peer's
//! edit only when it next happens to ask.
//!
//! ## Why this is not a second loop
//!
//! The loop is [`crate::session_loop`]'s, with a poller passed in. Authority
//! rechecks, lapse handling, the session plane, and the framing stay in one
//! place, because a notice lane is a reason to poll between reads rather than
//! a reason to own a second copy of the rules.

use std::fmt::Display;
use std::sync::RwLock;
use std::time::Duration;

use chirograph::{ResumeReply, ResumeRequest};
use graphshell_endpoint::{
    IntentSink, PresentationSource, ProjectionCatalog, ProjectionNoticeSource, ProjectionSource,
};
use notochord::{AdmittedSession, RevocationLedger};
use tokio::io::{AsyncRead, AsyncWrite};

use crate::lifecycle::SessionAuthority;
use crate::session_loop::{SessionLoopError, SessionSummary, serve_admitted_session_with};

/// Serve one admitted session, ringing when the endpoint has news.
///
/// `poll_interval` sets the idle read timer. When it expires, the session
/// polls the endpoint again as soon as the executor schedules it. The endpoint's
/// own watcher keeps its own schedule.
pub async fn serve_admitted_session_notifying<E, S, F, N, RF>(
    session: &mut AdmittedSession<S>,
    authority: &SessionAuthority,
    revocations: &RwLock<RevocationLedger>,
    endpoint: &mut E,
    resume: &mut F,
    now_ms: N,
    poll_interval: Duration,
) -> Result<SessionSummary, SessionLoopError>
where
    E: ProjectionCatalog
        + ProjectionSource
        + PresentationSource
        + IntentSink
        + ProjectionNoticeSource,
    <E as ProjectionSource>::Error: Display,
    <E as PresentationSource>::Error: Display,
    <E as IntentSink>::Error: Display,
    <E as ProjectionNoticeSource>::Error: Display,
    S: AsyncRead + AsyncWrite + Unpin,
    F: FnMut(&mut E, ResumeRequest) -> Result<ResumeReply, RF>,
    RF: Into<chirograph::CarrierFailure>,
    N: Fn() -> u64,
{
    serve_admitted_session_with(
        session,
        authority,
        revocations,
        endpoint,
        resume,
        now_ms,
        Some((poll_interval, |endpoint: &mut E| {
            endpoint.poll_notice().map_err(|error| error.to_string())
        })),
        |_| true,
    )
    .await
}

/// Serve a notifying session while checking the owner's live lease before dispatch and replies.
pub async fn serve_admitted_session_notifying_checked<E, S, F, N, L, RF>(
    session: &mut AdmittedSession<S>,
    authority: &SessionAuthority,
    revocations: &RwLock<RevocationLedger>,
    endpoint: &mut E,
    resume: &mut F,
    now_ms: N,
    poll_interval: Duration,
    is_live: L,
) -> Result<SessionSummary, SessionLoopError>
where
    E: ProjectionCatalog
        + ProjectionSource
        + PresentationSource
        + IntentSink
        + ProjectionNoticeSource,
    <E as ProjectionSource>::Error: Display,
    <E as PresentationSource>::Error: Display,
    <E as IntentSink>::Error: Display,
    <E as ProjectionNoticeSource>::Error: Display,
    S: AsyncRead + AsyncWrite + Unpin,
    F: FnMut(&mut E, ResumeRequest) -> Result<ResumeReply, RF>,
    RF: Into<chirograph::CarrierFailure>,
    N: Fn() -> u64,
    L: Fn(&E) -> bool,
{
    serve_admitted_session_with(
        session,
        authority,
        revocations,
        endpoint,
        resume,
        now_ms,
        Some((poll_interval, |endpoint: &mut E| {
            endpoint.poll_notice().map_err(|e| e.to_string())
        })),
        is_live,
    )
    .await
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::admission::{CONNECT_ACTION, GRAPHSHELL_DOMAIN, PROJECTION_SERVICE};
    use crate::network_carrier::{CarrierRuntime, NetworkCarrier};
    use crate::session_loop::SessionEnd;
    use chirograph::{
        CapabilityProfile, Carrier, CarrierNotice, CarrierOutput, CarrierRequestBody,
        CarrierResponseBody, EndpointDescriptor, IntentInvocation, IntentResult, ProjectionRequest,
        ProjectionSession, ProjectionSnapshot, ProtocolVersion, ResourceRequest, ResourceResponse,
        Revision, SceneEpoch, SessionOpen,
    };
    use insigne::delegation::{
        CapabilityScope, DelegationCertificate, DelegationParent, SignedDelegationCertificate,
    };
    use notochord::{
        AdmittedPrincipal, CarrierKind, NetworkId, ProfileRef, RequestedAction, SessionClaims,
        SessionFacts, TrafficClass,
    };
    use personae::delegation::Issue;
    use personae::{IdentityProvider, InMemoryProvider};
    use std::collections::VecDeque;
    use tokio::io::DuplexStream;
    use tokio::runtime::Runtime;

    const NOW_MS: u64 = 50;
    const EXPIRY_MS: u64 = 100;
    const ROOT_AUTHORITY: [u8; 32] = [7; 32];
    const NETWORK: [u8; 32] = [3; 32];

    fn owner() -> InMemoryProvider {
        InMemoryProvider::from_seed([1; 32])
    }

    fn viewer() -> InMemoryProvider {
        InMemoryProvider::from_seed([4; 32])
    }

    fn grant() -> SignedDelegationCertificate {
        SignedDelegationCertificate::issue(
            &owner(),
            DelegationCertificate::new(
                DelegationParent::Root(ROOT_AUTHORITY),
                owner().master_public_key().to_bytes(),
                viewer().master_public_key().to_bytes(),
                CapabilityScope {
                    domain: GRAPHSHELL_DOMAIN.into(),
                    resource: NETWORK.to_vec(),
                    path_prefix: PROJECTION_SERVICE.into(),
                    actions: [CONNECT_ACTION.to_string()].into_iter().collect(),
                },
                5,
                10,
                Some(EXPIRY_MS),
                1,
                [1; 32],
            ),
        )
        .expect("issue certificate")
    }

    fn principal() -> AdmittedPrincipal {
        AdmittedPrincipal {
            subject: viewer().master_public_key().to_bytes(),
            class: TrafficClass::Interactive,
            session_id: [21; 32],
            action: RequestedAction {
                domain: GRAPHSHELL_DOMAIN.to_string(),
                path: PROJECTION_SERVICE.to_string(),
                action: CONNECT_ACTION.to_string(),
            },
        }
    }

    fn admitted(stream: DuplexStream) -> AdmittedSession<DuplexStream> {
        AdmittedSession {
            stream,
            principal: principal(),
            claims: SessionClaims {
                wire_version: 1,
                network: NetworkId(NETWORK),
                profile: ProfileRef {
                    id: "mere.base".into(),
                    revision: 1,
                },
                action: principal().action,
                class: TrafficClass::Interactive,
                subject: viewer().master_public_key().to_bytes(),
                delegations: vec![grant()],
            },
            facts: SessionFacts::new(b"mere/graphshell/v1", CarrierKind::Iroh),
            limits: Default::default(),
        }
    }

    fn notice(revision: u64) -> CarrierNotice {
        CarrierNotice {
            session: ProjectionSession("fixture:scene".into()),
            epoch: SceneEpoch(3),
            revision: Revision(revision),
        }
    }

    /// Each entry is one poll's result. An empty poll leaves later notices queued.
    struct RingingEndpoint {
        pending: VecDeque<Option<CarrierNotice>>,
    }

    #[derive(Debug)]
    struct StubError;

    impl Display for StubError {
        fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
            write!(f, "stub endpoint")
        }
    }

    impl ProjectionCatalog for RingingEndpoint {
        fn describe(&self) -> EndpointDescriptor {
            EndpointDescriptor {
                label: "ringing".into(),
                projections: Vec::new(),
            }
        }
    }

    impl ProjectionSource for RingingEndpoint {
        type Error = StubError;
        fn snapshot(&mut self, _: ProjectionRequest) -> Result<ProjectionSnapshot, StubError> {
            Err(StubError)
        }
    }

    impl PresentationSource for RingingEndpoint {
        type Error = StubError;
        fn resource(&mut self, _: ResourceRequest) -> Result<ResourceResponse, StubError> {
            Err(StubError)
        }
    }

    impl IntentSink for RingingEndpoint {
        type Error = StubError;
        fn invoke(&mut self, _: IntentInvocation) -> Result<IntentResult, StubError> {
            Ok(IntentResult::Accepted)
        }
    }

    impl ProjectionNoticeSource for RingingEndpoint {
        type Error = StubError;
        fn poll_notice(&mut self) -> Result<Option<CarrierNotice>, StubError> {
            Ok(self.pending.pop_front().flatten())
        }
    }

    fn open_body() -> CarrierRequestBody {
        CarrierRequestBody::Open(Box::new(SessionOpen {
            version: ProtocolVersion { major: 1, minor: 0 },
            capabilities: CapabilityProfile::default(),
        }))
    }

    async fn serve(
        stream: DuplexStream,
        mut endpoint: RingingEndpoint,
        interval: Duration,
    ) -> SessionSummary {
        let mut session = admitted(stream);
        let mut resume = |_: &mut RingingEndpoint, _: ResumeRequest| Err("no resume".to_string());
        serve_admitted_session_notifying(
            &mut session,
            &SessionAuthority::retain(principal(), vec![grant()]),
            &RwLock::new(RevocationLedger::new()),
            &mut endpoint,
            &mut resume,
            || NOW_MS,
            interval,
        )
        .await
        .unwrap()
    }

    /// Serve `endpoint` with a notice lane, driving it from a real
    /// `NetworkCarrier` on a blocking thread: the two halves of C3 against
    /// each other, in the shape production uses.
    fn with_served<T>(
        pending: Vec<CarrierNotice>,
        client: impl FnOnce(&mut NetworkCarrier<DuplexStream>) -> T + Send + 'static,
    ) -> (T, SessionSummary)
    where
        T: Send + 'static,
    {
        let runtime = Runtime::new().unwrap();
        let (near, far) = tokio::io::duplex(64 * 1024);
        let endpoint = RingingEndpoint {
            pending: pending.into_iter().map(Some).collect(),
        };
        let served = runtime.spawn(serve(far, endpoint, Duration::from_millis(10)));

        let mut carrier =
            NetworkCarrier::over(near, CarrierRuntime::borrowed(runtime.handle().clone()));
        let outcome = client(&mut carrier);
        let summary = runtime.block_on(served).unwrap();
        (outcome, summary)
    }

    #[test]
    fn a_quiet_peer_still_hears_the_bell() {
        // The gap this module closes. The client asks nothing and waits; the
        // endpoint's revision has to reach it anyway.
        let (heard, summary) = with_served(vec![notice(2)], |carrier| {
            let heard = carrier.wait_for_notice().unwrap();
            carrier.request(CarrierRequestBody::Close).unwrap();
            heard
        });
        assert_eq!(heard, notice(2));
        assert_eq!(summary.end, SessionEnd::Closed);
    }

    #[test]
    fn a_bell_rung_between_requests_arrives_without_waiting_for_the_interval() {
        // The busy-client case: a peer sending faster than the poll interval
        // would never let the timeout arm fire, so the loop polls before each
        // read as well. The notice rides ahead of the next response.
        let (notices, summary) = with_served(vec![notice(4)], |carrier| {
            carrier.request(open_body()).unwrap();
            carrier.request(CarrierRequestBody::Close).unwrap();
            let mut seen = Vec::new();
            while let Some(notice) = carrier.take_notice() {
                seen.push(notice);
            }
            seen
        });
        assert_eq!(notices, vec![notice(4)]);
        assert_eq!(summary.end, SessionEnd::Closed);
    }

    // Called with Tokio time paused. Read the actual wire frames from a silent
    // peer, so advancing even one extra poll interval is observable.
    async fn assert_idle_notices(
        pending: VecDeque<Option<CarrierNotice>>,
        expected: &[CarrierNotice],
        wakes: u32,
    ) {
        let interval = Duration::from_millis(10);
        let (peer, server) = tokio::io::duplex(1024);
        let listen = async move {
            let mut reader = crate::wire::ItemReader::new(peer);
            let started = tokio::time::Instant::now();
            for notice in expected {
                let frame = reader
                    .next::<CarrierOutput>()
                    .await
                    .expect("read notice")
                    .expect("peer closed before the notice")
                    .expect("decode notice");
                assert_eq!(frame, CarrierOutput::Notice(notice.clone()));
            }
            assert_eq!(started.elapsed(), interval * wakes);
        };
        let endpoint = RingingEndpoint { pending };
        let (summary, received) = tokio::join!(
            serve(server, endpoint, interval),
            tokio::time::timeout(interval * (wakes + 1), listen),
        );
        received.expect("notices missing at the expected idle wake");
        assert_eq!(summary.answered, 0);
        assert_eq!(summary.end, SessionEnd::Disconnected);
    }

    #[tokio::test(start_paused = true)]
    async fn the_endpoint_is_asked_even_while_no_request_is_in_flight() {
        // The initial poll and first idle poll find nothing.
        assert_idle_notices([None, None, Some(notice(2))].into(), &[notice(2)], 2).await;
    }

    #[tokio::test(start_paused = true)]
    async fn every_pending_notice_is_flushed_in_one_wake_rather_than_one_per_interval() {
        // An empty initial poll forces an idle wake. All three revisions must
        // reach the wire on that wake, in order, before time advances again.
        assert_idle_notices(
            [None, Some(notice(2)), Some(notice(3)), Some(notice(4))].into(),
            &[notice(2), notice(3), notice(4)],
            1,
        )
        .await;
    }

    #[test]
    fn a_response_still_reaches_the_client_that_asked_for_it() {
        // The lane must not cost the loop its day job.
        let (opened, summary) = with_served(vec![notice(2)], |carrier| {
            let opened = carrier.request(open_body()).unwrap();
            carrier.request(CarrierRequestBody::Close).unwrap();
            opened
        });
        match opened {
            CarrierResponseBody::Opened(opened) => assert_eq!(opened.descriptor.label, "ringing"),
            other => panic!("expected an opened session, got {other:?}"),
        }
        assert_eq!(summary.answered, 2);
    }
}
