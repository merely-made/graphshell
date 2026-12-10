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

/// Two independent Djinn identities and stores, exchanging the same files as
/// the desktop. Only the sockets are restricted to loopback.
#[tokio::test(flavor = "multi_thread")]
async fn remote_search_requires_the_issued_mere_and_the_invited_reader() {
    use crate::remote_search::RemoteSearch;
    use castellan::custody::{IdentityStorage, IdentityVault, InMemoryStorage, Profile};
    use mere_overmap::owner_window::Focus;
    use personae::{Ed25519Keypair, IdentityProvider, PersonaId, ProfileId};
    fn custody(seed: u8) -> Arc<castellan::authority::PersonaeHost<InMemoryStorage>> {
        let store = InMemoryStorage::new();
        let profile = Profile::new(
            ProfileId("search-fixture".into()),
            "Search fixture",
            Ed25519Keypair::from_seed([seed; 32]),
        );
        store.save_profile(&profile).unwrap();
        Arc::new(castellan::authority::PersonaeHost::new(
            IdentityVault::with_profile(store, profile),
            None,
            dramatis::view::VaultProtectionView::Ephemeral,
        ))
    }
    let make = |f: &Fixture, c: Arc<dyn dramatis_resident::custody_host::ResidentCustody>| {
        RemoteSearch::new(
            f.routes.clone(),
            f.reservoir.weak_reader(),
            c,
            f._root.path(),
            transport::BindIps::LOOPBACK,
        )
    };
    let owner_vault = tempfile::tempdir().unwrap();
    let (alice, _) = crate::resident_mere::fixture::retained_custody(owner_vault.path());
    let bob = custody(49);
    let owner_id = PersonaId::for_master(&alice.master_public_key().to_bytes());
    let guest_id = PersonaId::for_master(&bob.master_public_key().to_bytes());
    let a = fixture(owner_id.as_uuid().as_u128(), "notes").await;
    let b = fixture(guest_id.as_uuid().as_u128(), "notes").await;
    // Each device keeps its wallet beside its data root (D94).
    crate::resident_mere::fixture::seed_device_wallet(a._root.path(), alice.master_public_key().to_bytes());
    crate::resident_mere::fixture::seed_device_wallet(b._root.path(), bob.master_public_key().to_bytes());
    let server = make(&a, alice.clone());
    let client = make(&b, bob.clone());
    let row = a.reservoir.meres().await.unwrap().remove(0);
    let mut writer = a.attach("knot-editor").await;
    let projection = graph(&mut writer);
    assert_eq!(
        writer
            .invoke(apply(&projection, vec![node(1), retitle(1, "Marsh wren")]))
            .unwrap(),
        IntentResult::Accepted
    );
    let sid = a
        .routes
        .owner_saved_graph(&row, None)
        .await
        .unwrap()
        .selected
        .unwrap();
    let focus = Focus {
        domain: Some(row.domain.clone()),
        mere_id: Some(row.id),
        graph: Some(sid),
    };
    let contact = client.contact().unwrap();
    assert!(!server.status().await.enabled);
    assert!(server.issue(&focus, &contact).await.is_err());
    server.enable(true).await.unwrap();
    let file = server.issue(&focus, &contact).await.unwrap();
    assert!(
        server.import(&file).is_err(),
        "even the issuer is not this recipient"
    );
    let mut renamed: serde_json::Value = serde_json::from_slice(&file).unwrap();
    renamed["domain"] = "different".into();
    assert!(client.import(&serde_json::to_vec(&renamed).unwrap()).is_err());
    client.import(&file).unwrap();
    let mut status = client.status().await;
    let key = status.sources.remove(0).0;
    let reservoir = status.reservoirs.remove(0).0;
    assert!(client.search_reservoir("unknown", "wren").await.is_err());
    let matches = client.search_reservoir(&reservoir, "wren").await.unwrap();
    assert_eq!(matches.len(), 1);
    assert_eq!(matches[0].0, key);
    assert_eq!(matches[0].1.focus, focus);
    let rows = client.search(&key, "wren".into()).await.unwrap();
    assert_eq!(rows.len(), 1);
    assert_eq!(rows[0].focus, focus);
    assert_eq!(rows[0].title, "Marsh wren");
    assert_eq!(
        client.graph(&key, &focus).await.unwrap().nodes[0].key,
        rows[0].record
    );
    let mut other = focus.clone();
    other.mere_id = Some(MereId(uuid::Uuid::nil()));
    assert!(client.graph(&key, &other).await.is_err());
    server.enable(false).await.unwrap();
    server.enable(true).await.unwrap();
    assert!(
        client.verify(&key).await.is_ok(),
        "the stored ticket survives restarting the listener"
    );
    server.withdraw(&key).unwrap();
    assert!(client.verify(&key).await.is_err());
    assert!(client.search(&key, "wren".into()).await.is_err());
    assert!(client.graph(&key, &focus).await.is_err());
    let renewed = server.issue(&focus, &contact).await.unwrap();
    client.import(&renewed).unwrap();
    let renewed_key = server.status().await.issued.remove(0).0;
    assert!(client.verify(&renewed_key).await.is_ok());
    alice.lock_vault().unwrap();
    assert!(!server.status().await.available);
    assert!(client.graph(&renewed_key, &focus).await.is_err());
}
