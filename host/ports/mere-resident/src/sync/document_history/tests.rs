use super::*;
use crate::door::app_broker::AppEndpointCatalog;
use crate::sync::paired_devices::{Device, pair, wait};
use chirograph::{ContentHash, IntentInvocation, IntentResult, ProjectionSession, ResourceRequest};
use djinn::door::app_admission::{AllowedAppRoutes, AppRouteGrants};
use eidetic::{MemoryBackend, PrivacyClass, custody::CustodyScope};
use graphshell_endpoint::{IntentSink, PresentationSource, ProjectionSource};
use graphshell_host::lifecycle::AdmittedEndpointContext;
use ostiary::{
    app_admission::{AppId, AppRouteId},
    declaration::{AppGrant, NamePattern},
};
use pandect::document::{
    Baseline, Binding, Capture, Part, Profile, Source,
    history::{Contents, Entry, Kept, Released},
    owner::{Admission, Owner, Request, Retained},
    profile::schema,
};
use personae::{IdentityProvider, InMemoryProvider};
use std::collections::{BTreeMap, BTreeSet};
use uuid::Uuid;

mod fleet;

struct Admit;
impl Admission for Admit {
    fn admit_once(&mut self, _: &Retained) -> Result<(), String> {
        Ok(())
    }
}

fn owner(db: &mut MemoryBackend, person: [u8; 32]) -> Owner<'_> {
    Owner {
        store: db,
        sealer: Arc::new(sporran::WalletEpochSealer::from_epoch(
            personae::PersonaId(Uuid::from_u128(17)),
            sporran::KeyEpochId(Uuid::from_u128(19)),
            &[7; 32],
        )),
        scope: CustodyScope::Persona(person),
        privacy: PrivacyClass::LocalOnly,
        quota: 1 << 28,
        authorize: &|_| Ok(()),
    }
}

/// A version with a saved base distinct from its draft and one body larger than a piece.
async fn version(person: [u8; 32], draft: &[u8]) -> (Kept, Contents, BTreeMap<history::Piece, Vec<u8>>) {
    let native = schema("text/markdown");
    let context = mere::checkpoint::Context::import_rdf(
        "",
        mere::checkpoint::Syntax::NQuads,
        mere::checkpoint::Scope {
            domain: "notes".into(),
            revision: "session/1".into(),
            selection: "urn:doc".into(),
            history: false,
            vocabularies: BTreeSet::new(),
        },
    )
    .unwrap();
    let large = Part {
        schema: schema("application/octet-stream"),
        bytes: (0..history::PIECE + 7).map(|i| (i % 253) as u8).collect(),
    };
    let capture = Capture {
        binding: Binding {
            domain: "notes".into(),
            document: Uuid::from_u128(3),
            generation: 1,
            format: "text/markdown".into(),
            showing: "urn:doc".into(),
            resource: "urn:doc".into(),
        },
        working: Source::single(native, draft.to_vec()),
        baseline: Baseline::Distinct(Source::single(native, b"saved base".to_vec())),
        context,
        owned_facets: BTreeMap::new(),
        evidence_profile: Profile::default().revision,
        evidence: BTreeMap::new(),
        assets: BTreeMap::from([("image".into(), large)]),
        dependencies: BTreeMap::new(),
    };
    let request = Request {
        id: Uuid::new_v4(),
        author: "person".into(),
        authority: "personal".into(),
        claimant: CustodyScope::Persona(person),
        parents: BTreeSet::new(),
        at_ms: 1,
        trigger: pandect::document::Trigger::Manual,
        label: String::new(),
    };
    let mut db = MemoryBackend::default();
    let id = request.id;
    owner(&mut db, person)
        .prepare(request, &capture, None, |_, _| true)
        .await
        .unwrap();
    let event = owner(&mut db, person).complete(id, &mut Admit).await.unwrap();
    let (parts, dependencies) = owner(&mut db, person).members(event.root).await.unwrap();
    let contents = Contents::describe(&parts, dependencies);
    let pieces = parts
        .values()
        .flat_map(|p| p.bytes.chunks(history::PIECE))
        .map(|b| (history::piece(b), b.to_vec()))
        .collect();
    let kept = Kept {
        event,
        signature: vec![1; 64],
    };
    (kept, contents, pieces)
}

fn release(kept: &Kept) -> Command {
    Command::Release(Released {
        request: kept.event.request.id,
        retained: kept.event.event().unwrap(),
        signature: vec![2; 64],
    })
}

async fn offer(lane: &PrivateHistory, version: &(Kept, Contents, BTreeMap<history::Piece, Vec<u8>>)) {
    for bytes in version.2.values() {
        lane.command(Command::Body(bytes.clone())).await.unwrap();
    }
    let keep = Command::Keep {
        kept: version.0.clone(),
        contents: version.1.clone(),
    };
    lane.command(keep.clone()).await.unwrap();
    lane.command(keep).await.unwrap();
}

async fn open(device: &Device, root: &Path) -> Arc<PrivateHistory> {
    PrivateHistory::open(
        root,
        &device.host,
        device.custody.clone(),
        &device.keys,
        device.blobs.clone(),
    )
    .await
    .unwrap()
}

async fn fetched(lane: &PrivateHistory, contents: &Contents) -> Result<BTreeMap<String, Part>, String> {
    let mut held = BTreeMap::new();
    for piece in contents.pieces() {
        held.insert(piece, lane.body(piece).await?);
    }
    contents.assemble(|piece| held.get(&piece).cloned())
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn kept_versions_and_releases_cross_paired_devices() {
    let temp = tempfile::tempdir().unwrap();
    let identity = InMemoryProvider::from_seed([0x70; 32]);
    let person = identity.master_public_key().to_bytes();
    let (left, right) = pair(&identity, temp.path()).await;
    let (a_root, b_root) = (temp.path().join("a-history"), temp.path().join("b-history"));
    let a = open(&left, &a_root).await;
    let b = open(&right, &b_root).await;

    let first = version(person, b"# one").await;
    let second = version(person, b"# two").await;
    let refused = a
        .command(Command::Keep {
            kept: first.0.clone(),
            contents: first.1.clone(),
        })
        .await;
    assert!(refused.is_err(), "bodies are staged before the version is recorded");
    assert!(a.read().await.unwrap().is_empty());
    offer(&a, &first).await;
    offer(&a, &second).await;
    assert_eq!(a.read().await.unwrap().len(), 2, "offering twice records once");
    wait("versions at the sibling", async || {
        b.read().await.is_ok_and(|list| list.len() == 2)
    })
    .await;
    assert!(b.read().await.unwrap().iter().all(|l| !l.held_here));

    // The record is known, but its bodies are not retrievable while the origin is gone.
    left.host.unpair_node(right.host.node_id()).await.unwrap();
    assert!(fetched(&b, &first.1).await.is_err());
    left.host.pair_node(right.host.node_id()).await.unwrap();
    let mut received = Err(String::new());
    for _ in 0..50 {
        received = fetched(&b, &first.1).await;
        if received.is_ok() {
            break;
        }
        tokio::time::sleep(Duration::from_millis(200)).await;
    }
    let parts = received.unwrap();
    let mut adopted = MemoryBackend::default();
    owner(&mut adopted, person)
        .adopt(&first.0.event, parts, Default::default(), &mut Admit)
        .await
        .unwrap();
    let opened = owner(&mut adopted, person).open(first.0.event.root).await.unwrap();
    assert!(matches!(opened.baseline, Baseline::Distinct(_)));

    // Both devices release the first version; the second still needs the shared bodies.
    let (left_release, right_release) =
        tokio::join!(a.command(release(&first.0)), b.command(release(&first.0)));
    left_release.unwrap();
    right_release.unwrap();
    let released = async |lane: &PrivateHistory| {
        lane.read().await.is_ok_and(|list| {
            list.iter().any(|l| matches!(l.entry, Entry::Released(_)))
                && list.iter().filter(|l| matches!(l.entry, Entry::Kept { .. })).count() == 2
        })
    };
    wait("release at the origin", async || released(&a).await).await;
    wait("release at the sibling", async || released(&b).await).await;
    let gone = first.1.pieces().difference(&second.1.pieces()).copied().next();
    assert!(b.body(gone.unwrap()).await.is_err(), "a released body is not served");
    assert!(fetched(&b, &second.1).await.is_ok());
    assert!(a.staged(gone.unwrap()).await.unwrap().is_none());

    // The sibling offers its own copy, so the version survives the origin.
    offer(&b, &second).await;
    let here = b.read().await.unwrap();
    assert_eq!(here.iter().filter(|l| l.held_here).count(), 2);

    let catalog = AppEndpointCatalog::default();
    let grants = AppRouteGrants::new(AllowedAppRoutes::none());
    let app = AppId::new("turnstone");
    let mut grant = AppGrant::new(app.clone());
    grant.routes.push(NamePattern::prefix("mere/"));
    grants.update(|allowed| allowed.grant_app(grant));
    b.register(&catalog, grants.clone()).await.unwrap();
    let context = AdmittedEndpointContext::new(ProjectionSession(history::SESSION.into()), person);
    let other = context.clone().with_application("other-app");
    let refused = catalog.update(|c| c.open(history::ROUTE, &other)).await;
    assert!(refused.is_err());
    let turnstone = context.with_application("turnstone");
    let mut door = catalog
        .update(|c| c.open(history::ROUTE, &turnstone))
        .await
        .unwrap();
    let request = crate::resident_status::request(history::SESSION);
    let snapshot = door.snapshot(request).unwrap();
    let piece = second.1.pieces().into_iter().next().unwrap();
    let resource = ResourceRequest {
        session: snapshot.session.clone(),
        resource: ContentHash::of(&second.2[&piece]),
    };
    assert!(door.resource(resource.clone()).unwrap().has_valid_address());
    let invoked = door
        .invoke(IntentInvocation {
            session: snapshot.session,
            target: sceno::InstanceId(0),
            observed_epoch: snapshot.scene.epoch,
            observed_revision: snapshot.scene.revision,
            intent: history::COMMAND.into(),
            payload: history::pack(&(history::COMMAND, release(&first.0))).unwrap(),
        })
        .unwrap();
    assert!(matches!(invoked, IntentResult::Accepted));
    let route = AppRouteId::new(history::ROUTE).unwrap();
    grants.update(|allowed| allowed.set_denied(app, route, true));
    assert!(door.resource(resource).is_err());
    drop(door);

    a.close().await.unwrap();
    b.close().await.unwrap();
    drop((a, b, catalog));
    left.stop().await;
    let alone = right.stop().await;
    let alone = alone.restart(&identity, &temp.path().join("b")).await;
    let b = open(&alone, &b_root).await;
    assert!(fetched(&b, &second.1).await.is_ok(), "opens with the origin offline");
    b.close().await.unwrap();
    drop(b);
    alone.stop().await;
}
