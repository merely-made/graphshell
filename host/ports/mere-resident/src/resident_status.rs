// Copyright 2026 Mark Alan Boykin
// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.
// SPDX-License-Identifier: MPL-2.0

//! The resident's account of itself and its owner-only stop, on the
//! application door (djinn test harness plan, rulings 7 and 9).
//!
//! `resident-status-v1` is read-only: how this start unlocked, what protects
//! the vault, the lock state (Unlocked until the vault lock exists), the
//! endpoints it serves, the ticket it listens on, whether it is ready, and
//! the services it was configured for with which of them opened.
//! `resident-control-v1` takes two intents: stop, and the resident leaves the
//! way Ctrl-C makes it leave; and unlock (vault lock ruling 41), carrying the
//! passphrase `djinn --unlock` read at the terminal. Only this route, never
//! the status route, carries it. They are separate routes so that granting the
//! status to an application never grants it the stop. Both are granted to
//! the `djinn` label alone, as the device directory is.

use std::future::Future;
use std::sync::{Arc, RwLock};
use std::time::Duration;

use chirograph::{
    BoundsRelationship, CachePolicy, CardValueV1, CarrierRequestBody, CarrierResponseBody,
    ContentHash, EndpointDescriptor, IntentInvocation, IntentResult, PortableCardV1,
    PresentationBinding, PresentationCapability, PresentationCodec, PresentationKey,
    PresentationManifest, PresentationOffer, PresentationSemantics, ProjectionOffer,
    ProjectionRequest, ProjectionSession, ProjectionSnapshot, ProtocolVersion, ResourceRequest,
    ResourceResponse, SemanticRole,
};
use djinn::door::app_admission::AppRouteGrants;
use ostiary::app_admission::AppId;
use ostiary::app_client::AppClientError;
use graphshell_door::projection::AppBrokerClient;
use dramatis::view::{VaultLockView, VaultProtectionView};
use ostiary::route::ResidentEndpointRoute;
use graphshell_endpoint::{IntentSink, PresentationSource, ProjectionCatalog, ProjectionSource};
use graphshell_host::endpoint_catalog::{ResidentEndpointCatalog, ResidentEndpointCatalogError};
use sceno::{
    Arrangement, Footprint, InstanceId, ProjectedItem, Representation, Scene, Score, Size2,
    SourceRef, Transform2,
};
use scenotime::{Revision, SceneEpoch, SceneSnapshot};
use serde::{Deserialize, Serialize};
use tokio::sync::Notify;

use crate::control_lock::LOCK_INTENT;
use crate::resident_devices::DEVICE_DIRECTORY_APP;

pub const RESIDENT_STATUS_ROUTE: &str = "resident-status-v1";
pub const RESIDENT_CONTROL_ROUTE: &str = "resident-control-v1";
/// The one caller both routes are granted to: djinn's own CLI.
pub const RESIDENT_APP: &str = DEVICE_DIRECTORY_APP;
pub const STATUS_SCHEMA: &str = "djinn.resident-status/v2";
pub const STOP_INTENT: &str = "djinn.resident/stop-v1";
/// Unlock by passphrase; the payload is the passphrase's raw bytes.
pub const UNLOCK_INTENT: &str = "djinn.resident/unlock-v1";
/// Show the resident's own unlock prompt; the payload is empty, and no
/// credential crosses the pipe (vault lock ruling 47).
pub const UNLOCK_NATIVE_INTENT: &str = "djinn.resident/unlock-native-v1";
/// Launch a granted application by the launch its owner grant pins; the
/// payload is the application's label.
pub const LAUNCH_INTENT: &str = "djinn.resident/launch-v1";

/// Launches a granted application by label; the reason on refusal.
pub type Launcher = Arc<dyn Fn(&str) -> Result<(), String> + Send + Sync>;
pub const OPEN_PANEL_INTENT: &str = "djinn.resident/open-mere-panel-v1";
pub type PanelOpener = Arc<dyn Fn(mere_overmap::owner_window::Focus) -> Result<(), String> + Send + Sync>;
const STATUS_SESSION: &str = "djinn.resident-status/v1";
const CONTROL_SESSION: &str = "djinn.resident-control/v1";

/// How this start opened the vault.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum StartupUnlockV1 {
    AutoOs,
    Passphrase,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ProtectionV1 {
    OsProtected,
    Passphrase,
    Ephemeral,
}

impl From<VaultProtectionView> for ProtectionV1 {
    fn from(view: VaultProtectionView) -> Self {
        match view {
            VaultProtectionView::OsProtected => Self::OsProtected,
            VaultProtectionView::Passphrase => Self::Passphrase,
            VaultProtectionView::Ephemeral => Self::Ephemeral,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum LockStateV1 {
    Unlocked,
    Locked,
}

impl From<VaultLockView> for LockStateV1 {
    fn from(view: VaultLockView) -> Self {
        match view {
            VaultLockView::Unlocked => Self::Unlocked,
            VaultLockView::Locked => Self::Locked,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ResidentEndpointsV1 {
    pub browser: String,
    pub app: String,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct SyncStatusV1 {
    pub node_id: String,
    pub ticket: String,
}

/// The resident, as it reports itself.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ResidentStatusV1 {
    pub schema: String,
    /// The binary's version and commit (long-runs L5); absent from a
    /// resident built before it reported them.
    #[serde(default)]
    pub build: Option<crate::build_identity::BuildV1>,
    pub pid: u32,
    pub started_ms: u64,
    /// Launched by the installer with `--installed`.
    pub installed: bool,
    /// Every lane open and every door served.
    pub ready: bool,
    pub startup_unlock: StartupUnlockV1,
    pub protection: ProtectionV1,
    pub lock: LockStateV1,
    pub endpoints: ResidentEndpointsV1,
    /// Absent when personal sync is off.
    pub sync: Option<SyncStatusV1>,
    /// Each application connection the door admitted and still serves, with
    /// what its label rests on (capability door plan, I1).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub connections: Vec<AppConnectionV1>,
    /// What the resident was configured for and which of it opened (long-runs
    /// D59); absent before it is ready, and from one built before it reported
    /// them.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub services: Option<crate::resident_services::ServicesV1>,
}

/// One admitted application connection, as status reports it.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct AppConnectionV1 {
    pub app: String,
    pub route: String,
    /// What the label rests on: development mode, a macOS signature, a
    /// Windows image (the same-user posture of a path) or a process Djinn
    /// launched.
    pub identity: ostiary::declaration::IdentityBasis,
    /// The OS account of the peer, where the OS said.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub peer: Option<String>,
}

/// Keeps [`ResidentStatusV1::connections`] current: the door enters each
/// connection it admits, and the entry leaves when the connection ends.
#[derive(Clone)]
pub struct ConnectionLedger {
    status: ResidentStatusSource,
    entries: Arc<std::sync::Mutex<(u64, std::collections::BTreeMap<u64, AppConnectionV1>)>>,
}

/// An entry in the ledger, removed when dropped.
pub struct LedgerEntry {
    ledger: ConnectionLedger,
    id: u64,
}

impl ConnectionLedger {
    pub fn new(status: ResidentStatusSource) -> Self {
        Self {
            status,
            entries: Arc::default(),
        }
    }

    /// Enter `connection` until the returned entry is dropped.
    pub fn enter(&self, connection: AppConnectionV1) -> LedgerEntry {
        let id = {
            let mut entries = self.entries.lock().unwrap_or_else(|e| e.into_inner());
            entries.0 += 1;
            let id = entries.0;
            entries.1.insert(id, connection);
            id
        };
        self.publish();
        LedgerEntry {
            ledger: self.clone(),
            id,
        }
    }

    fn publish(&self) {
        let connections: Vec<_> = self
            .entries
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .1
            .values()
            .cloned()
            .collect();
        self.status.update(|status| status.connections = connections);
    }
}

impl Drop for LedgerEntry {
    fn drop(&mut self) {
        self.ledger
            .entries
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .1
            .remove(&self.id);
        self.ledger.publish();
    }
}

/// The status the resident keeps current and the route reads.
#[derive(Clone)]
pub struct ResidentStatusSource(
    Arc<RwLock<ResidentStatusV1>>,
    crate::resident_events::EventLog,
    Arc<std::sync::OnceLock<crate::resident_services::ServiceReport>>,
);

impl ResidentStatusSource {
    pub fn new(status: ResidentStatusV1) -> Self {
        Self(Arc::new(RwLock::new(status)), Default::default(), Arc::default())
    }

    /// The same lifecycle owner used by the running process. Disabled logs
    /// contribute no diagnostics resource to the status route.
    pub fn with_events(mut self, events: crate::resident_events::EventLog) -> Self {
        self.1 = events;
        self
    }

    /// Report the services from now on, read from the grants at each read.
    /// Set once, when every route is registered.
    pub fn set_services(&self, report: crate::resident_services::ServiceReport) {
        let _ = self.2.set(report);
    }

    pub fn read(&self) -> ResidentStatusV1 {
        let mut status = self.0.read().expect("status is never poisoned").clone();
        if let Some(report) = self.2.get() {
            status.services = Some(report.current());
        }
        status
    }

    pub fn update(&self, change: impl FnOnce(&mut ResidentStatusV1)) {
        change(&mut self.0.write().expect("status is never poisoned"));
    }
}

/// Unlocks the resident's vault by passphrase; the reason on refusal.
pub type Unlocker = Arc<dyn Fn(&[u8]) -> Result<(), String> + Send + Sync>;

/// Shows the resident's own unlock prompt and unlocks from it.
pub type NativeUnlocker = Arc<dyn Fn() -> Result<(), String> + Send + Sync>;

/// The control route's two ways in to an unlock.
#[derive(Clone, Default)]
pub struct ControlUnlock {
    /// `djinn --unlock`: a passphrase read at the caller's terminal.
    pub passphrase: Option<Unlocker>,
    /// `djinn --unlock --native`: the resident's own prompt.
    pub native: Option<NativeUnlocker>,
    /// `djinn --lock`.
    pub lock: Option<crate::control_lock::Locker>,
}

/// The stop the control route raises and the run loop waits on.
#[derive(Clone, Default)]
pub struct StopSignal(Arc<Notify>);

impl StopSignal {
    /// `notify_one` keeps a permit, so a stop before the loop waits is kept.
    pub fn raise(&self) {
        self.0.notify_one();
    }

    pub fn raised(&self) -> impl Future<Output = ()> + '_ {
        self.0.notified()
    }
}

/// The default endpoints a start would take, which only the installed
/// resident may hold (harness plan ruling 8). Empty when `installed`.
pub fn default_endpoints_taken(
    installed: bool,
    (browser, default_browser): (&str, &str),
    (app, default_app): (&str, &str),
) -> Vec<&'static str> {
    if installed {
        return Vec::new();
    }
    let same = |a: &str, b: &str| {
        if cfg!(windows) {
            a.eq_ignore_ascii_case(b)
        } else {
            a == b
        }
    };
    let mut taken = Vec::new();
    if same(browser, default_browser) {
        taken.push("the default browser endpoint");
    }
    if same(app, default_app) {
        taken.push("the default app endpoint");
    }
    taken
}

/// Serve a resident route to the applications whose grant names it: the
/// resident's own command line (`crate::applications::resident_grant`).
pub fn grant(grants: &AppRouteGrants, route: ResidentEndpointRoute) {
    grants.update(|routes| routes.serve(route));
}

/// Open one of the resident's own routes as its command line, declaring it.
pub async fn open_resident_route(
    endpoint: &str,
    route: ostiary::app_admission::AppRouteId,
) -> Result<AppBrokerClient, AppClientError> {
    AppBrokerClient::open_declared_route_at(
        endpoint,
        AppId::new(RESIDENT_APP),
        route,
        crate::applications::resident_declaration(),
    )
    .await
}

fn route(id: &str) -> ResidentEndpointRoute {
    ResidentEndpointRoute::new(id, Duration::from_millis(50)).expect("resident route is valid")
}

fn request(session: &str) -> ProjectionRequest {
    ProjectionRequest {
        version: ProtocolVersion::V1,
        session: ProjectionSession(session.into()),
        score: Score::new(Arrangement::Spiral(Default::default())),
    }
}

/// One card whose media is a typed JSON resource, as the device directory
/// serves its own.
fn card_snapshot(session: &str, label: &str, card_bytes: &[u8]) -> ProjectionSnapshot {
    let mut scene = Scene::new();
    let source = scene.intern_source(SourceRef::new(session, "status"));
    scene.items.push(ProjectedItem {
        source,
        space: Scene::WORLD,
        transform: Transform2::IDENTITY,
        footprint: Footprint::Rect {
            size: Size2::new(1.0, 1.0),
        },
        representation: Representation::Card,
        layer: 0,
        visible: false,
        hit: None,
        channels: Vec::new(),
    });
    let key = PresentationKey(session.into());
    let mut presentation = PresentationManifest::default();
    presentation.bindings.push(PresentationBinding {
        instance: InstanceId(0),
        key: key.clone(),
    });
    presentation.offers.insert(
        key,
        vec![PresentationOffer {
            codec: PresentationCodec::PortableCardV1,
            resource: ContentHash::of(card_bytes),
            byte_size: card_bytes.len() as u64,
            requires: PresentationCapability::PortableCard,
            semantics: PresentationSemantics {
                label: label.into(),
                role: SemanticRole::Graphic,
                bounds: BoundsRelationship::FitWithinFootprint,
                actions: Vec::new(),
            },
        }],
    );
    ProjectionSnapshot {
        version: ProtocolVersion::V1,
        session: ProjectionSession(session.into()),
        scene: SceneSnapshot::from_dense(SceneEpoch(1), Revision(1), scene)
            .expect("a one-item scene is dense"),
        presentation,
        cache_policy: CachePolicy::default(),
    }
}

/// The status route's endpoint. A snapshot keeps its bytes, so the
/// resources it names stay servable while the status moves.
pub struct ResidentStatusEndpoint {
    source: ResidentStatusSource,
    current: Option<Vec<Vec<u8>>>,
}

impl ResidentStatusEndpoint {
    pub fn new(source: ResidentStatusSource) -> Self {
        Self {
            source,
            current: None,
        }
    }

    pub fn register(
        source: ResidentStatusSource,
        catalog: &mut ResidentEndpointCatalog,
    ) -> Result<ResidentEndpointRoute, ResidentEndpointCatalogError> {
        catalog.register(RESIDENT_STATUS_ROUTE, "Resident status", move |_| {
            Ok(Self::new(source.clone()))
        })?;
        Ok(route(RESIDENT_STATUS_ROUTE))
    }
}

impl ProjectionCatalog for ResidentStatusEndpoint {
    fn describe(&self) -> EndpointDescriptor {
        EndpointDescriptor {
            label: "Djinn resident status".into(),
            projections: vec![ProjectionOffer {
                label: "Resident status".into(),
                request: request(STATUS_SESSION),
            }],
        }
    }
}

impl ProjectionSource for ResidentStatusEndpoint {
    type Error = String;

    fn snapshot(&mut self, request: ProjectionRequest) -> Result<ProjectionSnapshot, Self::Error> {
        if request.session.0 != STATUS_SESSION {
            return Err("resident-status snapshot names another session".into());
        }
        let status = self.source.read();
        let status_bytes = serde_json::to_vec(&status).map_err(|error| error.to_string())?;
        let value = |label: &str, value: String| CardValueV1 {
            label: label.into(),
            value,
        };
        let diagnostics = match self.source.1.diagnostic_snapshot() {
            Ok(snapshot) => snapshot,
            Err(error) => Some(serde_json::json!({"schema":"djinn.lifecycle-diagnostics/v1", "available":false, "error":error})),
        }.map(|snapshot| serde_json::to_vec(&snapshot).map_err(|error| error.to_string())).transpose()?;
        let mut media = vec![ContentHash::of(&status_bytes)];
        if let Some(bytes) = &diagnostics {
            media.push(ContentHash::of(bytes));
        }
        let card = PortableCardV1 {
            title: "Resident".into(),
            values: vec![
                value("ready", status.ready.to_string()),
                value("lock", format!("{:?}", status.lock)),
                value("unlocked by", format!("{:?}", status.startup_unlock)),
            ],
            badges: Vec::new(),
            media,
        };
        let card_bytes = serde_json::to_vec(&card).map_err(|error| error.to_string())?;
        let snapshot = card_snapshot(STATUS_SESSION, "Resident status", &card_bytes);
        let mut resources = vec![status_bytes, card_bytes];
        resources.extend(diagnostics);
        self.current = Some(resources);
        Ok(snapshot)
    }
}

impl PresentationSource for ResidentStatusEndpoint {
    type Error = String;

    fn resource(&mut self, request: ResourceRequest) -> Result<ResourceResponse, Self::Error> {
        if request.session.0 != STATUS_SESSION {
            return Err("resident-status resource names another session".into());
        }
        let Some(resources) = self.current.as_ref() else {
            return Err("request a resident-status snapshot first".into());
        };
        let bytes = resources
            .iter()
            .find(|bytes| ContentHash::of(bytes) == request.resource)
            .ok_or("that resource is not in the current resident-status snapshot")?
            .clone();
        Ok(ResourceResponse {
            session: request.session,
            resource: request.resource,
            bytes,
        })
    }
}

impl IntentSink for ResidentStatusEndpoint {
    type Error = String;

    fn invoke(&mut self, _: IntentInvocation) -> Result<IntentResult, Self::Error> {
        Ok(IntentResult::Rejected {
            reason: "the resident status is read-only; stop is on resident-control-v1".into(),
        })
    }
}

/// How long a stop waits for the asking session to end (ruling 88).
const STOP_FALLBACK: std::time::Duration = std::time::Duration::from_secs(2);

/// The control route's endpoint: stop, and unlock when given an unlocker.
///
/// One per session. A stop is raised when the session that asked for it
/// ends, so the reply is written before the shutdown begins, or after
/// [`STOP_FALLBACK`] if the session stays open (vault lock plan, ruling 88).
pub struct ResidentControlEndpoint {
    stop: StopSignal,
    unlock: ControlUnlock,
    launch: Option<Launcher>,
    panel: Option<PanelOpener>,
    stop_asked: bool,
}

impl ResidentControlEndpoint {
    pub fn new(stop: StopSignal) -> Self {
        Self {
            stop,
            unlock: ControlUnlock::default(),
            launch: None,
            panel: None,
            stop_asked: false,
        }
    }

    pub fn register(
        stop: StopSignal,
        catalog: &mut ResidentEndpointCatalog,
    ) -> Result<ResidentEndpointRoute, ResidentEndpointCatalogError> {
        Self::register_with_unlock(stop, ControlUnlock::default(), catalog)
    }

    /// Register the route with its unlock intents served by `unlock`.
    pub fn register_with_unlock(
        stop: StopSignal,
        unlock: ControlUnlock,
        catalog: &mut ResidentEndpointCatalog,
    ) -> Result<ResidentEndpointRoute, ResidentEndpointCatalogError> {
        Self::register_with(stop, unlock, None, catalog)
    }

    /// Register the route with its unlock intents, and the launch intent
    /// served by `launch` when there is one.
    pub fn register_with(
        stop: StopSignal,
        unlock: ControlUnlock,
        launch: Option<Launcher>,
        catalog: &mut ResidentEndpointCatalog,
    ) -> Result<ResidentEndpointRoute, ResidentEndpointCatalogError> {
        Self::register_with_panel(stop, unlock, launch, None, catalog)
    }

    pub fn register_with_panel(
        stop: StopSignal, unlock: ControlUnlock, launch: Option<Launcher>,
        panel: Option<PanelOpener>, catalog: &mut ResidentEndpointCatalog,
    ) -> Result<ResidentEndpointRoute, ResidentEndpointCatalogError> {
        catalog.register(RESIDENT_CONTROL_ROUTE, "Resident control", move |_| {
            Ok(Self {
                stop: stop.clone(),
                unlock: unlock.clone(),
                launch: launch.clone(),
                panel: panel.clone(),
                stop_asked: false,
            })
        })?;
        Ok(route(RESIDENT_CONTROL_ROUTE))
    }
}

impl Drop for ResidentControlEndpoint {
    /// The asking session has ended, its reply written: the stop goes now.
    fn drop(&mut self) {
        if self.stop_asked {
            self.stop.raise();
        }
    }
}

impl ProjectionCatalog for ResidentControlEndpoint {
    fn describe(&self) -> EndpointDescriptor {
        EndpointDescriptor {
            label: "Djinn resident control".into(),
            projections: vec![ProjectionOffer {
                label: "Resident control".into(),
                request: request(CONTROL_SESSION),
            }],
        }
    }
}

impl ProjectionSource for ResidentControlEndpoint {
    type Error = String;

    fn snapshot(&mut self, request: ProjectionRequest) -> Result<ProjectionSnapshot, Self::Error> {
        if request.session.0 != CONTROL_SESSION {
            return Err("resident-control snapshot names another session".into());
        }
        Ok(card_snapshot(CONTROL_SESSION, "Resident control", b"{}"))
    }
}

impl PresentationSource for ResidentControlEndpoint {
    type Error = String;

    fn resource(&mut self, _: ResourceRequest) -> Result<ResourceResponse, Self::Error> {
        Err("resident control serves no resources".into())
    }
}

impl IntentSink for ResidentControlEndpoint {
    type Error = String;

    fn invoke(&mut self, intent: IntentInvocation) -> Result<IntentResult, Self::Error> {
        if intent.session.0 != CONTROL_SESSION {
            return Err("resident-control intent names another session".into());
        }
        // Owned and cleared on every path out, refused or not.
        let payload = zeroize::Zeroizing::new(intent.payload);
        match intent.intent.as_str() {
            STOP_INTENT => {
                if !self.stop_asked {
                    self.stop_asked = true;
                    let stop = self.stop.clone();
                    std::thread::spawn(move || {
                        std::thread::sleep(STOP_FALLBACK);
                        stop.raise();
                    });
                }
                Ok(IntentResult::Accepted)
            },
            UNLOCK_INTENT => Ok(match &self.unlock.passphrase {
                Some(unlock) => answer(unlock(&payload)),
                None => refused("a passphrase unlock"),
            }),
            UNLOCK_NATIVE_INTENT => Ok(match &self.unlock.native {
                Some(unlock) if payload.is_empty() => answer(unlock()),
                Some(_) => IntentResult::Rejected {
                    reason: "the native unlock carries nothing".into(),
                },
                None => refused("a native unlock"),
            }),
            LOCK_INTENT => Ok(match &self.unlock.lock {
                Some(lock) if payload.is_empty() => answer(lock()),
                Some(_) => IntentResult::Rejected { reason: "the lock carries nothing".into() },
                None => refused("a lock"),
            }),
            OPEN_PANEL_INTENT => Ok(match (self.panel.as_ref(), parse_panel_focus(&payload)) {
                (Some(open), Some(focus)) => answer(open(focus)),
                _ => refused("a Mere window"),
            }),
            LAUNCH_INTENT => Ok(match (&self.launch, std::str::from_utf8(&payload)) {
                (Some(launch), Ok(app)) => answer(launch(app)),
                (Some(_), Err(_)) => IntentResult::Rejected {
                    reason: "the launch names an application in UTF-8".into(),
                },
                (None, _) => refused("an application launch"),
            }),
            _ => Ok(IntentResult::Rejected {
                reason: format!(
                    "resident control takes {STOP_INTENT}, {UNLOCK_INTENT}, {UNLOCK_NATIVE_INTENT}, {LOCK_INTENT}, {OPEN_PANEL_INTENT} or {LAUNCH_INTENT}"
                ),
            }),
        }
    }
}

fn parse_panel_focus(bytes: &[u8]) -> Option<mere_overmap::owner_window::Focus> {
    if bytes.len() > 512 { return None; }
    let focus: mere_overmap::owner_window::Focus = serde_json::from_slice(bytes).ok()?;
    (focus.domain.is_some() || (focus.graph.is_none() && focus.mere_id.is_none())).then_some(focus)
}

pub async fn request_panel(client: &mut AppBrokerClient, focus: &mere_overmap::owner_window::Focus) -> Result<(), AppClientError> {
    let bytes = serde_json::to_vec(focus).expect("a focus is JSON data");
    control_intent(client, OPEN_PANEL_INTENT, bytes, "the Mere window").await
}

fn answer(result: Result<(), String>) -> IntentResult {
    match result {
        Ok(()) => IntentResult::Accepted,
        Err(reason) => IntentResult::Rejected { reason },
    }
}

fn refused(what: &str) -> IntentResult {
    IntentResult::Rejected {
        reason: format!("this resident takes no {what} on its control route"),
    }
}

/// Read the status through an open `resident-status-v1` route.
async fn status_card(
    client: &mut AppBrokerClient,
) -> Result<(ProjectionSession, PortableCardV1), AppClientError> {
    client.open_session().await?;
    let snapshot = client.snapshot(request(STATUS_SESSION)).await?;
    let offer = snapshot
        .presentation
        .offers
        .values()
        .flatten()
        .next()
        .ok_or_else(|| AppClientError::Refused("the status snapshot has no card".into()))?;
    let card: PortableCardV1 = serde_json::from_slice(
        &client
            .resource(snapshot.session.clone(), offer.resource)
            .await?,
    )?;
    Ok((snapshot.session, card))
}

pub async fn read_status(client: &mut AppBrokerClient) -> Result<ResidentStatusV1, AppClientError> {
    let (session, card) = status_card(client).await?;
    let resource = *card
        .media
        .first()
        .ok_or_else(|| AppClientError::Refused("the status card has no typed resource".into()))?;
    Ok(serde_json::from_slice(
        &client.resource(session, resource).await?,
    )?)
}

/// Read the optional redacted lifecycle resource on the same admitted status
/// route. Absence is disabled coverage, never a successful empty observation.
pub async fn read_diagnostics(
    client: &mut AppBrokerClient,
) -> Result<Option<serde_json::Value>, AppClientError> {
    let (session, card) = status_card(client).await?;
    let Some(resource) = card.media.get(1) else {
        return Ok(None);
    };
    let bytes = client.resource(session, *resource).await?;
    let value: serde_json::Value = serde_json::from_slice(&bytes)?;
    if value.get("schema").and_then(|v| v.as_str()) != Some("djinn.lifecycle-diagnostics/v1") {
        return Err(AppClientError::Refused(
            "unsupported resident diagnostics schema".into(),
        ));
    }
    Ok(Some(value))
}

/// Ask the resident to stop through an open `resident-control-v1` route.
pub async fn request_stop(client: &mut AppBrokerClient) -> Result<(), AppClientError> {
    control_intent(client, STOP_INTENT, Vec::new(), "stop").await
}

/// Unlock the resident by passphrase through an open `resident-control-v1`
/// route: what `djinn --unlock` sends once the terminal has the passphrase.
pub async fn request_unlock(
    client: &mut AppBrokerClient,
    passphrase: &[u8],
) -> Result<(), AppClientError> {
    control_intent(client, UNLOCK_INTENT, passphrase.to_vec(), "unlock").await
}

/// Ask the resident to launch a granted application by the launch its owner
/// grant pins (`djinn --launch <app>`).
pub async fn request_launch(client: &mut AppBrokerClient, app: &str) -> Result<(), AppClientError> {
    control_intent(client, LAUNCH_INTENT, app.as_bytes().to_vec(), "the launch").await
}

/// Ask the resident to show its own unlock prompt: nothing crosses the pipe.
pub async fn request_native_unlock(client: &mut AppBrokerClient) -> Result<(), AppClientError> {
    control_intent(
        client,
        UNLOCK_NATIVE_INTENT,
        Vec::new(),
        "the native unlock",
    )
    .await
}

pub(crate) async fn control_intent(
    client: &mut AppBrokerClient,
    intent: &str,
    payload: Vec<u8>,
    what: &str,
) -> Result<(), AppClientError> {
    client.open_session().await?;
    let invocation = IntentInvocation {
        session: ProjectionSession(CONTROL_SESSION.into()),
        target: InstanceId(0),
        observed_epoch: SceneEpoch(1),
        observed_revision: Revision(1),
        intent: intent.into(),
        payload,
    };
    let body = client
        .request_body(CarrierRequestBody::Intent(invocation))
        .await?;
    match body {
        CarrierResponseBody::Intent(IntentResult::Accepted) => Ok(()),
        CarrierResponseBody::Intent(other) => Err(AppClientError::Refused(format!(
            "{what} was not accepted: {other:?}"
        ))),
        _ => Err(AppClientError::Refused(format!(
            "the resident answered {what} with something else"
        ))),
    }
}

#[cfg(test)]
mod tests {
    use std::sync::atomic::{AtomicUsize, Ordering};

    use super::*;

    fn invocation(intent: &str, payload: &[u8]) -> IntentInvocation {
        IntentInvocation {
            session: ProjectionSession(CONTROL_SESSION.into()),
            target: InstanceId(0),
            observed_epoch: SceneEpoch(1),
            observed_revision: Revision(1),
            intent: intent.into(),
            payload: payload.to_vec(),
        }
    }

    /// Ruling 88: the stop waits for the asking session to end, so its
    /// reply is written first; a session left open still stops in time.
    #[tokio::test]
    async fn a_stop_is_raised_when_the_asking_session_ends() {
        use std::time::Duration;
        let stop = StopSignal::default();
        let mut control = ResidentControlEndpoint::new(stop.clone());
        assert_eq!(
            control.invoke(invocation(STOP_INTENT, b"")).unwrap(),
            IntentResult::Accepted
        );
        let early = tokio::time::timeout(Duration::from_millis(100), stop.raised()).await;
        assert!(early.is_err(), "not raised while the session is open");
        drop(control);
        tokio::time::timeout(Duration::from_millis(100), stop.raised())
            .await
            .expect("raised when the session ends");

        let held = StopSignal::default();
        let mut open = ResidentControlEndpoint::new(held.clone());
        open.invoke(invocation(STOP_INTENT, b"")).unwrap();
        tokio::time::timeout(STOP_FALLBACK + Duration::from_secs(1), held.raised())
            .await
            .expect("raised by the fallback while the session stays open");
        drop(open);
    }

    /// The launch intent names a granted application; the resident's
    /// launcher decides, and an endpoint without one refuses.
    #[test]
    fn the_launch_intent_asks_the_launcher_by_label() {
        let asked = Arc::new(std::sync::Mutex::new(Vec::new()));
        let seen = Arc::clone(&asked);
        let launcher: Launcher = Arc::new(move |app: &str| {
            seen.lock().unwrap().push(app.to_string());
            match app {
                "knot-editor" => Ok(()),
                other => Err(format!("{other} has no launch in its owner grant")),
            }
        });
        let invoke = |control: &mut ResidentControlEndpoint, app: &[u8]| {
            control
                .invoke(IntentInvocation {
                    session: ProjectionSession(CONTROL_SESSION.into()),
                    target: InstanceId(0),
                    observed_epoch: SceneEpoch(1),
                    observed_revision: Revision(1),
                    intent: LAUNCH_INTENT.into(),
                    payload: app.to_vec(),
                })
                .unwrap()
        };
        let mut control = ResidentControlEndpoint::new(StopSignal::default());
        assert!(matches!(invoke(&mut control, b"knot-editor"), IntentResult::Rejected { .. }), "no launcher, no launch");
        control.launch = Some(launcher);
        assert!(matches!(invoke(&mut control, b"knot-editor"), IntentResult::Accepted));
        assert!(matches!(invoke(&mut control, b"turnstone"), IntentResult::Rejected { .. }));
        assert!(matches!(invoke(&mut control, &[0xff]), IntentResult::Rejected { .. }));
        assert_eq!(*asked.lock().unwrap(), ["knot-editor", "turnstone"]);
    }

    #[test]
    fn panel_intent_only_accepts_a_focus_and_returns_an_ack() {
        let count = Arc::new(AtomicUsize::new(0));
        let mut control = ResidentControlEndpoint::new(StopSignal::default());
        let hits = count.clone();
        control.panel = Some(Arc::new(move |focus| {
            assert_eq!(focus.domain.unwrap().as_str(), "notes");
            hits.fetch_add(1, Ordering::SeqCst);
            Ok(())
        }));
        let mut invoke = |payload: &[u8]| control.invoke(IntentInvocation {
            session: ProjectionSession(CONTROL_SESSION.into()), target: InstanceId(0),
            observed_epoch: SceneEpoch(1), observed_revision: Revision(1),
            intent: OPEN_PANEL_INTENT.into(), payload: payload.to_vec(),
        }).unwrap();
        for invalid in [br#"{"domain":"notes","roster":["me"]}"#.as_slice(),
                        br#"{"domain":"../notes"}"#, br#"{"graph":"00000000-0000-0000-0000-000000000001"}"#] {
            assert!(matches!(invoke(invalid), IntentResult::Rejected { .. }));
        }
        assert_eq!(invoke(br#"{"domain":"notes"}"#), IntentResult::Accepted);
        assert_eq!(count.load(Ordering::SeqCst), 1);
    }

    /// Ruling 47: `unlock-native-v1` carries nothing. A payload, a
    /// passphrase sent where none belongs, is refused before the resident's
    /// prompt runs; the empty one runs it.
    #[test]
    fn the_native_unlock_refuses_any_payload() {
        let prompts = Arc::new(AtomicUsize::new(0));
        let counted = Arc::clone(&prompts);
        let mut control = ResidentControlEndpoint {
            stop_asked: false,
            stop: StopSignal::default(),
            launch: None,
            panel: None,
            unlock: ControlUnlock {
                passphrase: None,
                native: Some(Arc::new(move || {
                    counted.fetch_add(1, Ordering::SeqCst);
                    Ok(())
                })),
                lock: None,
            },
        };
        let refused = control
            .invoke(invocation(UNLOCK_NATIVE_INTENT, b"a passphrase"))
            .unwrap();
        assert!(
            matches!(&refused, IntentResult::Rejected { reason } if reason.contains("carries nothing")),
            "{refused:?}"
        );
        assert_eq!(prompts.load(Ordering::SeqCst), 0, "no prompt ran");
        let accepted = control
            .invoke(invocation(UNLOCK_NATIVE_INTENT, b""))
            .unwrap();
        assert_eq!(accepted, IntentResult::Accepted);
        assert_eq!(prompts.load(Ordering::SeqCst), 1);
    }
}
