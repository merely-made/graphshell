// Copyright 2026 Mark Alan Boykin
// SPDX-License-Identifier: MPL-2.0

use super::*;
use crate::door::app_broker::AppEndpointCatalog;
use chirograph::{IntentInvocation, IntentResult, ProjectionSession, ResourceRequest};
use djinn::door::app_admission::{AllowedAppRoutes, AppRouteGrants};
use graphshell_endpoint::{IntentSink, PresentationSource, ProjectionSource};
use graphshell_host::lifecycle::AdmittedEndpointContext;
use incipit_session::personal_sync::{SyncRoster, SyncSelection};
use ostiary::{
    app_admission::{AppId, AppRouteId},
    declaration::{AppGrant, NamePattern},
};
use pandect::document::{Source, profile::schema, review::paired::DraftEdit};
use personae::{IdentityProvider, InMemoryProvider, PersonaId};
use std::time::Duration;

mod fleet;

const GRAPH: [u8; 32] = [0x59; 32];

async fn wait(stage: &str, mut ready: impl AsyncFnMut() -> bool) {
    tokio::time::timeout(Duration::from_secs(35), async {
        while !ready().await {
            tokio::time::sleep(Duration::from_millis(100)).await;
        }
    })
    .await
    .unwrap_or_else(|_| panic!("paired review did not converge: {stage}"));
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn paired_review_crosses_listed_devices_and_reopens_without_the_origin() {
    let temp = tempfile::tempdir().unwrap();
    let first = temp.path().join("origin.redb");
    let second = temp.path().join("sibling.redb");
    let identity = InMemoryProvider::from_seed([0x60; 32]);
    let principal = identity.master_public_key().to_bytes();
    let config = |store: &Path, tickets| super::super::personal_sync_host::PersonalSyncHostConfig {
        graph: GRAPH,
        store_path: store.into(),
        roster: SyncRoster::new([principal]),
        selection: SyncSelection::default(),
        peer_tickets: tickets,
        peer_hints: Vec::new(),
        paired_nodes: Vec::new(),
        relay_urls: Vec::new(),
        bind: transport::BindIps::LOOPBACK,
        mdns: None,
    };
    use super::super::listed_device::{ListedDevice, tests::custody_for};
    let (left_custody, left_wallet) = custody_for(&first.with_extension("custody"), &identity);
    let (right_custody, right_wallet) = custody_for(&second.with_extension("custody"), &identity);
    let left_device = ListedDevice::open(left_custody.clone(), left_wallet.clone(), GRAPH).unwrap();
    let right_device =
        ListedDevice::open(right_custody.clone(), right_wallet.clone(), GRAPH).unwrap();
    // As in device enrollment, both signed device documents stand under
    // one later persona document listing both devices. Independently
    // created single-device persona documents would be competing lists.
    use insigne::document::persona::PersonaDocument;
    let left_document =
        PersonaDocument::parse_signed(&left_device.documents().unwrap().persona).unwrap();
    let right_document =
        PersonaDocument::parse_signed(&right_device.documents().unwrap().persona).unwrap();
    let created = djinn_custodian::wallet::documents::system_clock(Some(
        left_document.created().max(right_document.created()),
    ))
    .unwrap();
    let mut listing = left_document.into_document();
    for (tag, key) in right_document.document().devices() {
        listing = listing.with_device(tag, *key).unwrap();
    }
    let merged = listing
        .sign(&created, |bytes| {
            Ok::<_, std::convert::Infallible>(identity.master_keypair().sign(bytes).to_bytes())
        })
        .unwrap();
    let merged = serde_json::Value::Object(merged).to_string();
    left_custody
        .take_persona_document(&left_wallet, &merged)
        .unwrap();
    right_custody
        .take_persona_document(&right_wallet, &merged)
        .unwrap();
    let left = Arc::new(
        PersonalSyncHost::open_listed(left_custody.as_ref(), &left_device, config(&first, vec![]))
            .await
            .unwrap(),
    );
    let right = Arc::new(
        PersonalSyncHost::open_listed(
            right_custody.as_ref(),
            &right_device,
            config(&second, vec![left.ticket().await.unwrap()]),
        )
        .await
        .unwrap(),
    );
    assert_ne!(left.node_id(), right.node_id());
    left.pair_node(right.node_id()).await.unwrap();
    right.pair_node(left.node_id()).await.unwrap();
    left.enable_encryption().await.unwrap();
    wait("device key agreement", async || {
        left.key_paired_devices().await.unwrap();
        right.key_paired_devices().await.unwrap();
        left.is_keyed().await && right.is_keyed().await
    })
    .await;

    let persona = PersonaId::for_master(&principal);
    let left_keys = ReservoirCustody::new(left_custody.clone(), left_wallet, persona);
    let right_keys = ReservoirCustody::new(right_custody.clone(), right_wallet, persona);
    let a_path = temp.path().join("owner-store");
    let b_path = temp.path().join("reader-store");
    let a = PrivateReview::open(&a_path, &left, left_custody.clone(), &left_keys)
        .await
        .unwrap();
    let b = PrivateReview::open(&b_path, &right, right_custody.clone(), &right_keys)
        .await
        .unwrap();
    let petitioner = InMemoryProvider::from_seed([0x61; 32]);
    let grant = paired::GrantOffer {
        id: uuid::Uuid::new_v4(),
        audience: GRAPH,
        owner: a.local,
        petitioner: petitioner.master_public_key().to_bytes(),
        document: uuid::Uuid::new_v4(),
        revision: "fixture-draft-base".into(),
    };
    let proposal = grant
        .petition(
            &petitioner,
            [0x62; 32],
            Source::single(schema("text/markdown"), b"after review".to_vec()),
            None,
        )
        .unwrap();
    assert_eq!(
        proposal.draft_edit().unwrap(),
        DraftEdit {
            owner: a.local,
            source: Source::single(schema("text/markdown"), b"after review".to_vec()),
            facets: None,
        }
    );
    let digest = proposal.digest().unwrap();
    a.command(Command::Hold(Box::new(proposal))).await.unwrap();
    wait("proposal at sibling", async || {
        b.read().await.is_ok_and(|list| list.reviews.len() == 1)
    })
    .await;

    let app = AppId::new("turnstone");
    let route = AppRouteId::new(paired::ROUTE).unwrap();
    let catalog = AppEndpointCatalog::default();
    let grants = AppRouteGrants::new(AllowedAppRoutes::none());
    let mut app_grant = AppGrant::new(app.clone());
    app_grant.routes.push(NamePattern::prefix("mere/"));
    grants.update(|allowed| allowed.grant_app(app_grant));
    b.register(&catalog, grants.clone()).await.unwrap();
    assert!(grants.current().permits(&app, &route).is_ok());
    let context =
        AdmittedEndpointContext::new(ProjectionSession(paired::SESSION.into()), b.local.principal);
    let other = context.clone().with_application("other-app");
    assert!(
        catalog
            .update(|catalog| catalog.open(paired::ROUTE, &other))
            .await
            .is_err()
    );
    let turnstone = context.with_application("turnstone");
    let mut endpoint = catalog
        .update(|catalog| catalog.open(paired::ROUTE, &turnstone))
        .await
        .unwrap();
    let request = crate::resident_status::request(paired::SESSION);
    let snapshot = endpoint.snapshot(request).unwrap();
    let offer = snapshot
        .presentation
        .offers
        .values()
        .flatten()
        .next()
        .unwrap();
    let resource = ResourceRequest {
        session: snapshot.session.clone(),
        resource: offer.resource,
    };
    assert!(
        endpoint
            .resource(resource.clone())
            .unwrap()
            .has_valid_address()
    );
    let vote = Command::Decide {
        proposal: digest,
        heads: Default::default(),
        accept: true,
    };
    let response = endpoint
        .invoke(IntentInvocation {
            session: snapshot.session,
            target: sceno::InstanceId(0),
            observed_epoch: snapshot.scene.epoch,
            observed_revision: snapshot.scene.revision,
            intent: paired::COMMAND.into(),
            payload: paired::pack(&(paired::COMMAND, vote)).unwrap(),
        })
        .unwrap();
    assert!(matches!(response, IntentResult::Accepted));
    grants.update(|allowed| allowed.set_denied(app, route, true));
    assert!(endpoint.resource(resource).is_err());
    drop(endpoint);
    wait("decision at owner", async || {
        a.read().await.is_ok_and(|list| {
            list.reviews
                .first()
                .is_some_and(|review| review.outcome() == Outcome::Accepted)
        })
    })
    .await;
    let review = &a.read().await.unwrap().reviews[0];
    let (decision, _) = paired::selected_decision(review, a.local).unwrap();
    let receipt = pandect::document::review::Applied {
        proposal: digest,
        decision: decision.into(),
        operation: eidetic::Hash::of(b"actual owner receipt fixture"),
    };
    assert!(
        b.command(Command::Acknowledge(receipt.clone()))
            .await
            .is_err()
    );
    a.command(Command::Acknowledge(receipt.clone()))
        .await
        .unwrap();
    wait("owner receipt at sibling", async || {
        b.read().await.is_ok_and(|list| {
            list.reviews
                .first()
                .is_some_and(|review| review.receipts().any(|r| r == &receipt))
        })
    })
    .await;

    a.close().await.unwrap();
    b.close().await.unwrap();
    drop(a);
    drop(b);
    Arc::try_unwrap(left).ok().unwrap().close().await.unwrap();
    Arc::try_unwrap(right).ok().unwrap().close().await.unwrap();
    let restarted = Arc::new(
        PersonalSyncHost::open_listed(
            right_custody.as_ref(),
            &right_device,
            config(&second, vec![]),
        )
        .await
        .unwrap(),
    );
    let reopened = PrivateReview::open(&b_path, &restarted, right_custody, &right_keys)
        .await
        .unwrap();
    assert_eq!(
        reopened.read().await.unwrap().reviews[0].receipts().next(),
        Some(&receipt)
    );
    reopened.close().await.unwrap();
    drop(reopened);
    Arc::try_unwrap(restarted)
        .ok()
        .unwrap()
        .close()
        .await
        .unwrap();
}
