// Copyright 2026 Mark Alan Boykin
// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.
// SPDX-License-Identifier: MPL-2.0

//! Harness plan rulings 7 to 9, in process: only djinn's own label reads the
//! resident's status or stops it, the status route takes no intent, the stop
//! reaches the run loop's signal, and a non-installed start names every
//! default endpoint it would take. The harness reads djinn's wire forms with
//! its own types, so they are held together here.

use std::sync::Arc;
use std::time::Duration;

use castellan::authority::PersonaeHost;
use castellan::custody::{IdentityVault, InMemoryStorage, Profile};
use mere_resident::door::app_broker::{AppEndpointCatalog, serve_app_broker};
use mere_resident::build_identity::BuildV1;
use mere_resident::door::device_broker::default_device_endpoint;
use mere_resident::resident_events::EVENTS_SCHEMA;
use mere_resident::resident_status::{
    self, AgentListenerV1, LockStateV1, RESIDENT_APP, RESIDENT_CONTROL_ROUTE,
    RESIDENT_STATUS_ROUTE, ResidentControlEndpoint, ResidentEndpointsV1, ResidentStatusEndpoint,
    ResidentStatusSource, ResidentStatusV1, STATUS_SCHEMA, StartupUnlockV1, StopSignal,
    SyncStatusV1, default_endpoints_taken,
};
use djinn::door::app_admission::{AllowedAppRoutes, AppRouteGrants};
use ostiary::app_admission::{AppAdmissionError, AppId, AppRouteId, default_app_endpoint};
use ostiary::app_client::AppClientError;
use graphshell_door::projection::AppBrokerClient;
use dramatis::view::VaultProtectionView;
use ostiary::route::ResidentEndpointRoute;
use graphshell_host::endpoint_catalog::ResidentEndpointCatalog;
use personae::{Ed25519Keypair, ProfileId};
use uuid::Uuid;

fn endpoint_name() -> String {
    #[cfg(windows)]
    return format!(r"\\.\pipe\djinn-resident-status-test-{}", Uuid::new_v4());
    #[cfg(not(windows))]
    return std::env::temp_dir()
        .join(format!(
            "djinn-resident-status-test-{}.sock",
            Uuid::new_v4()
        ))
        .display()
        .to_string();
}

fn fixture() -> ResidentStatusV1 {
    ResidentStatusV1 {
        schema: STATUS_SCHEMA.into(),
        build: Some(BuildV1 {
            version: "0.0.3-dev.20261201120000".into(),
            commit: Some("ae7be6295f86c30911cab229b83512b9e266f637".into()),
            dirty: Some(true),
        }),
        pid: 4242,
        started_ms: 1_791_213_240_000,
        installed: false,
        ready: true,
        startup_unlock: StartupUnlockV1::Passphrase,
        protection: VaultProtectionView::Passphrase.into(),
        lock: LockStateV1::Unlocked,
        endpoints: ResidentEndpointsV1 {
            agent: "agent".into(),
            agent_listener: AgentListenerV1::Receipt,
            browser: "browser".into(),
            app: "app".into(),
        },
        sync: Some(SyncStatusV1 {
            node_id: "ab".repeat(32),
            ticket: "ticket".into(),
        }),
        connections: Vec::new(),
        services: None,
    }
}

fn resident_host() -> Arc<PersonaeHost<InMemoryStorage>> {
    let profile = Profile::new(
        ProfileId("default".into()),
        "Default",
        Ed25519Keypair::from_seed([0x5e; 32]),
    );
    Arc::new(PersonaeHost::new(
        IdentityVault::with_profile(InMemoryStorage::new(), profile),
        None,
        VaultProtectionView::Ephemeral,
    ))
}

async fn open(endpoint: &str, app: &str, route: &str) -> Result<AppBrokerClient, AppClientError> {
    AppBrokerClient::open_declared_route_at(
        endpoint,
        AppId::new(app),
        AppRouteId::new(route).unwrap(),
        mere_resident::applications::resident_declaration(),
    )
    .await
}

/// Status names each admitted connection with what its label rests on and
/// the OS account of its peer, and drops it when the connection ends.
#[tokio::test(flavor = "multi_thread")]
async fn status_reports_each_connection_with_its_identity_basis() {
    use ostiary::declaration::IdentityBasis;
    use mere_resident::resident_status::ConnectionLedger;
    let catalog = AppEndpointCatalog::new(ResidentEndpointCatalog::new());
    let grants = AppRouteGrants::new(AllowedAppRoutes::none());
    let status = ResidentStatusSource::new(fixture());
    let route = catalog
        .update(|catalog| ResidentStatusEndpoint::register(status.clone(), catalog))
        .await
        .unwrap();
    resident_status::grant(&grants, route);
    mere_resident::applications::install(&grants, vec![mere_resident::applications::resident_grant()]);
    catalog.set_connection_ledger(ConnectionLedger::new(status.clone()));
    let endpoint = endpoint_name();
    let server = {
        let (endpoint, grants, catalog) = (endpoint.clone(), grants.clone(), catalog.clone());
        tokio::spawn(async move {
            let _ = serve_app_broker(
                &endpoint,
                std::sync::Arc::new(dramatis_resident::keeper::Keeper::new(resident_host())),
                grants,
                60_000,
                None,
                catalog,
            )
            .await;
        })
    };
    let mut client = None;
    for _ in 0..100 {
        if let Ok(opened) = open(&endpoint, RESIDENT_APP, RESIDENT_STATUS_ROUTE).await {
            client = Some(opened);
            break;
        }
        tokio::time::sleep(Duration::from_millis(20)).await;
    }
    let mut client = client.expect("djinn's label is admitted");
    let read = resident_status::read_status(&mut client).await.unwrap();
    assert_eq!(read.connections.len(), 1, "the reading connection itself");
    let connection = &read.connections[0];
    assert_eq!(connection.app, RESIDENT_APP);
    assert_eq!(connection.route, RESIDENT_STATUS_ROUTE);
    assert_eq!(connection.identity, IdentityBasis::Development);
    #[cfg(unix)]
    assert_eq!(connection.peer.as_deref(), Some(format!("uid:{}", peer_facts::effective_uid()).as_str()));
    client.close().await.unwrap();
    tokio::time::timeout(Duration::from_secs(5), async {
        while !status.read().connections.is_empty() {
            tokio::time::sleep(Duration::from_millis(10)).await;
        }
    })
    .await
    .expect("the ended connection leaves status");
    server.abort();
}

#[tokio::test(flavor = "multi_thread")]
async fn only_djinn_reads_the_status_and_stops_the_resident() {
    let catalog = AppEndpointCatalog::new(ResidentEndpointCatalog::new());
    let grants = AppRouteGrants::new(AllowedAppRoutes::new([(
        AppId::new("turnstone"),
        ResidentEndpointRoute::new("identity", Duration::from_millis(50)).unwrap(),
    )]));
    let events = mere_resident::resident_events::EventLog::open(
        None,
        Some(mere_resident::resident_events::DiagnosticsConfig {
            ingress_records: 8,
            ingress_bytes: 16384,
            ingress_age_secs: 60,
            retained_records: 8,
            retained_bytes: 16384,
            retained_age_secs: 60,
            sample_rate: 1.0,
        }),
    )
    .unwrap();
    let mut receipt = events.diagnostic_cursor().unwrap().unwrap();
    events.emit(
        "ready",
        serde_json::json!({"profile":"private", "error":"private"}),
    );
    let status = ResidentStatusSource::new(fixture()).with_events(events.clone());
    let stop = StopSignal::default();
    let route = catalog
        .update(|catalog| ResidentStatusEndpoint::register(status.clone(), catalog))
        .await
        .unwrap();
    resident_status::grant(&grants, route);
    mere_resident::applications::install(&grants, vec![mere_resident::applications::resident_grant()]);
    let route = catalog
        .update(|catalog| ResidentControlEndpoint::register(stop.clone(), catalog))
        .await
        .unwrap();
    resident_status::grant(&grants, route);
    mere_resident::applications::install(&grants, vec![mere_resident::applications::resident_grant()]);

    let endpoint = endpoint_name();
    let server = {
        let (endpoint, grants, catalog) = (endpoint.clone(), grants.clone(), catalog.clone());
        tokio::spawn(async move {
            let _ = serve_app_broker(
                &endpoint,
                std::sync::Arc::new(dramatis_resident::keeper::Keeper::new(resident_host())),
                grants,
                60_000,
                None,
                catalog,
            )
            .await;
        })
    };

    // The positive control: djinn's label reads the status.
    let mut client = None;
    for _ in 0..100 {
        if let Ok(opened) = open(&endpoint, RESIDENT_APP, RESIDENT_STATUS_ROUTE).await {
            client = Some(opened);
            break;
        }
        tokio::time::sleep(Duration::from_millis(20)).await;
    }
    let mut client = client.expect("djinn's label is admitted");
    assert_eq!(
        resident_status::read_status(&mut client).await.unwrap(),
        fixture()
    );
    client.close().await.unwrap();
    let mut inspector = open(&endpoint, RESIDENT_APP, RESIDENT_STATUS_ROUTE)
        .await
        .unwrap();
    let diagnostic = resident_status::read_diagnostics(&mut inspector)
        .await
        .unwrap()
        .unwrap();
    assert_eq!(
        diagnostic["observations"]["records"][0]["payload"]["phase"],
        "ready"
    );
    assert!(!diagnostic.to_string().contains("private"));
    inspector.close().await.unwrap();
    let cli_endpoint = endpoint.clone();
    let output = tokio::task::spawn_blocking(move || {
        std::process::Command::new(env!("CARGO_BIN_EXE_djinn"))
            .args(["--resident-diagnostics", "--app-endpoint", &cli_endpoint])
            .output()
            .unwrap()
    })
    .await
    .unwrap();
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    let from_cli: serde_json::Value = serde_json::from_slice(&output.stdout).unwrap();
    assert_eq!(
        from_cli["observations"]["records"][0]["payload"]["phase"],
        "ready"
    );
    assert!(!String::from_utf8_lossy(&output.stdout).contains("private"));
    assert_eq!(
        events
            .read_diagnostics(&mut receipt, 8)
            .unwrap()
            .unwrap()
            .observations
            .records
            .len(),
        1,
        "the admitted inspector did not consume the receipt reader"
    );

    // The status moves under the route, and the next read sees it.
    status.update(|status| status.ready = false);
    let mut again = open(&endpoint, RESIDENT_APP, RESIDENT_STATUS_ROUTE)
        .await
        .unwrap();
    assert!(
        !resident_status::read_status(&mut again)
            .await
            .unwrap()
            .ready
    );
    // The status route is read-only: a stop sent there is not accepted.
    assert!(resident_status::request_stop(&mut again).await.is_err());
    again.close().await.unwrap();

    // Other applications are refused both routes before a session opens:
    // Turnstone, known by its identity grant, is not granted the route, and an
    // unknown application is not allowed at all.
    for route in [RESIDENT_STATUS_ROUTE, RESIDENT_CONTROL_ROUTE] {
        let id = AppRouteId::new(route).unwrap();
        for (app, expected) in [
            (
                "turnstone",
                AppAdmissionError::RouteNotGranted { app: AppId::new("turnstone"), route: id.clone() },
            ),
            (
                "someone-elses-app",
                AppAdmissionError::NotAllowed(AppId::new("someone-elses-app")),
            ),
        ] {
            let refused = open(&endpoint, app, route).await;
            assert!(
                matches!(&refused, Err(AppClientError::Admission(refusal)) if *refusal == expected),
                "{app} must be refused {route} with {expected:?}, got {:?}",
                refused.map(|_| "a session")
            );
        }
    }

    // The stop reaches the signal the run loop waits on.
    let mut control = open(&endpoint, RESIDENT_APP, RESIDENT_CONTROL_ROUTE)
        .await
        .unwrap();
    resident_status::request_stop(&mut control).await.unwrap();
    tokio::time::timeout(Duration::from_secs(5), stop.raised())
        .await
        .expect("the stop intent raised the signal");
    server.abort();
}

/// Ruling 8, resident side: a start without `--installed` names each default
/// endpoint it would take; the installed one takes them.
#[test]
fn a_non_installed_start_names_every_default_endpoint() {
    let (browser, app) = (default_device_endpoint(), default_app_endpoint());
    let at_defaults =
        |installed| default_endpoints_taken(installed, true, (&browser, &browser), (&app, &app));
    assert_eq!(at_defaults(false).len(), 3, "{:?}", at_defaults(false));
    assert!(at_defaults(true).is_empty());
    assert!(
        default_endpoints_taken(false, false, ("mine-b", &browser), ("mine-a", &app)).is_empty()
    );
    let shouted = browser.to_uppercase();
    let one = default_endpoints_taken(false, false, (&shouted, &browser), ("mine-a", &app));
    assert_eq!(
        one.len(),
        usize::from(cfg!(windows)),
        "pipe names ignore case"
    );
}

/// The harness's standard endpoints are the ones graphshell and castellan
/// treat as the installed resident's.
#[test]
fn the_harness_walls_name_the_resident_defaults() {
    let walls = djinn_testkit::walls::standard_endpoints();
    assert!(walls.contains(&default_app_endpoint()), "{walls:?}");
    assert!(walls.contains(&default_device_endpoint()), "{walls:?}");
    #[cfg(windows)]
    assert!(walls.contains(&castellan::authority::STANDARD_WINDOWS_AGENT_ENDPOINT.to_string()));
}

/// The harness reads the status route and the event file with its own types.
#[test]
fn the_harness_reads_djinns_wire_forms() {
    let status = fixture();
    let read: djinn_testkit::ResidentStatus =
        serde_json::from_value(serde_json::to_value(&status).unwrap()).unwrap();
    assert_eq!(read.schema, djinn_testkit::status::STATUS_SCHEMA);
    assert_eq!((read.pid, read.ready), (4242, true));
    assert_eq!(
        (
            read.startup_unlock.as_str(),
            read.lock.as_str(),
            read.protection.as_str()
        ),
        ("passphrase", "unlocked", "passphrase")
    );
    assert_eq!(read.endpoints.agent_listener, "receipt");
    assert_eq!(read.sync.unwrap().ticket, "ticket");
    assert_eq!(EVENTS_SCHEMA, djinn_testkit::status::EVENTS_SCHEMA);
}

/// A resident built before it reported its build still reads, with none
/// (long-runs L5): the update adapter reads the installed one this way.
#[test]
fn an_older_residents_status_reads_with_no_build() {
    let mut old = serde_json::to_value(fixture()).unwrap();
    old.as_object_mut().unwrap().remove("build");
    let read: ResidentStatusV1 = serde_json::from_value(old).unwrap();
    assert_eq!(read.build, None);
    assert_eq!(read.pid, fixture().pid);
}

/// `djinn --version` prints what its build recorded (long-runs L5), the
/// record this test is compiled with too.
#[test]
fn djinn_reports_its_build() {
    let output = std::process::Command::new(env!("CARGO_BIN_EXE_djinn"))
        .arg("--version")
        .output()
        .unwrap();
    assert!(output.status.success(), "{}", String::from_utf8_lossy(&output.stderr));
    let build: BuildV1 = serde_json::from_slice(&output.stdout).unwrap();
    let expected = BuildV1::recorded(
        env!("CARGO_PKG_VERSION"),
        option_env!("DJINN_BUILD_VERSION"),
        option_env!("DJINN_BUILD_COMMIT"),
        option_env!("DJINN_BUILD_DIRTY"),
    )
    .unwrap();
    assert_eq!(build, expected);
}

/// The route carries the services report, names and counts only, and the
/// update adapter reads it with its own types (long-runs D59).
#[test]
fn the_update_adapter_reads_the_services_djinn_reports() {
    use mere_resident::resident_services::{ReservoirStateV1, ServiceReport};
    let grants = AppRouteGrants::new(AllowedAppRoutes::none());
    let served = |id: &str| ResidentEndpointRoute::new(id, Duration::from_millis(50)).unwrap();
    grants.update(|routes| {
        routes.serve(served(RESIDENT_STATUS_ROUTE));
        routes.serve(served("mere/private"));
    });
    mere_resident::applications::install(&grants, vec![mere_resident::applications::resident_grant()]);
    let status = ResidentStatusSource::new(fixture());
    assert_eq!(status.read().services, None, "none before every route is registered");
    status.set_services(ServiceReport {
        grants,
        reservoir: ReservoirStateV1::Unavailable,
        applications: vec![AppId::new("turnstone")],
        unopened_meres: ["secret".to_owned()].into(),
    });
    let text = serde_json::to_string(&status.read()).unwrap();
    assert!(!text.contains("mere/") && !text.contains("secret"), "{text}");
    let read: djinn_resident_upgrade::status::Status = serde_json::from_str(&text).unwrap();
    let services = read.services.unwrap();
    assert_eq!(services.reservoir, "unavailable");
    assert_eq!((services.meres.configured, services.meres.opened), (2, 1));
    let routes: Vec<_> = services
        .routes
        .iter()
        .map(|service| (service.name.as_str(), service.opened))
        .collect();
    assert_eq!(routes, [("reservoir", false), (RESIDENT_STATUS_ROUTE, true)]);
    // Named as granted at start, with no grant at the door: not configured.
    assert!(services.applications.is_empty());
    // An open reservoir that another build did not open is a loss.
    let mut before = services.clone();
    before.reservoir = "open".into();
    assert_eq!(before.lost(&services), ["the reservoir (unavailable)"]);
}
