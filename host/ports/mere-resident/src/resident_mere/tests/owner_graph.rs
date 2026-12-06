// Copyright 2026 Mark Alan Boykin
// SPDX-License-Identifier: MPL-2.0

use super::*;

#[tokio::test(flavor = "multi_thread")]
async fn owner_browses_an_existing_record_while_turnstone_is_denied() {
    let fixture = fixture(57, "notes").await;
    let mere = fixture
        .reservoir
        .meres()
        .await
        .unwrap()
        .into_iter()
        .find(|m| m.domain.as_str() == "notes")
        .unwrap();
    let app = AppId::new("turnstone");
    let route = AppRouteId::new(&fixture.route).unwrap();
    fixture
        .grants
        .update(|p| p.set_denied(app.clone(), route.clone(), true));
    let empty = fixture.routes.owner_saved_graph(&mere, None).await.unwrap();
    assert!(
        empty.sessions.is_empty(),
        "an owner read must not mint the first session"
    );
    let mut writer = fixture.attach("knot-editor").await;
    let projection = graph(&mut writer);
    assert_eq!(
        writer
            .invoke(apply(
                &projection,
                vec![node(1), retitle(1, "Saved field note")]
            ))
            .unwrap(),
        IntentResult::Accepted
    );
    let reading = fixture.routes.owner_saved_graph(&mere, None).await.unwrap();
    assert_eq!(reading.sessions.len(), 1);
    assert_eq!(reading.nodes.len(), 1);
    assert_eq!(reading.nodes[0].title, "Saved field note");
    assert!(
        reading.nodes[0]
            .fields
            .iter()
            .any(|(label, value)| label == "Address" && !value.is_empty())
    );
    assert_eq!(
        fixture
            .routes
            .owner_saved_graph(&mere, reading.selected)
            .await
            .unwrap(),
        reading
    );
    assert!(fixture.grants.current().permits(&app, &route).is_err());
    assert!(
        fixture
            .routes
            .owner_saved_graph(&mere, Some(SessionId(uuid::Uuid::nil())))
            .await
            .is_err()
    );
    let mut search = Default::default();
    let hits = fixture
        .routes
        .search_owner_records(vec![mere.clone()], "FIELD note", &mut search)
        .await;
    assert_eq!(hits.len(), 1);
    assert_eq!(hits[0].record, reading.nodes[0].key);
    assert_eq!(hits[0].focus.graph, reading.selected);
    assert!(
        fixture
            .routes
            .search_owner_records(vec![mere.clone()], "absent", &mut search)
            .await
            .is_empty()
    );
    assert!(
        fixture
            .routes
            .search_owner_records(vec![], "FIELD note", &mut search)
            .await
            .is_empty()
    );
    assert!(fixture.grants.current().permits(&app, &route).is_err());
    let id = reading.nodes[0].key.parse().unwrap();
    assert!(
        fixture
            .routes
            .turnstone_destination(&mere, reading.selected, Some(id))
            .await
            .is_err()
    );
    fixture
        .grants
        .update(|p| p.set_denied(app.clone(), route.clone(), false));
    let address = fixture
        .routes
        .turnstone_destination(&mere, reading.selected, Some(id))
        .await
        .unwrap();
    assert_eq!(
        address,
        format!(
            "mere://resident/notes@{}/{}#{id}",
            mere.id,
            reading.selected.unwrap().as_uuid()
        )
    );
    assert!(
        fixture
            .routes
            .turnstone_destination(&mere, reading.selected, Some(uuid::Uuid::nil()))
            .await
            .is_err()
    );
}
