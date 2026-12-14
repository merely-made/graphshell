// Copyright 2026 Mark Alan Boykin
// SPDX-License-Identifier: MPL-2.0

use super::*;
use mere_overmap::owner_window::OWNER_APPLICATION;
use mere_overmap::route_session::MereRouteSession;

fn drive(panel: &mut MereRouteSession, route: &mut crate::resident_mere::owner_route::OwnerRoute) {
    for _ in 0..256 {
        let outgoing = panel.take_outgoing();
        if outgoing.is_empty() {
            assert!(!panel.in_flight());
            return;
        }
        for item in outgoing {
            let answer = route.answer(&item).unwrap();
            panel.on_item(&answer);
        }
    }
    panic!("the owner window's route session never settled");
}

fn panel(route: &crate::resident_mere::owner_route::OwnerRoute) -> MereRouteSession {
    let descriptor = chirograph::wire::decode(&route.descriptor().unwrap()).unwrap();
    MereRouteSession::from_descriptor(
        descriptor,
        chirograph::CapabilityProfile::new([PresentationCapability::PortableCard]),
        OWNER_APPLICATION,
    )
    .unwrap()
    .reader()
}

#[tokio::test(flavor = "multi_thread")]
async fn the_owner_window_reads_the_sessions_graph_and_writes_nothing() {
    let fixture = fixture(58, "notes").await;
    let mere = fixture.reservoir.meres().await.unwrap().remove(0);
    assert!(
        fixture.routes.owner_route(&mere, None).await.is_err(),
        "an owner route must not mint the first session"
    );
    let mut writer = fixture.attach("knot-editor").await;
    let projection = graph(&mut writer);
    assert_eq!(
        writer
            .invoke(apply(&projection, vec![node(1), retitle(1, "Heron")]))
            .unwrap(),
        IntentResult::Accepted
    );
    let mut route = fixture.routes.owner_route(&mere, None).await.unwrap();
    // The inherited pipe has no session plane. Refusing Close is local and
    // leaves the same route usable for the reads below.
    let close = chirograph::wire::encode(&chirograph::CarrierRequest {
        id: 17,
        body: chirograph::CarrierRequestBody::Close,
    })
    .unwrap();
    let answer = route.answer(&close).unwrap();
    let chirograph::CarrierOutput::Response(response) = chirograph::wire::decode(&answer).unwrap()
    else {
        panic!("expected a response to Close");
    };
    assert_eq!(response.id, 17);
    let failure = response.body.unwrap_err();
    assert_eq!(failure.kind, chirograph::FailureKind::Refused);
    assert!(!failure.beyond);

    let offered: Vec<_> = route
        .describe()
        .projections
        .into_iter()
        .map(|offer| offer.request.session.0)
        .collect();
    assert_eq!(offered, [MERE_SESSIONS, MERE_GRAPH]);
    let mut panel = panel(&route);
    drive(&mut panel, &mut route);
    let source = panel.source().expect("the graph hydrates");
    assert!(source.read_only, "the owner window's graph is read-only");
    let titles: Vec<_> = source
        .graph
        .nodes()
        .map(|(key, _)| source.graph.node_display_label(key))
        .collect();
    assert_eq!(titles, ["Heron"]);
    assert_eq!(panel.model().sessions.len(), 1);
    assert_eq!(panel.model().sessions[0].id, route.attached());

    // Nothing writes: every intent is refused, the notes and archive stay closed.
    let invocation = IntentInvocation {
        session: ProjectionSession(MERE_SESSIONS.into()),
        target: InstanceId(0),
        observed_epoch: SceneEpoch(0),
        observed_revision: Revision(0),
        intent: MINT_SESSION_INTENT.into(),
        payload: Vec::new(),
    };
    assert!(matches!(
        route.invoke(invocation).unwrap(),
        IntentResult::Rejected { .. }
    ));
    let mut notes = MereEndpoint::sessions_request();
    notes.session = ProjectionSession(MERE_NOTES.into());
    assert!(route.snapshot(notes).is_err());
    let manifests = fixture.routes.owner_graph(&mere, None).await.unwrap();
    assert_eq!(manifests.sessions.len(), 1);

    // A write elsewhere reaches the window as a notice, and the graph rereads.
    let projection = graph(&mut writer);
    assert_eq!(
        writer
            .invoke(apply(&projection, vec![node(2), retitle(2, "Egret")]))
            .unwrap(),
        IntentResult::Accepted
    );
    for item in route.notices().unwrap() {
        panel.on_item(&item);
    }
    drive(&mut panel, &mut route);
    assert_eq!(panel.source().unwrap().graph.nodes().count(), 2);
    assert!(
        fixture
            .routes
            .owner_route(&mere, Some(SessionId(uuid::Uuid::nil())))
            .await
            .is_err()
    );
}
