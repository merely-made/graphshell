use notochord::{
    AdmittedSession, DenyReason, IoHandshakeError, LocalNetworkPolicy, NetworkId, ProfileRef,
    RevocationLedger, ServiceAccess, ServiceRule, SessionFacts, SessionHello, TrustedRoot,
    read_frame, write_frame,
};
use std::time::Duration;
use tokio::io::{AsyncRead, AsyncWrite, AsyncWriteExt};
use tokio::time::{Instant, timeout_at};
use transport::{AcceptedSession, Alpn, Transport, TransportError};

pub use crate::admission::ActionCheck;
use crate::admission::{
    CONNECT_ACTION, GRAPHSHELL_DOMAIN, PROJECTION_PROTOCOL, PROJECTION_SERVICE, admit_session_with,
    serves_admitted,
};

pub fn projection_alpn() -> Alpn {
    Alpn::from_bytes(PROJECTION_PROTOCOL)
}

pub fn projection_policy(
    network: NetworkId,
    trusted_roots: Vec<TrustedRoot>,
    accepted_profiles: Vec<ProfileRef>,
    max_sessions: Option<u32>,
) -> LocalNetworkPolicy {
    let mut policy = LocalNetworkPolicy::closed(network);
    policy.trusted_roots = trusted_roots;
    policy.accepted_profiles = accepted_profiles;
    policy.services.insert(
        PROJECTION_SERVICE.to_string(),
        ServiceRule::new(
            ServiceAccess::MemberOnly,
            GRAPHSHELL_DOMAIN,
            [CONNECT_ACTION],
            false,
            max_sessions,
        ),
    );
    policy
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ProjectionRefusal {
    NotAdmitted(DenyReason),
}

#[derive(Debug, thiserror::Error)]
pub enum ProjectionAcceptError {
    #[error("projection carrier accept failed: {0}")]
    Carrier(#[from] TransportError),
    #[error(transparent)]
    Handshake(#[from] IoHandshakeError),
}

pub async fn accept_projection_session<T: Transport>(
    transport: &T,
    policy: &LocalNetworkPolicy,
    ledger: &RevocationLedger,
    now_ms: u64,
    active_sessions: u32,
) -> Result<Result<AdmittedSession<T::Stream>, ProjectionRefusal>, ProjectionAcceptError> {
    accept_projection_session_with(
        transport,
        policy,
        ledger,
        now_ms,
        active_sessions,
        &serves_admitted,
    )
    .await
}

pub async fn accept_projection_session_with<T: Transport>(
    transport: &T,
    policy: &LocalNetworkPolicy,
    ledger: &RevocationLedger,
    now_ms: u64,
    active_sessions: u32,
    serves: ActionCheck<'_>,
) -> Result<Result<AdmittedSession<T::Stream>, ProjectionRefusal>, ProjectionAcceptError> {
    let accepted = transport.accept(projection_alpn()).await?;
    let (stream, facts) = accepted.into_session();
    admit_stream_with(
        stream,
        &facts,
        policy,
        ledger,
        now_ms,
        active_sessions,
        serves,
    )
    .await
}

pub async fn admit_accepted_session<S>(
    accepted: AcceptedSession<S>,
    policy: &LocalNetworkPolicy,
    ledger: &RevocationLedger,
    now_ms: u64,
    active_sessions: u32,
) -> Result<Result<AdmittedSession<S>, ProjectionRefusal>, ProjectionAcceptError>
where
    S: AsyncRead + AsyncWrite + Unpin,
{
    let (stream, facts) = accepted.into_session();
    admit_stream(stream, &facts, policy, ledger, now_ms, active_sessions).await
}

pub async fn admit_stream<S>(
    stream: S,
    facts: &SessionFacts,
    policy: &LocalNetworkPolicy,
    ledger: &RevocationLedger,
    now_ms: u64,
    active_sessions: u32,
) -> Result<Result<AdmittedSession<S>, ProjectionRefusal>, ProjectionAcceptError>
where
    S: AsyncRead + AsyncWrite + Unpin,
{
    admit_stream_with(
        stream,
        facts,
        policy,
        ledger,
        now_ms,
        active_sessions,
        &serves_admitted,
    )
    .await
}

pub async fn admit_stream_with<S>(
    stream: S,
    facts: &SessionFacts,
    policy: &LocalNetworkPolicy,
    ledger: &RevocationLedger,
    now_ms: u64,
    active_sessions: u32,
    serves: ActionCheck<'_>,
) -> Result<Result<AdmittedSession<S>, ProjectionRefusal>, ProjectionAcceptError>
where
    S: AsyncRead + AsyncWrite + Unpin,
{
    exchange_hello(stream, facts, policy, |hello| {
        admit_session_with(policy, ledger, hello, facts, now_ms, active_sessions, serves)
    }).await
}

/// A place uses its own signed directory, not a link supplied by the visitor.
/// An unknown carrier never falls back to ordinary admission.
pub async fn admit_place_stream<S>(
    stream: S,
    facts: &SessionFacts,
    policy: &LocalNetworkPolicy,
    ledger: &RevocationLedger,
    now_ms: u64,
    active_sessions: u32,
    link: Option<insigne::delegation::PlaceLink<'_>>,
) -> Result<Result<AdmittedSession<S>, ProjectionRefusal>, ProjectionAcceptError>
where
    S: AsyncRead + AsyncWrite + Unpin,
{
    exchange_hello(stream, facts, policy, |hello| {
        if let Some(link) = link {
            let outcome = notochord::admit_place(
                policy, ledger, hello, facts, now_ms, active_sessions, link,
            );
            if !matches!(&outcome.1, Ok(principal) if !crate::admission::serves_action(principal)) {
                return outcome;
            }
        }
        crate::admission::unserved_refusal(policy, ledger, hello, facts, now_ms, active_sessions)
    }).await
}

async fn exchange_hello<S>(
    mut stream: S,
    facts: &SessionFacts,
    policy: &LocalNetworkPolicy,
    decide: impl FnOnce(&[u8]) -> (Vec<u8>, Result<notochord::AdmittedPrincipal, DenyReason>),
) -> Result<Result<AdmittedSession<S>, ProjectionRefusal>, ProjectionAcceptError>
where
    S: AsyncRead + AsyncWrite + Unpin,
{
    let limits = policy.limits.clamped();
    let deadline = Instant::now() + Duration::from_millis(u64::from(limits.deadline_ms));
    let exchange = async {
        let hello = read_frame(&mut stream, limits.max_hello_bytes).await?;
        let (reply, outcome) = decide(&hello);
        write_frame(&mut stream, &reply, limits.max_reply_bytes).await?;
        Ok::<_, IoHandshakeError>((hello, outcome))
    };
    let (hello, outcome) = timeout_at(deadline, exchange)
        .await
        .map_err(|elapsed| IoHandshakeError::Transport(elapsed.into()))??;

    match outcome {
        Ok(principal) => {
            let claims = SessionHello::decode(&hello, &limits)
                .map_err(IoHandshakeError::from)?
                .claims();
            Ok(Ok(AdmittedSession {
                stream,
                principal,
                claims,
                facts: facts.clone(),
                limits,
            }))
        },
        Err(reason) => {
            let _ = timeout_at(deadline, stream.shutdown()).await;
            Ok(Err(ProjectionRefusal::NotAdmitted(reason)))
        },
    }
}

#[cfg(test)]
mod tests;
