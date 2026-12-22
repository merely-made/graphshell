use super::*;
use crate::sync::paired_devices::{GRAPH, pair, wait};
use crate::door::app_broker::AppEndpointCatalog;
use chirograph::{IntentInvocation, IntentResult, ProjectionSession, ResourceRequest};
use djinn::door::app_admission::{AllowedAppRoutes, AppRouteGrants};
use graphshell_endpoint::{IntentSink, PresentationSource, ProjectionSource};
use graphshell_host::lifecycle::AdmittedEndpointContext;
use ostiary::{
    app_admission::{AppId, AppRouteId},
    declaration::{AppGrant, NamePattern},
};
use pandect::document::{Source, profile::schema, review::paired::DraftEdit};
use personae::{IdentityProvider, InMemoryProvider};

mod fleet;

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn paired_review_crosses_listed_devices_and_reopens_without_the_origin() {
    let temp = tempfile::tempdir().unwrap();
    let identity = InMemoryProvider::from_seed([0x60; 32]);
    let (left, right) = pair(&identity, temp.path()).await;
    let a_path = temp.path().join("owner-store");
    let b_path = temp.path().join("reader-store");
    let a = PrivateReview::open(&a_path, &left.host, left.custody.clone(), &left.keys)
        .await
        .unwrap();
    let b = PrivateReview::open(&b_path, &right.host, right.custody.clone(), &right.keys)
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
    left.stop().await;
    let restarted = right.stop().await;
    let restarted = restarted.restart(&identity, &temp.path().join("b")).await;
    let reopened = PrivateReview::open(
        &b_path,
        &restarted.host,
        restarted.custody.clone(),
        &restarted.keys,
    )
    .await
    .unwrap();
    assert_eq!(
        reopened.read().await.unwrap().reviews[0].receipts().next(),
        Some(&receipt)
    );
    reopened.close().await.unwrap();
    drop(reopened);
    restarted.stop().await;
}
