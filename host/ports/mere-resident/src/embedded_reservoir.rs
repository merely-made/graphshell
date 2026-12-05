// Copyright 2026 Mark Alan Boykin
// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.
// SPDX-License-Identifier: MPL-2.0

//! Client-first reservoir attachment (reservoir plan V5).
//!
//! A product always uses the admitted application door. Only an absent door
//! permits it to embed the same [`ResidentReservoir`] and [`MereRoutes`] that
//! Djinn composes. A live door's refusal never opens a second store. The
//! identity factory is lazy, so the ordinary client path does not even open
//! local identity custody. Hosts supply their selected persona and domain
//! registration; this module owns no product semantics or persistence format.
//! Embedded operation uses a multi-thread Tokio runtime, as Djinn's existing
//! synchronous endpoint adapters require `block_in_place` for store calls.

use std::future::Future;
use std::io::ErrorKind;
use std::path::PathBuf;
use std::sync::Arc;
use std::time::Duration;

use crate::door::app_broker::{AppEndpointCatalog, serve_app_broker};
use armillary::tasks::ResidentTasks;
use dramatis_resident::custody_host::ResidentCustody;
use chirograph::{CarrierRequestBody, CarrierResponseBody, IntentInvocation, IntentResult};
use djinn::door::app_admission::{AllowedAppRoutes, AppRouteGrants};
use ostiary::app_admission::{AppId, AppRouteId};
use ostiary::app_client::AppClientError;
use ostiary::declaration::{AppDeclaration, AppGrant};
use graphshell_door::projection::AppBrokerClient;
use graphshell_host::endpoint_catalog::ResidentEndpointCatalog;
use pandect::DomainId;
use personae::{PersonaId, ProfileId};
use sceno::InstanceId;
use tokio::sync::oneshot;

use crate::resident_mere::{MereRoutes, mere_route_id};
use crate::resident_reservoir::{
    EnsureMereV1, RESERVOIR_ENSURE_MERE_INTENT, RESIDENT_RESERVOIR_ROUTE, ResidentReservoir,
};

const ATTACH_TIMEOUT: Duration = Duration::from_secs(5);
// Opening a domain route also replays and validates its saved graph. That
// bounded local work can outlast a transport handshake, particularly for a
// cold numerical validator. Keep endpoint discovery and shutdown at five
// seconds, but allow thirty seconds for the checked mere to finish opening.
const OPEN_MERE_TIMEOUT: Duration = Duration::from_secs(30);

/// Explicit identity, endpoint and storage selection for one application.
///
/// `declaration` is what `application` declares on every hello. An embedded
/// owner grants `application` exactly that, and admits the others by the
/// owner's written `grants` (capability door D28); it never asks.
#[derive(Clone)]
pub struct ReservoirAttachmentOptions {
    pub endpoint: String,
    pub application: AppId,
    pub declaration: AppDeclaration,
    pub grants: Vec<AppGrant>,
    pub shared_root: PathBuf,
    pub persona: PersonaId,
    pub domain: DomainId,
    /// Lease length selected by the owner for an embedded application door.
    pub session_duration: Duration,
}

/// Product startup inputs. Identity custody and the family profile selection
/// stay inside Djinn, and are never opened on a live resident attachment.
#[derive(Clone)]
pub struct ApplicationReservoirOptions {
    pub endpoint: String,
    pub application: AppId,
    /// What the application declares on every hello.
    pub declaration: AppDeclaration,
    pub domain: DomainId,
    pub shared_root: PathBuf,
    pub vault_dir: PathBuf,
    pub profile: Option<ProfileId>,
    /// The same requested/sole-wallet resolution used by the resident daemon.
    pub persona: Option<PersonaId>,
    pub session_duration: Duration,
}

/// The owner's written application grants for `profile`, which an embedded
/// owner admits by (D28). A profile with none, or unreadable settings,
/// admits no other application.
pub fn owner_grants(profile: &ProfileId) -> Vec<AppGrant> {
    let path = crate::settings::settings_path(&crate::settings::default_app_dir(), profile);
    crate::settings::OwnerSettings::load(&path)
        .map_err(|error| error.to_string())
        .and_then(|settings| settings.application_grants().map_err(|error| error.to_string()))
        .unwrap_or_else(|error| {
            tracing::warn!(%error, "owner application grants unreadable; the embedded owner admits only its application");
            Vec::new()
        })
}

/// Why attachment or embedded ownership could not complete.
#[derive(Debug, thiserror::Error)]
pub enum ReservoirAttachmentError {
    #[error("resident attachment failed: {0}")]
    Client(#[from] AppClientError),
    #[error("resident attachment timed out")]
    Timeout,
    #[error("resident reservoir belongs to persona {found}, expected {expected}")]
    Persona { expected: String, found: String },
    #[error("resident reservoir did not disclose its persona")]
    MissingPersona,
    #[error("embedded reservoir refused: {0}")]
    Embedded(String),
    #[error("resident refused to ensure the mere: {0}")]
    Ensure(String),
}

/// An admitted mere client, retaining an embedded owner only when needed.
///
/// Close this after all other clients of this embedded owner have detached.
/// Dropping it requests the same shutdown; [`Self::close`] additionally waits
/// for task cancellation and store release.
pub struct ReservoirAttachment {
    client: Option<AppBrokerClient>,
    embedded: Option<EmbeddedOwner>,
}

impl ReservoirAttachment {
    /// Attach using the resident's disclosed persona, or unlock the family
    /// identity through Djinn before embedding on genuine endpoint absence.
    /// A refusal, malformed response, lock or timeout never triggers fallback.
    pub async fn open_application<C, CFut>(
        options: ApplicationReservoirOptions,
        prompt: &mut dyn dramatis_resident::startup_vault::Prompt,
        configure: C,
    ) -> Result<Self, ReservoirAttachmentError>
    where
        C: FnOnce(MereRoutes) -> CFut,
        CFut: Future<Output = Result<MereRoutes, String>>,
    {
        let route = AppRouteId::new(RESIDENT_RESERVOIR_ROUTE).expect("valid reservoir route");
        let initial = tokio::time::timeout(
            ATTACH_TIMEOUT,
            AppBrokerClient::open_declared_route_at(
                &options.endpoint,
                options.application.clone(),
                route,
                options.declaration.clone(),
            ),
        )
        .await
        .map_err(|_| ReservoirAttachmentError::Timeout)?;
        match initial {
            Ok(mut reservoir) => {
                let attach = tokio::time::timeout(OPEN_MERE_TIMEOUT, async {
                    let persona = disclosed_persona(&mut reservoir).await?;
                    if let Some(expected) = options.persona {
                        if persona != expected {
                            return Err(ReservoirAttachmentError::Persona {
                                expected: expected.as_uuid().to_string(),
                                found: persona.as_uuid().to_string(),
                            });
                        }
                    }
                    ensure(&mut reservoir, &options.domain).await?;
                    let route = AppRouteId::new(mere_route_id(options.domain.as_str()))
                        .map_err(|e| ReservoirAttachmentError::Embedded(e.to_string()))?;
                    AppBrokerClient::open_declared_route_at(
                        &options.endpoint,
                        options.application.clone(),
                        route,
                        options.declaration.clone(),
                    )
                    .await
                    .map_err(Into::into)
                })
                .await
                .unwrap_or(Err(ReservoirAttachmentError::Timeout));
                let _ = tokio::time::timeout(ATTACH_TIMEOUT, reservoir.close()).await;
                attach.map(|client| Self {
                    client: Some(client),
                    embedded: None,
                })
            },
            Err(AppClientError::Io(error))
                if matches!(
                    error.kind(),
                    ErrorKind::NotFound | ErrorKind::ConnectionRefused
                ) =>
            {
                if !matches!(
                    tokio::runtime::Handle::current().runtime_flavor(),
                    tokio::runtime::RuntimeFlavor::MultiThread
                ) {
                    return Err(ReservoirAttachmentError::Embedded(
                        "embedded resident requires a multi-thread Tokio runtime".into(),
                    ));
                }
                let mut quiet = |_: &str, _: serde_json::Value| {};
                // The family identity through custody: the installed
                // custodian, or the in-process vault in a test build.
                let opened = dramatis_resident::startup_vault::open_custody(
                    &options.vault_dir,
                    options.profile.as_ref(),
                    false,
                    prompt,
                    &mut quiet,
                    &mut std::thread::sleep,
                )
                .map_err(ReservoirAttachmentError::Embedded)?;
                let host = opened.host;
                // Resolve the existing wallet namespace, rather than minting a
                // product-specific identity beside the user's selected one.
                // Custody discloses the index: no wallet file is opened here.
                let persona = dramatis_resident::custody_host::resolve_persona(
                    Arc::new(dramatis_resident::custody_host::CustodyPersonas {
                        custody: host.clone(),
                        wallet_root: host.wallet_dir().unwrap_or_else(|| options.shared_root.clone()),
                    }),
                    options.persona,
                )
                .await
                .map_err(ReservoirAttachmentError::Embedded)?;
                let profile = options.profile.clone().unwrap_or_else(|| host.current_profile_id());
                let attached = ReservoirAttachmentOptions {
                    endpoint: options.endpoint,
                    application: options.application,
                    declaration: options.declaration,
                    grants: owner_grants(&profile),
                    shared_root: options.shared_root,
                    persona,
                    domain: options.domain,
                    session_duration: options.session_duration,
                };
                Self::open_with(attached, || async { Ok(host) }, configure).await
            },
            Err(error) => Err(error.into()),
        }
    }
    /// Attach to Djinn, or compose its reservoir lane if the endpoint is absent.
    pub async fn open<F, Fut>(
        options: ReservoirAttachmentOptions,
        identity: F,
    ) -> Result<Self, ReservoirAttachmentError>
    where
        F: FnOnce() -> Fut,
        Fut: Future<Output = Result<Arc<dyn ResidentCustody>, String>>,
    {
        Self::open_with(options, identity, |routes| async {
            routes.with_resident_defaults().map_err(|error| error.to_string())
        })
        .await
    }

    /// As [`Self::open`], with the owner's domain registration hook.
    ///
    /// The hook runs only in embedded mode, before any route is served. The
    /// same registrations must also be installed in the daemon composition.
    /// It receives the reusable routes, never a client-owned graph or store.
    pub async fn open_with<F, Fut, C, CFut>(
        options: ReservoirAttachmentOptions,
        identity: F,
        configure: C,
    ) -> Result<Self, ReservoirAttachmentError>
    where
        F: FnOnce() -> Fut,
        Fut: Future<Output = Result<Arc<dyn ResidentCustody>, String>>,
        C: FnOnce(MereRoutes) -> CFut,
        CFut: Future<Output = Result<MereRoutes, String>>,
    {
        let reservoir_route = AppRouteId::new(RESIDENT_RESERVOIR_ROUTE).expect("valid route");
        let initial = connect(&options, reservoir_route.clone(), ATTACH_TIMEOUT).await;
        let (mut reservoir, embedded) = match initial {
            Ok(client) => (client, None),
            Err(ReservoirAttachmentError::Client(AppClientError::Io(error)))
                if matches!(
                    error.kind(),
                    ErrorKind::NotFound | ErrorKind::ConnectionRefused
                ) =>
            {
                if !matches!(
                    tokio::runtime::Handle::current().runtime_flavor(),
                    tokio::runtime::RuntimeFlavor::MultiThread
                ) {
                    return Err(ReservoirAttachmentError::Embedded(
                        "embedded resident requires a multi-thread Tokio runtime".into(),
                    ));
                }
                let host = identity()
                    .await
                    .map_err(ReservoirAttachmentError::Embedded)?;
                if host.is_locked() {
                    return Err(ReservoirAttachmentError::Embedded(
                        "selected identity is locked".into(),
                    ));
                }
                let owner = EmbeddedOwner::start(&options, host, configure).await?;
                let client = match connect(&options, reservoir_route, ATTACH_TIMEOUT).await {
                    Ok(client) => client,
                    Err(error) => {
                        owner.close().await?;
                        return Err(error);
                    },
                };
                (client, Some(owner))
            },
            Err(error) => return Err(error),
        };
        let attach = tokio::time::timeout(OPEN_MERE_TIMEOUT, async {
            check_persona(&mut reservoir, options.persona).await?;
            ensure(&mut reservoir, &options.domain).await?;
            let route = AppRouteId::new(mere_route_id(options.domain.as_str()))
                .map_err(|error| ReservoirAttachmentError::Embedded(error.to_string()))?;
            connect(&options, route, OPEN_MERE_TIMEOUT).await
        })
        .await
        .unwrap_or(Err(ReservoirAttachmentError::Timeout));
        let _ = tokio::time::timeout(ATTACH_TIMEOUT, reservoir.close()).await;
        match attach {
            Ok(client) => Ok(Self {
                client: Some(client),
                embedded,
            }),
            Err(error) => {
                if let Some(owner) = embedded {
                    owner.close().await?;
                }
                Err(error)
            },
        }
    }

    /// Whether this process owns the embedded resident lane.
    pub fn is_embedded(&self) -> bool {
        self.embedded.is_some()
    }

    pub fn client_mut(&mut self) -> &mut AppBrokerClient {
        self.client.as_mut().expect("open attachment has a client")
    }

    /// Detach, stop embedded connections and await release of every store.
    pub async fn close(mut self) -> Result<(), ReservoirAttachmentError> {
        let client_result = tokio::time::timeout(
            ATTACH_TIMEOUT,
            self.client.take().expect("open client").close(),
        )
        .await;
        if let Some(owner) = self.embedded.take() {
            owner.close().await?;
        }
        client_result
            .map_err(|_| ReservoirAttachmentError::Timeout)?
            .map_err(Into::into)
    }
}

async fn connect(
    options: &ReservoirAttachmentOptions,
    route: AppRouteId,
    patience: Duration,
) -> Result<AppBrokerClient, ReservoirAttachmentError> {
    tokio::time::timeout(
        patience,
        AppBrokerClient::open_declared_route_at(
            &options.endpoint,
            options.application.clone(),
            route,
            options.declaration.clone(),
        ),
    )
    .await
    .map_err(|_| ReservoirAttachmentError::Timeout)?
    .map_err(Into::into)
}

async fn check_persona(
    client: &mut AppBrokerClient,
    expected: PersonaId,
) -> Result<(), ReservoirAttachmentError> {
    let found = disclosed_persona(client).await?.as_uuid().to_string();
    let expected = expected.as_uuid().to_string();
    if found != expected {
        return Err(ReservoirAttachmentError::Persona { expected, found });
    }
    Ok(())
}

async fn disclosed_persona(
    client: &mut AppBrokerClient,
) -> Result<PersonaId, ReservoirAttachmentError> {
    let found = client
        .read_cards()
        .await?
        .into_iter()
        .flat_map(|card| card.card.values)
        .find(|value| value.label == "Persona")
        .map(|value| value.value)
        .ok_or(ReservoirAttachmentError::MissingPersona)?;
    let id = uuid::Uuid::parse_str(&found).map_err(|_| ReservoirAttachmentError::MissingPersona)?;
    Ok(PersonaId::from_uuid(id))
}

async fn ensure(
    client: &mut AppBrokerClient,
    domain: &DomainId,
) -> Result<(), ReservoirAttachmentError> {
    let opened = client.open_session().await?;
    let request = opened
        .descriptor
        .projections
        .first()
        .ok_or_else(|| ReservoirAttachmentError::Ensure("no reservoir projection".into()))?
        .request
        .clone();
    let snapshot = client.snapshot(request).await?;
    let response = client
        .request_body(CarrierRequestBody::Intent(IntentInvocation {
            session: snapshot.session,
            target: InstanceId(0),
            observed_epoch: snapshot.scene.epoch,
            observed_revision: snapshot.scene.revision,
            intent: RESERVOIR_ENSURE_MERE_INTENT.into(),
            payload: chirograph::wire::encode(&EnsureMereV1::new(domain.as_str()))
                .expect("ensure payload serializes"),
        }))
        .await?;
    match response {
        CarrierResponseBody::Intent(IntentResult::Accepted) => Ok(()),
        other => Err(ReservoirAttachmentError::Ensure(format!("{other:?}"))),
    }
}

mod domain_transport;
use domain_transport::DomainTransport;

struct EmbeddedOwner {
    stop: Option<oneshot::Sender<()>>,
    task: Option<tokio::task::JoinHandle<Result<(), String>>>,
}

impl EmbeddedOwner {
    async fn start<C, CFut>(
        options: &ReservoirAttachmentOptions,
        host: Arc<dyn ResidentCustody>,
        configure: C,
    ) -> Result<Self, ReservoirAttachmentError>
    where
        C: FnOnce(MereRoutes) -> CFut,
        CFut: Future<Output = Result<MereRoutes, String>>,
    {
        let session_duration_ms = u64::try_from(options.session_duration.as_millis())
            .ok()
            .filter(|duration| *duration > 0)
            .ok_or_else(|| {
                ReservoirAttachmentError::Embedded("invalid session lease duration".into())
            })?;
        let reservoir = ResidentReservoir::open(&options.shared_root, crate::reservoir_custody::ReservoirCustody::new(
            host.clone(), host.wallet_dir().unwrap_or_else(|| options.shared_root.clone()), options.persona,
        ))
            .await
            .map_err(ReservoirAttachmentError::Embedded)?;
        let catalog = AppEndpointCatalog::new(ResidentEndpointCatalog::new());
        let grants = AppRouteGrants::new(AllowedAppRoutes::none());
        // The owner's grants, and the embedding application's own
        // declaration: it composed this owner.
        let own = crate::applications::grant_for(&options.application, &options.declaration, None);
        let others = options.grants.iter().filter(|grant| grant.app != options.application).cloned();
        crate::applications::install(&grants, others.chain([own]).collect());
        grants.update(|routes| {
            routes.serve(ResidentReservoir::route());
            // The broker delegates custody to the same Keeper. Admission still
            // requires both the application's declaration and the owner's grant.
            routes.serve(ostiary::route::ResidentEndpointRoute::new(
                castellan_client::custody::CUSTODY_ROUTE,
                crate::resident_reservoir::RESIDENT_RESERVOIR_NOTICE_POLL,
            ).expect("the custody route is valid"));
        });
        let tasks = ResidentTasks::new();
        let mut transport = DomainTransport::default();
        let prepared = tasks.scope(transport.prepare(
            options, host.clone(), &catalog, &grants, &reservoir, configure,
        )).await;
        if let Err(error) = prepared {
            let _ = tasks.close_and_join().await;
            catalog
                .update(|catalog| *catalog = ResidentEndpointCatalog::new())
                .await;
            transport.close()
                .await
                .map_err(ReservoirAttachmentError::Embedded)?;
            return Err(ReservoirAttachmentError::Embedded(error));
        }
        let (stop, mut stopped) = oneshot::channel();
        let (ready, mut started) = oneshot::channel();
        let endpoint = options.endpoint.clone();
        let task = tokio::spawn(async move {
            let mut lock = host.lock_state();
            // The readiness probe happens in the caller after the task starts.
            let _ = ready.send(());
            let result = tasks.scope(async {
                if host.is_locked() {
                    return Err("selected identity locked during embedded startup".into());
                }
                tokio::select! {
                    result = serve_app_broker(&endpoint, Arc::new(dramatis_resident::keeper::Keeper::new(host)), grants, session_duration_ms, None, catalog.clone()) => {
                        result.map_err(|error| error.to_string())
                    },
                    _ = &mut stopped => Ok(()),
                    _ = lock.changed() => Err("selected identity changed lock state; embedded reservoir stopped".into()),
                }
            }).await;
            let ended = tasks.close_and_join().await;
            let result = if ended.is_clean() {
                result
            } else {
                Err(format!(
                    "embedded task failures: {ended:?}; endpoint result: {result:?}"
                ))
            };
            // Catalog factories retain the route map which retains the catalog.
            // Break that ownership cycle before releasing the reservoir lock.
            catalog
                .update(|catalog| *catalog = ResidentEndpointCatalog::new())
                .await;
            drop(reservoir);
            transport.close().await?;
            result
        });
        let owner = Self {
            stop: Some(stop),
            task: Some(task),
        };
        let _ = (&mut started).await;
        // Listener binding is asynchronous. Only the owner startup polls;
        // ordinary client attachment never converts another refusal to absence.
        for _ in 0..100 {
            if owner.task.as_ref().expect("owner task").is_finished() {
                owner.close().await?;
                return Err(ReservoirAttachmentError::Embedded(
                    "resident stopped before listening".into(),
                ));
            }
            if ostiary::local_endpoint::connect_local(&options.endpoint)
                .await
                .is_ok()
            {
                return Ok(owner);
            }
            tokio::time::sleep(Duration::from_millis(10)).await;
        }
        owner.close().await?;
        Err(ReservoirAttachmentError::Embedded(
            "resident did not start listening".into(),
        ))
    }

    async fn close(mut self) -> Result<(), ReservoirAttachmentError> {
        if let Some(stop) = self.stop.take() {
            let _ = stop.send(());
        }
        self.task
            .take()
            .expect("owner task")
            .await
            .map_err(|error| ReservoirAttachmentError::Embedded(error.to_string()))?
            .map_err(ReservoirAttachmentError::Embedded)
    }
}

impl Drop for EmbeddedOwner {
    fn drop(&mut self) {
        if let Some(stop) = self.stop.take() {
            let _ = stop.send(());
        }
    }
}
