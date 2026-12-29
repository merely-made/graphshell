use std::sync::Arc;
use std::sync::RwLock;
use std::sync::atomic::{AtomicU32, Ordering};

use chirograph::{ProjectionSession, ResumeRequest};
use notochord::{AdmittedSession, LocalNetworkPolicy, RevocationLedger};
use tokio::io::{AsyncRead, AsyncWrite};
use tokio::task::JoinHandle;
use transport::Transport;

use crate::carrier::{
    ProjectionAcceptError, ProjectionRefusal, admit_stream, admit_stream_with, projection_alpn,
};
use crate::endpoint_catalog::{
    ResidentEndpointCatalog, ResidentEndpointCatalogError, ResidentEndpointSession,
};
use crate::lifecycle::SessionAuthority;
use crate::session_loop::{SessionLoopError, SessionSummary};
use crate::session_notices::serve_admitted_session_notifying_checked;
#[cfg(feature = "webrtc-session")]
use crate::webrtc_session::{HostedInvite, JoinError, ServedJoin, serve_webrtc_join_with};
use ostiary::route::ResidentEndpointRoute;
use insigne::delegation::SignedDelegationCertificate;
use notochord::AdmittedPrincipal;
#[cfg(feature = "webrtc-session")]
use personae::IdentityProvider;
#[cfg(feature = "webrtc-session")]
use webrtc_carrier::native::{Carrier, CarrierControl, PumpEnd};

#[derive(Debug, thiserror::Error)]
pub enum ResidentProjectionError {
    #[error(transparent)]
    Accept(#[from] ProjectionAcceptError),
    #[error(transparent)]
    Catalog(#[from] ResidentEndpointCatalogError),
    #[error("a served projection did not finish: {0}")]
    Join(String),
    #[error("no served route for this session: {0}")]
    Route(String),
}

#[derive(Clone, Debug)]
pub struct SelectedRoute {
    pub route: ResidentEndpointRoute,
    pub application: Option<String>,
}

pub type RouteSelector = Arc<
    dyn Fn(&AdmittedPrincipal, &[SignedDelegationCertificate]) -> Result<SelectedRoute, String>
        + Send
        + Sync,
>;

pub type SharedCatalog = Arc<std::sync::Mutex<ResidentEndpointCatalog>>;

#[derive(Clone)]
enum Routing {
    Fixed(ResidentEndpointRoute),
    Selected(RouteSelector),
}

#[derive(Debug)]
pub struct ServedProjection {
    subject: [u8; 32],
    session: ProjectionSession,
    handle: JoinHandle<Result<SessionSummary, SessionLoopError>>,
}

#[cfg(feature = "webrtc-session")]
#[derive(Debug)]
pub struct ServedWebRtcProjection {
    projection: ServedProjection,
    pump: tokio::task::JoinHandle<PumpEnd>,
    control: CarrierControl,
}

#[cfg(feature = "webrtc-session")]
impl ServedWebRtcProjection {
    pub fn projection(&self) -> &ServedProjection {
        &self.projection
    }

    pub async fn finish(self) -> Result<SessionSummary, ResidentWebRtcProjectionError> {
        let summary = self
            .projection
            .finished()
            .await?
            .map_err(ResidentWebRtcProjectionError::Session)?;
        match self.pump.await {
            Ok(end) if end.is_clean() => {},
            Ok(end) => return Err(ResidentWebRtcProjectionError::Pump(end.to_string())),
            Err(error) => return Err(ResidentWebRtcProjectionError::Pump(error.to_string())),
        }
        self.control
            .close()
            .await
            .map_err(|error| ResidentWebRtcProjectionError::Close(error.to_string()))?;
        Ok(summary)
    }
}

#[cfg(feature = "webrtc-session")]
#[derive(Debug, thiserror::Error)]
pub enum ResidentWebRtcProjectionError {
    #[error(transparent)]
    Join(#[from] JoinError),
    #[error(transparent)]
    Projection(#[from] ResidentProjectionError),
    #[error("the served projection ended with an error: {0}")]
    Session(SessionLoopError),
    #[error("the WebRTC frame pump ended badly: {0}")]
    Pump(String),
    #[error("the WebRTC carrier did not close cleanly: {0}")]
    Close(String),
}

impl ServedProjection {
    pub fn subject(&self) -> [u8; 32] {
        self.subject
    }

    pub fn session(&self) -> &ProjectionSession {
        &self.session
    }

    pub async fn finished(
        self,
    ) -> Result<Result<SessionSummary, SessionLoopError>, ResidentProjectionError> {
        self.handle
            .await
            .map_err(|error| ResidentProjectionError::Join(error.to_string()))
    }
}

struct LiveSession(Arc<AtomicU32>);

impl LiveSession {
    fn enter(live: Arc<AtomicU32>) -> Self {
        live.fetch_add(1, Ordering::SeqCst);
        Self(live)
    }
}

impl Drop for LiveSession {
    fn drop(&mut self) {
        self.0.fetch_sub(1, Ordering::SeqCst);
    }
}

pub struct ResidentProjectionHost {
    policy: LocalNetworkPolicy,
    routing: Routing,
    catalog: SharedCatalog,
    revocations: Arc<RwLock<RevocationLedger>>,
    live: Arc<AtomicU32>,
}

impl ResidentProjectionHost {
    pub fn new(
        policy: LocalNetworkPolicy,
        route: ResidentEndpointRoute,
        catalog: ResidentEndpointCatalog,
    ) -> Self {
        Self {
            policy,
            routing: Routing::Fixed(route),
            catalog: Arc::new(std::sync::Mutex::new(catalog)),
            revocations: Arc::new(RwLock::new(RevocationLedger::new())),
            live: Arc::new(AtomicU32::new(0)),
        }
    }

    pub fn selecting(
        policy: LocalNetworkPolicy,
        catalog: ResidentEndpointCatalog,
        selector: RouteSelector,
    ) -> Self {
        Self {
            policy,
            routing: Routing::Selected(selector),
            catalog: Arc::new(std::sync::Mutex::new(catalog)),
            revocations: Arc::new(RwLock::new(RevocationLedger::new())),
            live: Arc::new(AtomicU32::new(0)),
        }
    }

    pub fn catalog(&self) -> SharedCatalog {
        Arc::clone(&self.catalog)
    }

    pub fn revocations(&self) -> &Arc<RwLock<RevocationLedger>> {
        &self.revocations
    }

    pub fn live_sessions(&self) -> u32 {
        self.live.load(Ordering::SeqCst)
    }

    pub async fn accept_one<T, N>(
        &mut self,
        transport: &T,
        now_ms: N,
    ) -> Result<Result<ServedProjection, ProjectionRefusal>, ResidentProjectionError>
    where
        T: Transport,
        N: Fn() -> u64 + Send + 'static,
    {
        let accepted = transport
            .accept(projection_alpn())
            .await
            .map_err(ProjectionAcceptError::from)?;
        let (stream, facts) = accepted.into_session();
        let admission_ledger = self
            .revocations
            .read()
            .expect("the revocation ledger lock is never poisoned by this host")
            .clone();
        let live = self.live.load(Ordering::SeqCst);
        let outcome = match &self.routing {
            Routing::Fixed(_) => {
                admit_stream(stream, &facts, &self.policy, &admission_ledger, now_ms(), live)
                    .await?
            },
            Routing::Selected(selector) => {
                let selector = Arc::clone(selector);
                let serves =
                    move |principal: &AdmittedPrincipal, chain: &[SignedDelegationCertificate]| {
                        selector(principal, chain).is_ok()
                    };
                admit_stream_with(
                    stream,
                    &facts,
                    &self.policy,
                    &admission_ledger,
                    now_ms(),
                    live,
                    &serves,
                )
                .await?
            },
        };
        let admitted = match outcome {
            Ok(session) => session,
            Err(refusal) => return Ok(Err(refusal)),
        };
        self.serve_admitted(admitted, now_ms).map(Ok)
    }

    pub fn serve_admitted<S, N>(
        &mut self,
        admitted: AdmittedSession<S>,
        now_ms: N,
    ) -> Result<ServedProjection, ResidentProjectionError>
    where
        S: AsyncRead + AsyncWrite + Send + Unpin + 'static,
        N: Fn() -> u64 + Send + 'static,
    {
        self.serve_admitted_checked(admitted, now_ms, || true)
    }

    /// Recheck the host's live membership constraint in addition to the
    /// retained chain's expiry and revocation, including after a blocked read.
    pub fn serve_admitted_checked<S, N, L>(
        &mut self,
        mut admitted: AdmittedSession<S>,
        now_ms: N,
        is_live: L,
    ) -> Result<ServedProjection, ResidentProjectionError>
    where
        S: AsyncRead + AsyncWrite + Send + Unpin + 'static,
        N: Fn() -> u64 + Send + 'static,
        L: Fn() -> bool + Send + 'static,
    {
        if !is_live() {
            return Err(ResidentProjectionError::Route("membership changed".into()));
        }
        let authority = SessionAuthority::retain_admitted(&admitted);
        let (route, application) = match &self.routing {
            Routing::Fixed(route) => (route.clone(), None),
            Routing::Selected(selector) => {
                let selected = selector(&admitted.principal, &admitted.claims.delegations)
                    .map_err(ResidentProjectionError::Route)?;
                (selected.route, selected.application)
            },
        };
        let mut context = authority.endpoint_context();
        if let Some(application) = application {
            context = context.with_application(application);
        }
        let subject = context.subject();
        let session = context.session().clone();

        let mut endpoint = self
            .catalog
            .lock()
            .expect("the catalog lock is never poisoned by this host")
            .open(route.id(), &context)?;

        let interval = route.notice_poll_interval();
        let revocations = Arc::clone(&self.revocations);
        let live = LiveSession::enter(Arc::clone(&self.live));
        let handle = tokio::spawn(async move {
            let _live = live;
            let mut resume = |endpoint: &mut ResidentEndpointSession, request: ResumeRequest| {
                endpoint.resume(request)
            };
            serve_admitted_session_notifying_checked(
                &mut admitted,
                &authority,
                &revocations,
                &mut endpoint,
                &mut resume,
                now_ms,
                interval,
                move |_| is_live(),
            )
            .await
        });

        Ok(ServedProjection {
            subject,
            session,
            handle,
        })
    }
}

#[cfg(feature = "webrtc-session")]
#[allow(clippy::too_many_arguments)]
pub async fn admit_webrtc_catalog<P, N>(
    host: &Arc<tokio::sync::Mutex<ResidentProjectionHost>>,
    carrier: Carrier,
    provider: &P,
    hosted: &mut HostedInvite,
    root_authority: [u8; 32],
    delegation_ttl_ms: u64,
    now_ms: N,
) -> Result<ServedWebRtcProjection, ResidentWebRtcProjectionError>
where
    P: IdentityProvider,
    N: Fn() -> u64 + Send + 'static,
{
    let (policy, admission_ledger, active_sessions, selector) = {
        let host = host.lock().await;
        let ledger = host
            .revocations
            .read()
            .expect("the revocation ledger lock is never poisoned by this host")
            .clone();
        let selector = match &host.routing {
            Routing::Fixed(_) => None,
            Routing::Selected(selector) => Some(Arc::clone(selector)),
        };
        (host.policy.clone(), ledger, host.live_sessions(), selector)
    };
    let serves = move |principal: &AdmittedPrincipal, chain: &[SignedDelegationCertificate]| {
        match &selector {
            Some(selector) => selector(principal, chain).is_ok(),
            None => crate::admission::serves_action(principal),
        }
    };
    let joined = serve_webrtc_join_with(
        carrier,
        provider,
        hosted,
        &policy,
        &admission_ledger,
        root_authority,
        delegation_ttl_ms,
        now_ms(),
        active_sessions,
        &serves,
    )
    .await?;
    let ServedJoin {
        session,
        pump,
        control,
    } = joined;
    let projection = host.lock().await.serve_admitted(session, now_ms)?;
    Ok(ServedWebRtcProjection {
        projection,
        pump,
        control,
    })
}

#[cfg(test)]
mod tests;
