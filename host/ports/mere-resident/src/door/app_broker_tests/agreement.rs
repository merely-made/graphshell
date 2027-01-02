use super::*;
use crate::resident_reservoir::ResidentReservoir;
use chirograph::{ResumeReply, ResumeRequest, Revision, SceneEpoch};
use graphshell_host::live_endpoint::LiveEndpoint;
use ostiary::route::ResidentEndpointRoute;
use std::time::Duration;

async fn connect(endpoint: &str, route: &str) -> AppBrokerClient {
    for _ in 0..50 {
        if let Ok(client) = AppBrokerClient::open_declared_route_at(
            endpoint,
            AppId::new("turnstone"),
            AppRouteId::new(route).unwrap(),
            declaring(&[route]),
        )
        .await
        {
            return client;
        }
        tokio::time::sleep(Duration::from_millis(20)).await;
    }
    panic!("could not connect to {route}");
}

#[tokio::test(flavor = "multi_thread")]
async fn reservoir_and_resumable_route_serve_every_agreed_legacy_minor() {
    let temp = tempfile::tempdir().unwrap();
    let reservoir = ResidentReservoir::open_fixture(
        temp.path(),
        personae::PersonaId::from_uuid(uuid::Uuid::new_v4()),
    )
    .await
    .unwrap();
    let mut catalog = ResidentEndpointCatalog::new();
    reservoir.register(&mut catalog, None).unwrap();
    catalog
        .register_resumable_notifying("live", "Live", |_| Ok(LiveEndpoint::new()))
        .unwrap();
    let grants = AppRouteGrants::new(AllowedAppRoutes::identity_for(AppId::new("turnstone")));
    grants.grant(AppId::new("turnstone"), ResidentReservoir::route());
    grants.grant(
        AppId::new("turnstone"),
        ResidentEndpointRoute::new("live", Duration::from_millis(50)).unwrap(),
    );

    #[cfg(windows)]
    let endpoint = format!(r"\\.\pipe\graphshell-agreement-{}", uuid::Uuid::new_v4());
    #[cfg(not(windows))]
    let endpoint = std::env::temp_dir()
        .join(short_sock_name("agree"))
        .display()
        .to_string();
    let address = endpoint.clone();
    let server = tokio::spawn(async move {
        serve_app_broker(
            &address,
            resident_host(),
            grants,
            60_000,
            None,
            AppEndpointCatalog::new(catalog),
        )
        .await
    });

    for route in [ResidentReservoir::route().id(), "live"] {
        for minor in 0..=4 {
            let mut client = connect(&endpoint, route).await;
            let offer = ProtocolVersion { major: 1, minor };
            let version = offer.common(ProtocolVersion::V1).unwrap();
            let open = CarrierRequestBody::Open(Box::new(SessionOpen {
                version: offer,
                capabilities: CapabilityProfile::default(),
            }));
            let CarrierResponseBody::Opened(opened) = client.request_body(open).await.unwrap()
            else {
                panic!("expected agreement");
            };
            assert_eq!(opened.version, version);
            let request = opened.descriptor.projections[0].request.clone();
            assert_eq!(request.version, version);
            let snapshot = client.snapshot(request.clone()).await.unwrap();
            assert_eq!(snapshot.version, version);
            assert_eq!(snapshot.session, request.session);
            if route == "live" {
                let cursor =
                    ResumeRequest::new(request.session.clone(), SceneEpoch(0), Revision(0));
                let reply = client
                    .request_body(CarrierRequestBody::Resume(cursor))
                    .await
                    .unwrap();
                let CarrierResponseBody::Resume(ResumeReply::Snapshot(frame)) = reply else {
                    panic!("a stale epoch must receive a fresh keyframe");
                };
                assert_eq!(frame.version, version);
                assert_eq!(frame.session, request.session);
            }
            let mut wrong = request.clone();
            wrong.version = ProtocolVersion::V1_4;
            assert!(client.snapshot(wrong).await.is_err());
            assert_eq!(client.snapshot(request).await.unwrap().version, version);
            client.close().await.unwrap();
        }
    }
    server.abort();
}
