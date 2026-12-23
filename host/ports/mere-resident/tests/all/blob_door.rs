use std::sync::Arc;
use std::time::Duration;

use mere_resident::resident_blob_door::BlobDoor;
use mere_resident::resident_blobs::ResidentBlobCustody;
use mere_resident::settings::ResidentContentSettings;
use mere_resident::door::app_broker::{AppEndpointCatalog, serve_app_broker};
use dramatis_resident::identity::IdentityAuthority;
use mere_resident::door::local_session::DoorIdentity;
use mere_resident::door::resident_identity::ResidentIdentity;
use djinn::door::app_admission::{AllowedAppRoutes, AppRouteGrants};
use ostiary::app_admission::AppId;
use ostiary::declaration::{AppDeclaration, NamePattern};
use graphshell_door::blob_door::{BLOB_CUSTODY_ROUTE, BlobDoorClient, BlobDoorError, MigrationState};
use dramatis::view::{
    CarryView, IdentitySurfaceSnapshot, VaultLockView, VaultProtectionView, VaultView,
};
use ostiary::route::ResidentEndpointRoute;
use graphshell_host::endpoint_catalog::ResidentEndpointCatalog;
use personae::{IdentityError, InMemoryProvider, RetainedKeys};

#[cfg(not(windows))]
pub(super) struct SocketPath(std::path::PathBuf);

#[cfg(windows)]
pub(super) struct SocketPath;

#[cfg(not(windows))]
impl Drop for SocketPath {
    fn drop(&mut self) {
        let _ = std::fs::remove_file(&self.0);
    }
}

pub(super) struct FixtureResident(InMemoryProvider);

impl DoorIdentity for FixtureResident {
    fn door_keys(&self) -> Result<Arc<RetainedKeys>, IdentityError> {
        self.0.door_keys()
    }
}

impl ResidentIdentity for FixtureResident {}

impl IdentityAuthority for FixtureResident {
    fn snapshot(&self) -> std::io::Result<IdentitySurfaceSnapshot> {
        Ok(IdentitySurfaceSnapshot {
            vault: VaultView {
                protection: VaultProtectionView::Ephemeral,
                lock: VaultLockView::Unlocked,
                profile_mismatch: None,
            },
            profiles: Vec::new(),
            carry: CarryView::default(),
        })
    }

    fn apply_intent(&self, _intent: &str, _payload: &[u8]) -> Result<(), String> {
        Err("the fixture resident takes no identity intents".into())
    }
}

pub(super) fn resident_host() -> Arc<FixtureResident> {
    Arc::new(FixtureResident(InMemoryProvider::from_seed([0xA1; 32])))
}

const SCOPE: [u8; 32] = [0x77; 32];

pub(super) fn socket() -> (String, Option<SocketPath>) {
    #[cfg(windows)]
    return (format!(r"\\.\pipe\blob-door-{}", uuid::Uuid::new_v4()), None);
    #[cfg(not(windows))]
    {
        let path = SocketPath(
            std::path::Path::new("/tmp").join(format!("blob-door-{}.sock", uuid::Uuid::new_v4())),
        );
        (path.0.display().to_string(), Some(path))
    }
}

async fn connect(endpoint: &str, app: &str) -> Result<BlobDoorClient, BlobDoorError> {
    let declaration = AppDeclaration {
        routes: vec![NamePattern::exact(BLOB_CUSTODY_ROUTE)],
        ..AppDeclaration::default()
    };
    let mut last = None;
    for _ in 0..100 {
        match BlobDoorClient::open_declared_at(endpoint, AppId::new(app), declaration.clone()).await
        {
            Ok(client) => return Ok(client),
            Err(BlobDoorError::Door(ostiary::app_client::AppClientError::Io(error))) => {
                last = Some(BlobDoorError::Door(ostiary::app_client::AppClientError::Io(error)));
            },
            Err(error) => return Err(error),
        }
        tokio::time::sleep(Duration::from_millis(20)).await;
    }
    Err(last.unwrap())
}

#[tokio::test(flavor = "multi_thread")]
async fn a_granted_application_holds_scoped_leases_over_the_door() {
    let temp = tempfile::tempdir().unwrap();
    let custody = ResidentBlobCustody::open(
        &temp.path().join("data"),
        &ResidentContentSettings {
            gc_interval_seconds: 60,
            ..ResidentContentSettings::default()
        },
    )
    .await
    .unwrap();
    let door = BlobDoor::new(custody.clone());
    let mut catalog = ResidentEndpointCatalog::new();
    let route = door.register(&mut catalog).unwrap();
    assert_eq!(route.id(), BLOB_CUSTODY_ROUTE);
    let grants = AppRouteGrants::new(AllowedAppRoutes::new([
        (AppId::new("blob-fixture"), route.clone()),
        (AppId::new("blob-intruder"), route),
    ]));
    let (endpoint, _socket) = socket();
    let serving = endpoint.clone();
    let server = tokio::spawn(async move {
        let _ = serve_app_broker(
            &serving,
            resident_host(),
            grants,
            60_000,
            None,
            AppEndpointCatalog::new(catalog),
        )
        .await;
    });

    let mut app = connect(&endpoint, "blob-fixture").await.unwrap();
    assert_eq!(app.bind_scope(SCOPE).await.unwrap(), 0);

    let legacy_root = temp.path().join("old.blobs");
    let legacy = transport::BlobStore::open(&legacy_root).await.unwrap();
    legacy.put_bytes_named(b"old evidence".to_vec(), b"old/a").await.unwrap();
    legacy.shutdown().await.unwrap();
    let source = legacy_root.display().to_string();
    assert_eq!(
        app.migrate_legacy(SCOPE, "legacy.fixture", &source).await.unwrap(),
        (MigrationState::Copied, 1)
    );
    assert_eq!(
        app.migrate_legacy(SCOPE, "legacy.fixture", &source).await.unwrap(),
        (MigrationState::AlreadyComplete, 1)
    );

    let bytes: Vec<u8> = (0..200_000u32).map(|n| (n % 253) as u8).collect();
    let hash = app.put(SCOPE, "fixture.evidence", b"one", &bytes).await.unwrap();
    assert_eq!(&hash, blake3::hash(&bytes).as_bytes());
    assert_eq!(app.read(hash).await.unwrap(), bytes);
    assert_eq!(app.lease_hash(SCOPE, "fixture.evidence", b"one").await.unwrap(), Some(hash));
    app.lease(SCOPE, "fixture.alias", b"two", hash).await.unwrap();
    assert!(app.release(SCOPE, "fixture.alias", b"two").await.unwrap());
    assert_eq!(
        app.lease_hash(SCOPE, "fixture.evidence", b"one").await.unwrap(),
        Some(hash),
        "releasing one lease leaves the other"
    );

    let peer = [5u8; 32];
    assert!(app.retain(SCOPE, hash).await.unwrap());
    assert!(app.allow_reader(SCOPE, peer).await.unwrap());
    assert!(app.allows(SCOPE, peer, hash).await.unwrap());
    assert!(custody.authorizer().allows(
        transport::BlobScope::new(SCOPE),
        &peer,
        transport::BlobHash::from_bytes(hash)
    ));
    let ledger = app.ledger().await.unwrap();
    assert_eq!(ledger.app, "blob-fixture");
    assert_eq!(ledger.scopes.len(), 1);
    assert_eq!(ledger.scopes[0].hashes.len(), 2, "the migrated blob and the new one");
    assert_eq!(ledger.scopes[0].readers.len(), 1);

    let mut intruder = connect(&endpoint, "blob-intruder").await.unwrap();
    let refused = intruder.bind_scope(SCOPE).await.unwrap_err();
    assert!(refused.to_string().contains("blob-fixture"), "{refused}");
    assert!(intruder.read(hash).await.is_err());

    assert!(connect(&endpoint, "blob-stranger").await.is_err());

    door.revoke("blob-fixture").await.unwrap();
    assert!(app.lease_hash(SCOPE, "fixture.evidence", b"one").await.is_err());
    assert!(!custody.authorizer().allows(
        transport::BlobScope::new(SCOPE),
        &peer,
        transport::BlobHash::from_bytes(hash)
    ));
    assert_eq!(
        custody.blobs().leased_hashes(transport::BlobScope::new(SCOPE)).await.unwrap().len(),
        2
    );
    assert!(connect(&endpoint, "blob-fixture").await.is_err());
    door.restore("blob-fixture");
    let mut again = connect(&endpoint, "blob-fixture").await.unwrap();
    assert_eq!(again.bind_scope(SCOPE).await.unwrap(), 2, "serving custody is rebuilt from the leases");

    server.abort();
}

#[tokio::test(flavor = "multi_thread")]
async fn an_application_without_the_store_serves_verified_streams_through_the_door() {
    use graphshell_door::blob_door::ChunkInterval;
    use graphshell_door::blob_door_source::DoorBlobSource;
    use transport::{BlobHash, BlobScope, IrohTransport, PeerID, Transport as _};

    let temp = tempfile::tempdir().unwrap();
    let custody = ResidentBlobCustody::open(
        &temp.path().join("data"),
        &ResidentContentSettings {
            gc_interval_seconds: 60,
            ..ResidentContentSettings::default()
        },
    )
    .await
    .unwrap();
    let door = BlobDoor::new(custody.clone());
    let mut catalog = ResidentEndpointCatalog::new();
    let route = door.register(&mut catalog).unwrap();
    let grants = AppRouteGrants::new(AllowedAppRoutes::new([
        (AppId::new("blob-fixture"), route.clone()),
        (AppId::new("blob-intruder"), route),
    ]));
    let (endpoint, _socket) = socket();
    let serving_endpoint = endpoint.clone();
    let server = tokio::spawn(async move {
        let _ = serve_app_broker(
            &serving_endpoint,
            resident_host(),
            grants,
            60_000,
            None,
            AppEndpointCatalog::new(catalog),
        )
        .await;
    });

    let scope = BlobScope::new(SCOPE);
    let mut app = connect(&endpoint, "blob-fixture").await.unwrap();
    app.bind_scope(SCOPE).await.unwrap();
    let source = DoorBlobSource::new(connect(&endpoint, "blob-fixture").await.unwrap());
    source.bind_scope(scope).await.unwrap();

    let mut direct = connect(&endpoint, "blob-fixture").await.unwrap();
    direct.bind_scope(SCOPE).await.unwrap();

    let bytes: Vec<u8> = (0..200_000u32).map(|n| (n % 251) as u8).collect();
    let hash = app.put(SCOPE, "fixture.evidence", b"served", &bytes).await.unwrap();
    let leased_only = app
        .put(SCOPE, "fixture.evidence", b"leased-only", b"leased but never retained")
        .await
        .unwrap();
    let small = app.put(SCOPE, "fixture.evidence", b"small", b"a small blob").await.unwrap();

    let provider = IrohTransport::builder_from_seed_ref(&[0xA5; 32])
        .loopback()
        .scoped_source(source.clone(), scope)
        .bind()
        .await
        .unwrap();
    let bob_blobs = transport::BlobStore::new();
    let bob = IrohTransport::builder_from_seed_ref(&[0xB5; 32])
        .loopback()
        .blobs(&bob_blobs)
        .bind()
        .await
        .unwrap();
    let mallory_blobs = transport::BlobStore::new();
    let mallory = IrohTransport::builder_from_seed_ref(&[0xC5; 32])
        .loopback()
        .blobs(&mallory_blobs)
        .bind()
        .await
        .unwrap();
    let provider_id: PeerID = provider.local_peer_id();
    let addr = provider.endpoint_addr().await.unwrap();
    bob.add_peer(addr.clone()).await.unwrap();
    mallory.add_peer(addr).await.unwrap();

    app.retain(SCOPE, hash).await.unwrap();
    app.retain(SCOPE, small).await.unwrap();
    app.allow_reader(SCOPE, bob.local_peer_id().to_bytes()).await.unwrap();

    bob_blobs
        .fetch_from(&bob, provider_id, BlobHash::from_bytes(hash))
        .await
        .expect("a reader fetches a retained blob served through the door");
    assert_eq!(
        bob_blobs.get_bytes(BlobHash::from_bytes(hash)).await.unwrap().to_vec(),
        bytes
    );

    let bob_id = bob.local_peer_id().to_bytes();
    let mut whole = direct
        .bao_open(SCOPE, bob_id, hash, vec![ChunkInterval { start: 0, end: None }])
        .await
        .unwrap();
    let mut partial = direct
        .bao_open(SCOPE, bob_id, hash, vec![ChunkInterval { start: 0, end: Some(1) }])
        .await
        .unwrap();
    assert!(partial.total_len() < whole.total_len(), "one chunk streams less than the blob");
    let mut got = 0u64;
    while let Some(piece) = direct.bao_next(&mut whole).await.unwrap() {
        got += piece.len() as u64;
    }
    assert_eq!(got, whole.total_len());
    assert!(direct.bao_close(&partial).await.unwrap());
    assert!(direct.bao_next(&mut partial).await.is_err());

    let refused = direct
        .bao_open(SCOPE, bob_id, leased_only, vec![ChunkInterval { start: 0, end: None }])
        .await
        .unwrap_err();
    assert!(refused.to_string().contains("not retained"), "{refused}");
    assert!(
        bob_blobs
            .fetch_from(&bob, provider_id, BlobHash::from_bytes(leased_only))
            .await
            .is_err()
    );
    assert!(!bob_blobs.has(BlobHash::from_bytes(leased_only)).await.unwrap());

    assert!(
        mallory_blobs
            .fetch_from(&mallory, provider_id, BlobHash::from_bytes(small))
            .await
            .is_err()
    );
    assert!(!mallory_blobs.has(BlobHash::from_bytes(small)).await.unwrap());

    let mut intruder = connect(&endpoint, "blob-intruder").await.unwrap();
    assert!(
        intruder
            .bao_open(SCOPE, bob_id, hash, vec![ChunkInterval { start: 0, end: None }])
            .await
            .is_err()
    );

    app.deny_reader(SCOPE, bob_id).await.unwrap();
    let after_deny = transport::BlobStore::new();
    assert!(after_deny.fetch_from(&bob, provider_id, BlobHash::from_bytes(small)).await.is_err());
    assert!(!after_deny.has(BlobHash::from_bytes(small)).await.unwrap());
    app.allow_reader(SCOPE, bob_id).await.unwrap();

    door.revoke("blob-fixture").await.unwrap();
    let after_revoke = transport::BlobStore::new();
    assert!(after_revoke.fetch_from(&bob, provider_id, BlobHash::from_bytes(small)).await.is_err());
    assert!(!after_revoke.has(BlobHash::from_bytes(small)).await.unwrap());
    assert!(
        custody.blobs().has(BlobHash::from_bytes(small)).await.unwrap(),
        "revocation leaves the custody data"
    );

    server.abort();
}

#[tokio::test(flavor = "multi_thread")]
async fn removing_a_grant_while_a_peer_is_mid_fetch_refuses_the_next_chunk() {
    use graphshell_door::blob_door::ChunkInterval;
    use mere_resident::applications::{GrantWatch, grant_for};
    use mere_resident::settings::OwnerSettings;
    use transport::BlobScope;

    let temp = tempfile::tempdir().unwrap();
    let custody = ResidentBlobCustody::open(
        &temp.path().join("data"),
        &ResidentContentSettings {
            gc_interval_seconds: 60,
            ..ResidentContentSettings::default()
        },
    )
    .await
    .unwrap();
    let door = BlobDoor::new(custody.clone());
    let mut catalog = ResidentEndpointCatalog::new();
    let route = door.register(&mut catalog).unwrap();
    let grants = AppRouteGrants::new(AllowedAppRoutes::none());
    grants.update(|routes| routes.serve(route));
    let declaration = AppDeclaration {
        routes: vec![NamePattern::exact(BLOB_CUSTODY_ROUTE)],
        ..AppDeclaration::default()
    };
    let app_id = AppId::new("blob-fixture");
    let grant = grant_for(&app_id, &declaration, None);
    let settings = temp.path().join("owner.json");
    OwnerSettings::update(&settings, |owner| {
        owner.applications = Some(vec![grant.clone()]);
        Ok::<_, mere_resident::settings::OwnerSettingsError>(())
    })
    .unwrap();
    mere_resident::applications::install(&grants, vec![grant.clone()]);
    let mut watch = GrantWatch::new(settings.clone(), grants.clone(), door.clone(), [app_id.clone()]);

    let serving_grants = grants.clone();
    let (endpoint, _socket) = socket();
    let serving = endpoint.clone();
    let server = tokio::spawn(async move {
        let _ = serve_app_broker(
            &serving,
            resident_host(),
            serving_grants,
            60_000,
            None,
            AppEndpointCatalog::new(catalog),
        )
        .await;
    });

    let scope = BlobScope::new(SCOPE);
    let mut app = connect(&endpoint, "blob-fixture").await.unwrap();
    app.bind_scope(SCOPE).await.unwrap();
    let mut serving_session = connect(&endpoint, "blob-fixture").await.unwrap();
    serving_session.bind_scope(SCOPE).await.unwrap();
    let bytes: Vec<u8> = (0..2_000_000u32).map(|n| (n % 251) as u8).collect();
    let hash = app.put(SCOPE, "fixture.evidence", b"big", &bytes).await.unwrap();
    app.retain(SCOPE, hash).await.unwrap();
    let peer = [0x0b; 32];
    app.allow_reader(SCOPE, peer).await.unwrap();

    assert!(watch.reconcile().await.unwrap().is_empty());

    let mut stream = serving_session
        .bao_open(SCOPE, peer, hash, vec![ChunkInterval { start: 0, end: None }])
        .await
        .unwrap();
    let first = serving_session.bao_next(&mut stream).await.unwrap().expect("a first piece");
    assert!(!first.is_empty());
    assert!((first.len() as u64) < stream.total_len(), "the stream is part-way through");

    OwnerSettings::update(&settings, |owner| {
        owner.applications = Some(Vec::new());
        Ok::<_, mere_resident::settings::OwnerSettingsError>(())
    })
    .unwrap();
    assert_eq!(watch.reconcile().await.unwrap(), vec![app_id.clone()]);

    assert!(
        serving_session.bao_next(&mut stream).await.is_err(),
        "the next chunk is refused once the grant is removed"
    );
    assert!(app.lease_hash(SCOPE, "fixture.evidence", b"big").await.is_err());
    assert!(
        !custody.authorizer().allows(scope, &peer, transport::BlobHash::from_bytes(hash)),
        "serving authority is withdrawn"
    );
    assert!(connect(&endpoint, "blob-fixture").await.is_err(), "the door refuses it afresh");
    assert!(custody
        .blobs()
        .leased_hashes(scope)
        .await
        .unwrap()
        .contains(&transport::BlobHash::from_bytes(hash)));
    assert_eq!(custody.blobs().get_bytes(transport::BlobHash::from_bytes(hash)).await.unwrap().len(), bytes.len());
    assert!(watch.reconcile().await.unwrap().is_empty());

    OwnerSettings::update(&settings, |owner| {
        owner.applications = Some(vec![grant.clone()]);
        Ok::<_, mere_resident::settings::OwnerSettingsError>(())
    })
    .unwrap();
    mere_resident::applications::install(&grants, vec![grant]);
    assert!(watch.reconcile().await.unwrap().is_empty());
    let mut again = connect(&endpoint, "blob-fixture").await.unwrap();
    assert_eq!(again.bind_scope(SCOPE).await.unwrap(), 1, "serving custody is rebuilt from the lease");

    server.abort();
}
