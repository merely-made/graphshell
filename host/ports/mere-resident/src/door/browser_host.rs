use std::sync::{Arc, RwLock};
use std::time::{SystemTime, UNIX_EPOCH};

use base64::Engine;
use chirograph::{CarrierRequestBody, CarrierResponseBody, ResumeRequest};
use personae::delegation::DelegationError;

use crate::door::browser_carrier::{BrowserCarrierError, BrowserHostMessage, BrowserLauncher, BrowserLink, BrowserMessage, read_native_message_async, write_native_message_async};
use dramatis_resident::native::{NativeIdentityFailure, NativeIdentityResult};
use crate::door::device_broker::DeviceSurface;
use crate::door::identity_endpoint::IdentityEndpoint;
use crate::door::local_session::{
    DoorIdentity, LocalSession, admit_local_client, identity_endpoint_for,
};
use crate::door::{clip_keeping, clip_signing, link_unlocks, page_reads};
use crate::door::resident_identity::ResidentIdentity;
use armillary::tasks::spawn_tracked_with_handle;
use ostiary::route::ResidentEndpointRoute;
use ostiary::wire::BrowserChallenge;
use graphshell_host::endpoint_catalog::{
    ResidentEndpointCatalog, ResidentEndpointCatalogError, ResidentEndpointSession,
};
use graphshell_host::lifecycle::SessionAuthority;
use graphshell_host::session_loop::{SessionLoopError, SessionSummary, serve_admitted_session};
use graphshell_host::session_notices::serve_admitted_session_notifying;

#[derive(Debug, thiserror::Error)]
pub enum BrowserHostError {
    #[error(transparent)]
    Carrier(#[from] BrowserCarrierError),
    #[error(transparent)]
    Nonce(#[from] ostiary::wire::NonceError),
    #[error("local browser grant failed: {0}")]
    Delegation(#[from] DelegationError),
    #[error("the door is shut until the vault opens: {0}")]
    DoorShut(personae::IdentityError),
    #[error(transparent)]
    Session(#[from] SessionLoopError),
    #[error(transparent)]
    Catalog(#[from] ResidentEndpointCatalogError),
    #[error("browser session task failed: {0}")]
    Task(#[from] tokio::task::JoinError),
    #[error("browser session task ended without answering")]
    TaskEnded(#[from] tokio::sync::oneshot::error::RecvError),
}

pub async fn serve_identity_native_messages<P, A, R, W>(
    identity: &P,
    personae: Arc<A>,
    launcher: BrowserLauncher,
    reader: &mut R,
    writer: &mut W,
    session_duration_ms: u64,
) -> Result<Option<SessionSummary>, BrowserHostError>
where
    P: DoorIdentity + ?Sized,
    A: ResidentIdentity + ?Sized,
    R: tokio::io::AsyncRead + Unpin,
    W: tokio::io::AsyncWrite + Unpin,
{
    serve_identity_native_messages_with_cards(
        identity,
        personae,
        launcher,
        reader,
        writer,
        session_duration_ms,
        DeviceSurface::default(),
    )
    .await
}

#[allow(clippy::too_many_arguments)]
pub(crate) async fn serve_identity_native_messages_with_cards<P, A, R, W>(
    identity: &P,
    personae: Arc<A>,
    launcher: BrowserLauncher,
    reader: &mut R,
    writer: &mut W,
    session_duration_ms: u64,
    surface: DeviceSurface,
) -> Result<Option<SessionSummary>, BrowserHostError>
where
    P: DoorIdentity + ?Sized,
    A: ResidentIdentity + ?Sized,
    R: tokio::io::AsyncRead + Unpin,
    W: tokio::io::AsyncWrite + Unpin,
{
    serve_native_messages(
        identity,
        personae,
        launcher,
        reader,
        writer,
        session_duration_ms,
        BrowserSessionEndpoint::Identity { surface },
    )
    .await
}

#[allow(clippy::too_many_arguments)]
pub async fn serve_catalog_native_messages<P, A, R, W>(
    identity: &P,
    personae: Arc<A>,
    launcher: BrowserLauncher,
    reader: &mut R,
    writer: &mut W,
    session_duration_ms: u64,
    catalog: ResidentEndpointCatalog,
    route: ResidentEndpointRoute,
) -> Result<Option<SessionSummary>, BrowserHostError>
where
    P: DoorIdentity + ?Sized,
    A: ResidentIdentity + ?Sized,
    R: tokio::io::AsyncRead + Unpin,
    W: tokio::io::AsyncWrite + Unpin,
{
    serve_native_messages(
        identity,
        personae,
        launcher,
        reader,
        writer,
        session_duration_ms,
        BrowserSessionEndpoint::Catalog { catalog, route },
    )
    .await
}

enum BrowserSessionEndpoint {
    Identity {
        surface: DeviceSurface,
    },
    Catalog {
        catalog: ResidentEndpointCatalog,
        route: ResidentEndpointRoute,
    },
}

#[allow(clippy::too_many_arguments)]
async fn serve_native_messages<P, A, R, W>(
    identity: &P,
    personae: Arc<A>,
    launcher: BrowserLauncher,
    reader: &mut R,
    writer: &mut W,
    session_duration_ms: u64,
    selected_endpoint: BrowserSessionEndpoint,
) -> Result<Option<SessionSummary>, BrowserHostError>
where
    P: DoorIdentity + ?Sized,
    A: ResidentIdentity + ?Sized,
    R: tokio::io::AsyncRead + Unpin,
    W: tokio::io::AsyncWrite + Unpin,
{
    let identity_edge = matches!(selected_endpoint, BrowserSessionEndpoint::Identity { .. });
    let clip_shelf = match &selected_endpoint {
        BrowserSessionEndpoint::Identity { surface } => surface.clip_shelf.clone(),
        BrowserSessionEndpoint::Catalog { .. } => None,
    };
    let friend_writes = match &selected_endpoint {
        BrowserSessionEndpoint::Identity { surface } => surface.friend_writes.clone(),
        BrowserSessionEndpoint::Catalog { .. } => None,
    };
    let challenge = BrowserChallenge::fresh()?;
    write_native_message_async(
        writer,
        &BrowserHostMessage::Challenge {
            challenge: challenge.clone(),
        },
    )
    .await?;

    let Some(connect) = read_native_message_async::<_, BrowserMessage>(reader).await? else {
        return Ok(None);
    };
    let link = BrowserLink::accept(launcher.clone(), &challenge, connect)?;
    let LocalSession {
        client: mut browser,
        mut admitted,
        revocations,
        persona,
    } = admit_local_client(identity, &link.as_local(), session_duration_ms).await?;

    let authority = SessionAuthority::retain_admitted(&admitted);
    let endpoint_context = authority.endpoint_context().with_subject(persona);
    let session = endpoint_context.session().0.clone();
    let connected = BrowserHostMessage::Connected {
        friend_writes: friend_writes.as_ref().is_some_and(|out| out.approved(&launcher, persona)),
        launcher: launcher.clone(),
        session: session.clone(),
        subject: base64::engine::general_purpose::URL_SAFE_NO_PAD
            .encode(endpoint_context.subject()),
        computer: personae.computer_name(),
    };
    let deadline = authority.deadline_ms();
    let mut server = match selected_endpoint {
        BrowserSessionEndpoint::Identity { surface } => {
            let mut endpoint = identity_endpoint_for(Arc::clone(&personae), &authority, surface);
            spawn_tracked_with_handle(async move {
                let revocations = RwLock::new(revocations);
                let mut resume = |_: &mut IdentityEndpoint<A>, _: ResumeRequest| {
                    Err("identity resume is not implemented".to_string())
                };
                serve_admitted_session(
                    &mut admitted,
                    &authority,
                    &revocations,
                    &mut endpoint,
                    &mut resume,
                    now_ms,
                )
                .await
            })
        },
        BrowserSessionEndpoint::Catalog { mut catalog, route } => {
            let mut endpoint = catalog.open(route.id(), &endpoint_context)?;
            spawn_tracked_with_handle(async move {
                let revocations = RwLock::new(revocations);
                let mut resume = |endpoint: &mut ResidentEndpointSession,
                                  request: ResumeRequest| {
                    endpoint.resume(request)
                };
                serve_admitted_session_notifying(
                    &mut admitted,
                    &authority,
                    &revocations,
                    &mut endpoint,
                    &mut resume,
                    now_ms,
                    route.notice_poll_interval(),
                )
                .await
            })
        },
    };
    write_native_message_async(writer, &connected).await?;

    while let Some(message) = read_native_message_async::<_, BrowserMessage>(reader).await? {
        match message {
            BrowserMessage::Request { mut request } => {
                if identity_edge && let Err(reason) = crate::door::browser_payloads::translate(&mut request) {
                    let response = chirograph::CarrierResponse {
                        id: request.id,
                        body: Ok(CarrierResponseBody::Intent(chirograph::IntentResult::Rejected { reason })),
                    };
                    write_native_message_async(writer, &BrowserHostMessage::Response { response }).await?;
                    continue;
                }
                let terminal = matches!(
                    request.body,
                    CarrierRequestBody::Close | CarrierRequestBody::Suspend
                );
                let response = browser.request(&request).await?;
                let ended = matches!(
                    response.body,
                    Ok(CarrierResponseBody::Closed | CarrierResponseBody::Suspended)
                );
                write_native_message_async(writer, &BrowserHostMessage::Response { response })
                    .await?;
                if terminal || ended {
                    break;
                }
            },
            BrowserMessage::NativeIdentity { request } => {
                let result = if request.session == session {
                    personae.native_action(request.action)
                } else {
                    NativeIdentityResult::Rejected {
                        reason: NativeIdentityFailure::WrongSession,
                    }
                };
                write_native_message_async(
                    writer,
                    &BrowserHostMessage::NativeIdentityResult {
                        id: request.id,
                        result,
                    },
                )
                .await?;
            },
            BrowserMessage::ReadPage { id, request } => {
                page_reads::answer(page_reads::on_this_device(), writer, id, &request).await?;
            },
            BrowserMessage::UnlockLink { id, lock } => {
                let answer = link_unlocks::answer(Arc::clone(&personae), id, lock).await;
                write_native_message_async(writer, &answer).await?;
            },
            BrowserMessage::SignClip { id, clip } => {
                let answer = clip_signing::answer(Arc::clone(&personae), id, clip, now_ms()).await;
                write_native_message_async(writer, &answer).await?;
            },
            BrowserMessage::WriteFriend { id, proof } => {
                let output = friend_writes.as_ref().filter(|_| {
                    identity.door_persona().is_ok_and(|current| current == persona)
                        && deadline.is_none_or(|end| now_ms() < end)
                });
                let answer = tokio::select! {
                    biased;
                    summary = &mut server => return Ok(Some(summary??)),
                    reply = super::friend_writes::answer(output, &launcher, persona, id, proof) => reply,
                };
                write_native_message_async(writer, &answer).await?;
            },
            BrowserMessage::KeepClip { id, address, file } => {
                let answer = clip_keeping::keep(clip_shelf.clone(), id, address, file).await;
                write_native_message_async(writer, &answer).await?;
            },
            BrowserMessage::ReadClip { id, address } => {
                match clip_keeping::read(clip_shelf.clone(), address).await {
                    Ok(file) => page_reads::write_parts(writer, id, &file).await?,
                    Err(problem) => {
                        let answer = BrowserHostMessage::ClipNotFound { id, problem };
                        write_native_message_async(writer, &answer).await?;
                    },
                }
            },
            BrowserMessage::Connect { .. } => {
                write_native_message_async(
                    writer,
                    &BrowserHostMessage::Failure {
                        message: "the browser session is already connected".to_string(),
                    },
                )
                .await?;
            },
        }
    }

    drop(browser);
    Ok(Some(server.await??))
}

pub fn now_ms() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .expect("clock is after the epoch")
        .as_millis() as u64
}

#[cfg(test)]
mod tests;
