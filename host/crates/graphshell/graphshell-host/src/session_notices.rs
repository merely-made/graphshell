use std::fmt::Display;
use std::sync::RwLock;
use std::time::Duration;

use chirograph::{ResumeReply, ResumeRequest};
use graphshell_endpoint::{
    IntentSink, PresentationSource, ProjectionCatalog, ProjectionNoticeSource, ProjectionSource,
};
use notochord::{AdmittedSession, RevocationLedger};
use tokio::io::{AsyncRead, AsyncWrite};

use crate::endpoint_catalog::ResidentEndpointSession;
use crate::lifecycle::SessionAuthority;
use crate::session_loop::{SessionLoopError, SessionSummary, serve_admitted_session_with};

/// Bind resume to the same Open as Snapshot on all three resident doors.
pub async fn serve_resident_session<S, N, L>(
    session: &mut AdmittedSession<S>,
    authority: &SessionAuthority,
    revocations: &RwLock<RevocationLedger>,
    endpoint: &mut ResidentEndpointSession,
    now_ms: N,
    poll_interval: Duration,
    is_live: L,
) -> Result<SessionSummary, SessionLoopError>
where
    S: AsyncRead + AsyncWrite + Unpin,
    N: Fn() -> u64,
    L: Fn(&ResidentEndpointSession) -> bool,
{
    serve_admitted_session_with(
        session,
        authority,
        revocations,
        endpoint,
        &mut ResidentEndpointSession::resume_at,
        now_ms,
        Some((poll_interval, |ep: &mut ResidentEndpointSession| {
            ep.poll_notice().map_err(|error| error.to_string())
        })),
        move |ep| ep.is_live() && is_live(ep),
    )
    .await
}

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
        &mut |endpoint: &mut E, request, _| resume(endpoint, request),
        now_ms,
        Some((poll_interval, |endpoint: &mut E| {
            endpoint.poll_notice().map_err(|error| error.to_string())
        })),
        |_| true,
    )
    .await
}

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
        &mut |endpoint: &mut E, request, _| resume(endpoint, request),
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

    #[tokio::test]
    async fn withdrawal_while_reading_stops_the_request_before_dispatch() {
        use std::cell::Cell;
        use tokio::io::AsyncWriteExt;

        let live = Cell::new(true);
        let (mut peer, server) = tokio::io::duplex(4096);
        let mut session = admitted(server);
        let authority = SessionAuthority::retain_admitted(&session);
        let endpoint = &mut RingingEndpoint { pending: VecDeque::new() };
        let ledger = RwLock::new(RevocationLedger::new());
        let mut resume = |_: &mut RingingEndpoint, _: ResumeRequest| -> Result<ResumeReply, String> {
            panic!("a removed client reached the endpoint")
        };
        let serve = serve_admitted_session_notifying_checked(
            &mut session, &authority, &ledger, endpoint, &mut resume, || NOW_MS,
            Duration::from_secs(1), |_| live.get(),
        );
        let revoke_and_send = async {
            live.set(false);
            let request = chirograph::CarrierRequest {
                id: 1,
                body: CarrierRequestBody::Resume(ResumeRequest {
                    session: authority.session().clone(),
                    epoch: SceneEpoch(1),
                    revision: Revision(1),
                    engine_revision: None,
                }),
            };
            let frame = chirograph::wire::encode(&request).unwrap();
            peer.write_all(&frame).await.unwrap();
            peer.shutdown().await.unwrap();
        };
        // Poll the server first so the withdrawal happens inside its read.
        let (result, ()) = tokio::join!(biased; serve, revoke_and_send);
        let summary = result.unwrap();
        assert_eq!(summary.answered, 0);
        assert_eq!(summary.end, SessionEnd::Disconnected);
    }

    #[tokio::test]
    async fn an_expired_session_gets_no_queued_notices() {
        let (mut peer, server) = tokio::io::duplex(4096);
        let mut session = admitted(server);
        let authority = SessionAuthority::retain_admitted(&session);
        let mut endpoint = RingingEndpoint { pending: [Some(notice(2))].into() };
        let mut resume = |_: &mut RingingEndpoint, _: ResumeRequest| Err("no resume".to_string());
        tokio::io::AsyncWriteExt::shutdown(&mut peer).await.unwrap();
        let summary = serve_admitted_session_notifying(
            &mut session, &authority, &RwLock::new(RevocationLedger::new()),
            &mut endpoint, &mut resume, || EXPIRY_MS + 1, Duration::from_millis(10),
        ).await.unwrap();
        assert!(matches!(summary.end, SessionEnd::Lapsed(_)));
        drop(session);
        let mut received = Vec::new();
        tokio::io::AsyncReadExt::read_to_end(&mut peer, &mut received).await.unwrap();
        assert!(received.is_empty());
    }

    #[test]
    fn a_quiet_peer_still_hears_the_bell() {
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
        assert_idle_notices([None, None, Some(notice(2))].into(), &[notice(2)], 2).await;
    }

    #[tokio::test(start_paused = true)]
    async fn every_pending_notice_is_flushed_in_one_wake_rather_than_one_per_interval() {
        assert_idle_notices(
            [None, Some(notice(2)), Some(notice(3)), Some(notice(4))].into(),
            &[notice(2), notice(3), notice(4)],
            1,
        )
        .await;
    }

    #[test]
    fn a_response_still_reaches_the_client_that_asked_for_it() {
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
