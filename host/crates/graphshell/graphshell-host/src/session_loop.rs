use chirograph::{
    CarrierFailure, CarrierNotice, CarrierOutput, CarrierRequest, CarrierResponse,
    CarrierResponseBody, ResumeReply, ResumeRequest, SessionOpened, SessionStatus,
};
use graphshell_endpoint::{
    IntentSink, PresentationSource, ProjectionCatalog, ProjectionSource, SessionPlaneVerb,
    dispatch_common,
};
use notochord::{AdmittedSession, RevocationLedger};
use std::fmt::Display;
use std::sync::RwLock;
use std::time::Duration;
use tokio::io::{AsyncRead, AsyncWrite, AsyncWriteExt};

use crate::lifecycle::{Lapse, SessionAuthority};
use crate::wire::{self, ItemReader};

pub const LARGEST_REQUEST: usize = 16 * 1024 * 1024;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SessionEnd {
    Closed,
    Suspended,
    Disconnected,
    Lapsed(Lapse),
}

impl SessionEnd {
    pub fn status(self) -> SessionStatus {
        match self {
            SessionEnd::Closed | SessionEnd::Suspended => SessionStatus::Stale,
            SessionEnd::Disconnected => SessionStatus::Disconnected,
            SessionEnd::Lapsed(Lapse::Expired { .. }) => SessionStatus::Expired,
            SessionEnd::Lapsed(Lapse::Revoked) => SessionStatus::Revoked,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct SessionSummary {
    pub answered: u64,
    pub end: SessionEnd,
}

#[derive(Debug, thiserror::Error)]
pub enum SessionLoopError {
    #[error("session transport failed: {0}")]
    Transport(#[from] std::io::Error),
    #[error("endpoint notice source failed: {0}")]
    Notices(String),
}

pub(crate) type NoNotices<E> = fn(&mut E) -> Result<Option<CarrierNotice>, String>;

pub async fn serve_admitted_session<E, S, F, N, RF>(
    session: &mut AdmittedSession<S>,
    authority: &SessionAuthority,
    revocations: &RwLock<RevocationLedger>,
    endpoint: &mut E,
    resume: &mut F,
    now_ms: N,
) -> Result<SessionSummary, SessionLoopError>
where
    E: ProjectionCatalog + ProjectionSource + PresentationSource + IntentSink,
    <E as ProjectionSource>::Error: Display,
    <E as PresentationSource>::Error: Display,
    <E as IntentSink>::Error: Display,
    S: AsyncRead + AsyncWrite + Unpin,
    F: FnMut(&mut E, ResumeRequest) -> Result<ResumeReply, RF>,
    RF: Into<CarrierFailure>,
    N: Fn() -> u64,
{
    serve_admitted_session_with(
        session,
        authority,
        revocations,
        endpoint,
        resume,
        now_ms,
        None::<(Duration, NoNotices<E>)>,
        |_| true,
    )
    .await
}

pub(crate) async fn serve_admitted_session_with<E, S, F, N, P, L, RF>(
    session: &mut AdmittedSession<S>,
    authority: &SessionAuthority,
    revocations: &RwLock<RevocationLedger>,
    endpoint: &mut E,
    resume: &mut F,
    now_ms: N,
    mut notices: Option<(Duration, P)>,
    is_live: L,
) -> Result<SessionSummary, SessionLoopError>
where
    E: ProjectionCatalog + ProjectionSource + PresentationSource + IntentSink,
    <E as ProjectionSource>::Error: Display,
    <E as PresentationSource>::Error: Display,
    <E as IntentSink>::Error: Display,
    S: AsyncRead + AsyncWrite + Unpin,
    F: FnMut(&mut E, ResumeRequest) -> Result<ResumeReply, RF>,
    RF: Into<CarrierFailure>,
    N: Fn() -> u64,
    P: FnMut(&mut E) -> Result<Option<CarrierNotice>, String>,
    L: Fn(&E) -> bool,
{
    let (reader, mut writer) = tokio::io::split(&mut session.stream);
    let mut items = ItemReader::limited(reader, LARGEST_REQUEST);
    let mut answered = 0u64;

    let end = 'session: loop {
        if !is_live(endpoint) {
            break SessionEnd::Disconnected;
        }
        if let Some((_, poll)) = notices.as_mut() {
            while let Some(notice) = poll(endpoint).map_err(SessionLoopError::Notices)? {
                if !is_live(endpoint) {
                    break 'session SessionEnd::Disconnected;
                }
                let lapse = {
                    let ledger = revocations.read().expect("the session ledger is not poisoned");
                    authority.lapse(&ledger, now_ms())
                };
                if let Some(lapse) = lapse {
                    break 'session SessionEnd::Lapsed(lapse);
                }
                write_notice(&mut writer, &notice).await?;
            }
        }

        let read = match notices.as_ref() {
            None => items.next::<CarrierRequest>().await?,
            Some((interval, _)) => {
                match tokio::time::timeout(*interval, items.next::<CarrierRequest>()).await {
                    Ok(read) => read?,
                    Err(_elapsed) => continue,
                }
            },
        };
        let Some(read) = read else {
            break SessionEnd::Disconnected;
        };

        let request = match read {
            Ok(request) => request,
            Err(error) => {
                write_item(
                    &mut writer,
                    &failure(0, format!("invalid carrier request: {error}")),
                )
                .await?;
                answered += 1;
                continue;
            },
        };
        let id = request.id;

        let lapse = {
            let ledger = revocations
                .read()
                .expect("the revocation ledger lock is never poisoned by this loop");
            authority.lapse(&ledger, now_ms())
        };
        if let Some(lapse) = lapse {
            write_item(&mut writer, &failure(id, lapse_message(lapse))).await?;
            answered += 1;
            break SessionEnd::Lapsed(lapse);
        }

        // Membership can change while the request is in flight. Checking
        // only before the read or after dispatch can let a withdrawn edit run.
        if !is_live(endpoint) {
            break SessionEnd::Disconnected;
        }
        let session_plane = match dispatch_common(endpoint, request, resume) {
            Ok(response) => {
                if !is_live(endpoint) {
                    break SessionEnd::Disconnected;
                }
                write_item(&mut writer, &response).await?;
                answered += 1;
                continue;
            },
            Err(session_plane) => session_plane,
        };

        answered += 1;
        match session_plane.verb {
            SessionPlaneVerb::Open(open) => {
                let opened = SessionOpened {
                    version: open.version,
                    descriptor: endpoint.describe(),
                    status: SessionStatus::Live,
                    expires_at_ms: authority.deadline_ms(),
                };
                if !is_live(endpoint) {
                    break SessionEnd::Disconnected;
                }
                write_item(
                    &mut writer,
                    &ok(id, CarrierResponseBody::Opened(Box::new(opened))),
                )
                .await?;
            },
            SessionPlaneVerb::Close => {
                write_item(&mut writer, &ok(id, CarrierResponseBody::Closed)).await?;
                break SessionEnd::Closed;
            },
            SessionPlaneVerb::Suspend => {
                write_item(&mut writer, &ok(id, CarrierResponseBody::Suspended)).await?;
                break SessionEnd::Suspended;
            },
        }
    };

    let _ = writer.shutdown().await;
    Ok(SessionSummary { answered, end })
}

fn ok(id: u64, body: CarrierResponseBody) -> CarrierResponse {
    CarrierResponse { id, body: Ok(body) }
}

fn failure(id: u64, message: String) -> CarrierResponse {
    CarrierResponse {
        id,
        body: Err(CarrierFailure::refused(message)),
    }
}

fn lapse_message(lapse: Lapse) -> String {
    match lapse {
        Lapse::Expired { at_ms } => format!("session authority expired at {at_ms}"),
        Lapse::Revoked => "session authority was revoked".to_string(),
    }
}

async fn write_item<W>(writer: &mut W, response: &CarrierResponse) -> Result<(), SessionLoopError>
where
    W: AsyncWrite + Unpin,
{
    Ok(wire::write(writer, response).await?)
}

async fn write_notice<W>(writer: &mut W, notice: &CarrierNotice) -> Result<(), SessionLoopError>
where
    W: AsyncWrite + Unpin,
{
    Ok(wire::write(writer, &CarrierOutput::Notice(notice.clone())).await?)
}

#[cfg(test)]
mod tests;
