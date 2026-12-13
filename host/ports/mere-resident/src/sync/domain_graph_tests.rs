// Copyright 2026 Mark Alan Boykin
// SPDX-License-Identifier: MPL-2.0

use super::super::personal_sync_host::domain_media::DomainMediaCache;
use super::*;
use crate::{
    domain_registry::{Authority, DomainRegistration, DomainRegistry},
    door::app_broker::AppEndpointCatalog,
    reservoir_custody::ReservoirCustody,
    resident_mere::MereRoutes,
    resident_reservoir::ResidentReservoir,
};
use catchment::{DomainId, MereBlobRef, MereRecord, ReservoirStore};
use djinn::door::app_admission::{AllowedAppRoutes, AppRouteGrants};
use graphshell_host::endpoint_catalog::ResidentEndpointCatalog;
use ostiary::app_admission::AppId;
use std::{path::Path, time::Duration};
use uuid::Uuid;

#[path = "domain_attachment_tests.rs"]
mod attachment;

#[cfg(unix)]
#[path = "../../tests/custodian_fixture/mod.rs"]
mod custodian_fixture;

fn signer(seed: u8) -> Arc<dyn ResidentCustody> {
    use castellan::custody::{IdentityStorage, IdentityVault, InMemoryStorage, Profile};
    let store = InMemoryStorage::new();
    let profile = Profile::new(
        personae::ProfileId("local".into()),
        "local",
        personae::Ed25519Keypair::from_seed([seed; 32]),
    );
    store.save_profile(&profile).unwrap();
    Arc::new(castellan::authority::PersonaeHost::new(
        IdentityVault::with_profile(store, profile),
        None,
        dramatis::view::VaultProtectionView::Ephemeral,
    ))
}

async fn enrolled(
    dir: &Path,
    vault: Option<&ReservoirCustody>,
    max_nodes: usize,
) -> (
    MereRoutes,
    ResidentReservoir,
    MereRecord,
    AppEndpointCatalog,
) {
    let person = crate::resident_mere::fixture::retained_persona();
    let keys = ReservoirCustody::fixture(person);
    let vault_id = vault.and_then(ReservoirCustody::vault_id);
    let mut index =
        ReservoirStore::<_, serde_json::Value>::open(keys.open_index(dir).await.unwrap(), person)
            .await
            .unwrap();
    let (record, _) = index
        .ensure_with_vault(DomainId::new("music").unwrap(), 0, vault_id)
        .await
        .unwrap();
    drop(index);
    let resident = ResidentReservoir::open(dir, keys).await.unwrap();
    let catalog = AppEndpointCatalog::new(ResidentEndpointCatalog::new());
    let grants = AppRouteGrants::new(AllowedAppRoutes::none());
    crate::applications::install(
        &grants,
        vec![crate::applications::grant_for(
            &AppId::new("woodshed"),
            &crate::resident_reservoir::mere_client_declaration(),
            None,
        )],
    );
    let mut reg = DomainRegistration::new(
        "music",
        AppId::new("woodshed"),
        "v1",
        Authority::graph(Arc::new(move |graph| {
            if graph.node_count() > max_nodes {
                Err(format!("test grammar node limit: {max_nodes}"))
            } else {
                Ok(())
            }
        })),
    );
    reg = reg.with_causal_history();
    let mut routes = MereRoutes::new(dir.into(), person, catalog.clone(), grants);
    if let (Some(id), Some(vault)) = (vault_id, vault) {
        reg = reg.with_vault(id);
        routes = routes.with_domain_vault(id, vault.clone()).unwrap();
    }
    routes = routes
        .with_registry(&DomainRegistry::new().register(reg).unwrap())
        .unwrap();
    (routes, resident, record, catalog)
}

pub(crate) async fn exercise_domains(
    dir: &Path,
    owner: Arc<PersonalSyncHost>,
    sibling: Arc<PersonalSyncHost>,
    owner_blobs: crate::resident_blobs::ResidentBlobCustody,
    sibling_blobs: crate::resident_blobs::ResidentBlobCustody,
) {
    use catchment::SessionId;
    use kernel::graph::AttributedDelta;
    use pandect::Author;
    use pandect::domain_graph::GraphLineEvent;

    // Each host holds its own lock state. This synthetic copy of an enrolled
    // vault uses the same wallet material independently on the two hosts.
    let credentials = dir.join("independent-vault");
    let (first_host, _) = crate::resident_mere::fixture::retained_custody(&credentials);
    let (second_host, _) = crate::resident_mere::fixture::retained_custody(&credentials);
    let make_vault = |host: Arc<dyn ResidentCustody>| {
        ReservoirCustody::new(
            host,
            credentials.join("retained-custody"),
            crate::resident_mere::fixture::retained_persona(),
        )
    };
    let first_vault = make_vault(first_host);
    let second_vault = make_vault(second_host.clone());
    let (first, reservoir_a, record_a, catalog_a) =
        enrolled(&dir.join("first-reservoir"), Some(&first_vault), 2).await;
    let (second, reservoir_b, record_b, catalog_b) =
        enrolled(&dir.join("second-reservoir"), Some(&second_vault), 1).await;
    // The writing resident goes through the real Djinn socket policy on
    // Unix. Only the fixture's consent prompts are unattended. The writer
    // key stays in the custodian, independently of the domain vault.
    #[cfg(unix)]
    let custodian = custodian_fixture::TestCustodian::start(
        "domain writer fixture",
        &[("local", [0xc2; 32])],
        djinn_custodian::policy::djinn_grants("none", "none"),
    );
    #[cfg(unix)]
    let writer = custodian.remote();
    #[cfg(not(unix))]
    let writer = signer(0xc2);
    let first = first
        .with_domain_transport(Some(owner.clone()), writer.clone())
        .with_domain_blobs(owner_blobs);
    let second = second
        .with_domain_transport(Some(sibling.clone()), signer(0xc3))
        .with_domain_blobs(sibling_blobs);
    let a = first
        .replicate_domain(&reservoir_a, "music", owner, writer.clone())
        .await
        .unwrap();
    second_host.lock_vault().unwrap();
    let b = second
        .replicate_domain(&reservoir_b, "music", sibling.clone(), signer(0xc3))
        .await
        .unwrap();
    let first_cache = DomainMediaCache::open(&dir.join("first-cache.redb"), 0)
        .await
        .unwrap();
    let cache_path = dir.join("second-cache.redb");
    let cache = DomainMediaCache::open(&cache_path, 2 * 1024 * 1024)
        .await
        .unwrap();
    let line = SessionId::new();
    let create = || GraphRecord {
        line,
        bases: vec![],
        event: GraphLineEvent::Mint,
    };
    #[cfg(unix)]
    {
        writer.lock_vault().unwrap();
        let error = a.author(create()).await.unwrap_err();
        assert!(error.contains("domain writer attestation") && error.contains("Locked"), "{error}");
        assert!(a.log.operations().await.unwrap().is_empty());
        writer.unlock_with_passphrase(custodian.passphrase.as_bytes()).unwrap();
    }
    let mint = a.author(create()).await.unwrap();
    // A synthetic PCM take crosses multiple custody request frames.
    let samples: Vec<u8> = (0..600_000u32).map(|i| i.wrapping_mul(139) as u8).collect();
    let body = samples.as_slice();
    let reference = a.media_from_cache(&first_cache).stage(body).await.unwrap();
    assert!(reference.sealed_bytes < body.len() as u64 + 8192);
    let node = Uuid::from_u128(421);
    let attributed = |delta| AttributedDelta {
        author: Author::user(),
        delta,
    };
    let edits = vec![
        attributed(CapturedDelta::ReplayAddNodeWithIdIfMissing {
            id: node.to_string(),
            url: "mere:take".into(),
            position: [0.0, 0.0],
        }),
        attributed(CapturedDelta::ReplaySetNodeFacetById {
            node_id: node.to_string(),
            facet: "music.take/v1".into(),
            value_json: serde_json::to_string(&reference).unwrap(),
        }),
    ];
    let head = a
        .author(GraphRecord {
            line,
            bases: vec![mint],
            event: GraphLineEvent::Edit { entries: edits },
        })
        .await
        .unwrap();
    assert!(b.view().await.is_err());
    assert!(b.media_from_cache(&cache).read(&reference).await.is_err());
    tokio::time::timeout(Duration::from_secs(30), async {
        while b.log.operations().await.unwrap().len() < 2 {
            tokio::time::sleep(Duration::from_millis(100)).await
        }
    })
    .await
    .expect("the locked vault can receive ciphertext");
    second_host
        .unlock_vault(castellan::custody::UnlockMethod::Passphrase(
            crate::resident_mere::fixture::VAULT_PASSPHRASE,
        ))
        .unwrap();
    let view = b.view().await.unwrap();
    let graph = &view.revisions[&head].state.graph;
    attachment::parked(&a, mint, head).await;
    let authored = a.view().await.unwrap();
    let original = &authored.revisions[&head].state.graph;
    assert_eq!(
        serde_json::to_value((original.to_snapshot_at(0), original.facets())).unwrap(),
        serde_json::to_value((graph.to_snapshot_at(0), graph.facets())).unwrap(),
        "replay must reproduce the complete graph and visit facts on both devices"
    );
    let value = graph
        .facets()
        .get(&node, &pandect::facet_store::FacetId::new("music.take/v1"))
        .unwrap();
    let received: MereBlobRef = serde_json::from_value(value.clone()).unwrap();
    assert!(
        !sibling
            .blobs()
            .has(transport::BlobHash::from_bytes(received.transport))
            .await
            .unwrap()
    );
    assert_eq!(
        b.media_from_cache(&cache).read(&received).await.unwrap(),
        body
    );
    assert!(cache.contains_for_test(&received).await);
    cache.evict(&received).await.unwrap();
    assert!(!cache.contains_for_test(&received).await);
    let remote_hash = transport::BlobHash::from_bytes(received.transport);
    tokio::time::timeout(Duration::from_secs(30), async {
        while sibling.blobs().has(remote_hash).await.unwrap() {
            tokio::time::sleep(Duration::from_millis(100)).await;
        }
    })
    .await
    .expect("the receiver's unleased transfer scratch is collected");

    assert_eq!(
        b.media_from_cache(&cache).read(&received).await.unwrap(),
        body
    );
    assert_eq!(
        a.media_from_cache(&first_cache)
            .read(&received)
            .await
            .unwrap(),
        body
    );
    let mut wrong = received.clone();
    wrong.content = [0; 32];
    assert!(b.media_from_cache(&cache).read(&wrong).await.is_err());
    drop(cache);
    let cache = DomainMediaCache::open(&cache_path, 0).await.unwrap();
    assert_eq!(
        b.media_from_cache(&cache).read(&received).await.unwrap(),
        body
    );
    // Both writers have seen the same head. Queue their edits before either
    // receiver can admit its sibling's new operation.
    let left_gate = a.authoring.lock().await;
    let right_gate = b.authoring.lock().await;
    let edit = |title: &str| GraphRecord {
        line,
        bases: vec![head],
        event: GraphLineEvent::Edit {
            entries: vec![attributed(CapturedDelta::ReplaySetNodeTitleById {
                node_id: node.to_string(),
                title: title.into(),
            })],
        },
    };
    let (left, right, ()) = tokio::join!(biased; a.author(edit("first take")), b.author(edit("second take")),
        async {drop((left_gate,right_gate));});
    let expected = std::collections::BTreeSet::from([left.unwrap(), right.unwrap()]);
    assert_eq!(expected.len(), 2);
    tokio::time::timeout(Duration::from_secs(30), async {
        loop {
            if a.view().await.unwrap().heads[&line] == expected
                && b.view().await.unwrap().heads[&line] == expected
            {
                break;
            }
            tokio::time::sleep(Duration::from_millis(100)).await;
        }
    })
    .await
    .expect("concurrent edits remain as both named heads on both devices");
    let starting = *expected.first().unwrap();
    let resolved = a
        .author(GraphRecord {
            line,
            bases: expected.into_iter().collect(),
            event: GraphLineEvent::Resolve {
                starting,
                entries: Vec::new(),
            },
        })
        .await
        .unwrap();
    tokio::time::timeout(Duration::from_secs(30), async {
        while b.view().await.unwrap().heads[&line] != std::collections::BTreeSet::from([resolved]) {
            tokio::time::sleep(Duration::from_millis(100)).await;
        }
    })
    .await
    .expect("both devices see the explicit branch resolution");

    // Reachability and a valid group key are not admission. Withdraw the
    // sibling while the *domain* lane is live, without unpairing its node.
    // Count that lane's own closure and refusal, not the personal graph's.
    let status = a.joined.lock().unwrap().as_ref().unwrap().status_handle();
    let previous = status.lock().unwrap().clone();
    let roster = a.transport.roster().await;
    let owner_root = personae::IdentityProvider::master_public_key(
        &personae::InMemoryProvider::from_seed([0xc2; 32]),
    )
    .to_bytes();
    a.transport
        .set_roster(incipit_session::personal_sync::SyncRoster::new([owner_root]))
        .await;
    assert!(
        status.lock().unwrap().closed_by_rejudge > previous.closed_by_rejudge,
        "the domain lane closed the removed sibling's live session"
    );
    tokio::time::timeout(Duration::from_secs(60), async {
        while status.lock().unwrap().refused_at_door == previous.refused_at_door {
            tokio::time::sleep(Duration::from_millis(100)).await;
        }
    })
    .await
    .expect("the removed sibling is refused before domain reconciliation");
    a.transport.set_roster(roster).await;
    a.close().await.unwrap();
    b.close().await.unwrap();
    // Reopen the same history through the public application door. The
    // durable causal file keeps the legacy journal out of both routes.
    first.serve(&record_a).await.unwrap();
    second.serve(&record_b).await.unwrap();
    let context = crate::resident_mere::fixture::context("woodshed");
    let mut left = catalog_a
        .update(|catalog| catalog.open("mere/music", &context))
        .await
        .unwrap();
    let mut right = catalog_b
        .update(|catalog| catalog.open("mere/music", &context))
        .await
        .unwrap();
    use chirograph::{IntentInvocation, IntentResult};
    use graphshell_endpoint::{
        IntentSink, PresentationSource, ProjectionCatalog, ProjectionSource,
    };
    use mere_overmap::wire::{self, domain_media};
    let snapshot = |door: &mut graphshell_host::endpoint_catalog::ResidentEndpointSession,
                    scope: &str| {
        let request = door
            .describe()
            .projections
            .into_iter()
            .find(|offer| offer.request.session.0 == scope)
            .unwrap()
            .request;
        door.snapshot(request).unwrap()
    };
    let call = |door: &mut graphshell_host::endpoint_catalog::ResidentEndpointSession,
                op: domain_media::MediaCall| {
        let media = snapshot(door, domain_media::MERE_MEDIA);
        let intent = IntentInvocation {
            session: media.session,
            target: sceno::InstanceId(0),
            observed_epoch: media.scene.epoch,
            observed_revision: media.scene.revision,
            intent: domain_media::MEDIA_INTENT.into(),
            payload: chirograph::wire::encode(&op).unwrap(),
        };
        assert_eq!(door.invoke(intent).unwrap(), IntentResult::Accepted);
    };
    let first_card_media =
        |door: &mut graphshell_host::endpoint_catalog::ResidentEndpointSession, scope: &str| {
            let frame = snapshot(door, scope);
            let hash = frame.presentation.offers.values().next().unwrap()[0].resource;
            let read = |door: &mut graphshell_host::endpoint_catalog::ResidentEndpointSession,
                        hash| {
                door.resource(chirograph::ResourceRequest {
                    session: frame.session.clone(),
                    resource: hash,
                })
                .unwrap()
                .bytes
            };
            let card: chirograph::PortableCardV1 =
                serde_json::from_slice(&read(door, hash)).unwrap();
            read(door, card.media[0])
        };
    let second_take = &body[..90_000];
    call(
        &mut left,
        domain_media::MediaCall::Begin {
            bytes: second_take.len() as u64,
            digest: *blake3::hash(second_take).as_bytes(),
        },
    );
    for (i, part) in second_take.chunks(45_000).enumerate() {
        call(
            &mut left,
            domain_media::MediaCall::Part {
                offset: (i * 45_000) as u64,
                bytes: part.to_vec(),
            },
        );
    }
    call(&mut left, domain_media::MediaCall::Finish);
    let staged: MereBlobRef =
        serde_json::from_slice(&first_card_media(&mut left, domain_media::MERE_MEDIA)).unwrap();
    let apply_edit = |door: &mut graphshell_host::endpoint_catalog::ResidentEndpointSession,
                      edit: CapturedDelta| {
        let graph = snapshot(door, wire::MERE_GRAPH);
        door.invoke(IntentInvocation {
            session: graph.session,
            target: sceno::InstanceId(0),
            observed_epoch: graph.scene.epoch,
            observed_revision: graph.scene.revision,
            intent: wire::APPLY_EDITS_INTENT.into(),
            payload: chirograph::wire::encode(&wire::ApplyEditsV1::checked(
                graph.scene.revision,
                vec![edit],
            ))
            .unwrap(),
        })
        .unwrap()
    };
    let previous_revision = snapshot(&mut right, wire::MERE_GRAPH).scene.revision;
    let edit = CapturedDelta::ReplaySetNodeFacetById {
        node_id: node.to_string(),
        facet: "music.take/v1".into(),
        value_json: serde_json::to_string(&staged).unwrap(),
    };
    assert_eq!(apply_edit(&mut left, edit), IntentResult::Accepted);
    tokio::time::timeout(Duration::from_secs(30), async {
        while snapshot(&mut right, wire::MERE_GRAPH).scene.revision.0 <= previous_revision.0 {
            tokio::time::sleep(Duration::from_millis(100)).await;
        }
    })
    .await
    .expect("a checked edit through the application door arrives on the sibling");
    let material: wire::SessionGraphV1 =
        serde_json::from_slice(&first_card_media(&mut right, wire::MERE_GRAPH)).unwrap();
    let graph = material.into_graph().unwrap();
    let facet = graph
        .facets()
        .get(&node, &pandect::facet_store::FacetId::new("music.take/v1"))
        .unwrap();
    let received: MereBlobRef = serde_json::from_value(facet.clone()).unwrap();
    assert_eq!(staged, received);
    call(
        &mut right,
        domain_media::MediaCall::Open {
            reference: received.clone(),
        },
    );
    let resource = chirograph::ResourceRequest {
        session: chirograph::ProjectionSession(domain_media::MERE_MEDIA.into()),
        resource: chirograph::ContentHash(received.content),
    };
    assert_eq!(right.resource(resource).unwrap().bytes, second_take);
    // Different installed limits exercise the same edit before signing and on receipt.
    let add_node = || CapturedDelta::ReplayAddNodeWithIdIfMissing {
        id: Uuid::from_u128(422).to_string(),
        url: "mere:second-node".into(),
        position: [1.0, 0.0],
    };
    let reason = "test grammar node limit: 1";
    let before = snapshot(&mut right, wire::MERE_GRAPH).scene.revision;
    assert_eq!(
        apply_edit(&mut right, add_node()),
        IntentResult::Rejected {
            reason: reason.into()
        }
    );
    assert_eq!(
        snapshot(&mut right, wire::MERE_GRAPH).scene.revision,
        before
    );
    assert_eq!(apply_edit(&mut left, add_node()), IntentResult::Accepted);
    tokio::time::timeout(Duration::from_secs(30), async {
        loop {
            let frame = snapshot(&mut right, wire::MERE_SESSIONS);
            for offers in frame.presentation.offers.values() {
                let response = right
                    .resource(chirograph::ResourceRequest {
                        session: frame.session.clone(),
                        resource: offers[0].resource,
                    })
                    .unwrap();
                let card: chirograph::PortableCardV1 =
                    serde_json::from_slice(&response.bytes).unwrap();
                if card.title == reason && card.badges.iter().any(|badge| badge == "Rejected edit")
                {
                    return;
                }
            }
            tokio::time::sleep(Duration::from_millis(100)).await;
        }
    })
    .await
    .expect("receiver exposes its own rejection of the signed edit");
    let after: wire::SessionGraphV1 =
        serde_json::from_slice(&first_card_media(&mut right, wire::MERE_GRAPH)).unwrap();
    let after = after.into_graph().unwrap();
    assert_eq!(
        serde_json::to_value((after.to_snapshot_at(0), after.facets())).unwrap(),
        serde_json::to_value((graph.to_snapshot_at(0), graph.facets())).unwrap()
    );
    attachment::check(&mut right, line);
    let saved = second.owner_saved_graph(&record_b, Some(line)).await.unwrap();
    assert_eq!(saved.selected, Some(line));
    assert!(saved.nodes.iter().any(|record| record.key == node.to_string()));
    second_host.lock_vault().unwrap();
    assert!(second.owner_saved_graph(&record_b, Some(line)).await.is_err());
    drop((left, right));
    first.close_domains().await.unwrap();
    second.close_domains().await.unwrap();
}

#[cfg(unix)]
#[path = "domain_fleet_tests.rs"]
mod fleet;
