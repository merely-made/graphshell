use std::time::Duration;

use djinn::door::app_admission::{AllowedAppRoutes, AppRouteGrants};
use graphshell_door::log_door::{HeldLog, LogDoorClient, LogDoorError, LogOp, LogUse};
use graphshell_host::endpoint_catalog::ResidentEndpointCatalog;
use mere_resident::domain_registry::DomainRegistry;
use mere_resident::door::app_broker::{AppEndpointCatalog, serve_app_broker};
use mere_resident::reservoir_custody::ReservoirCustody;
use mere_resident::resident_mere::MereRoutes;
use mere_resident::resident_reservoir::ResidentReservoir;
use muniment::{Backend, StoreError, WriteOp};
use ostiary::app_admission::AppId;
use ostiary::declaration::{AppDeclaration, NamePattern};
use ostiary::route::ResidentEndpointRoute;
use p2panda_core::{Body, Hash, Header, Operation, SigningKey};
use p2panda_store::operations::OperationStore;
use pandect::{DomainId, ReservoirStore};
use personae::PersonaId;
use stickleback::MunimentStore;
use uuid::Uuid;

use super::blob_door::{SocketPath, resident_host, socket};

const ROUTE: &str = "mere/notes";

struct Served {
    root: tempfile::TempDir,
    routes: MereRoutes,
    endpoint: String,
    server: tokio::task::JoinHandle<()>,
    _socket: Option<SocketPath>,
}

fn persona() -> PersonaId {
    PersonaId::from_uuid(Uuid::from_u128(0x6b65_7074))
}

async fn released<T, E: std::fmt::Display>(open: impl AsyncFn() -> Result<T, E>) -> T {
    let mut last = String::new();
    for _ in 0..200 {
        match open().await {
            Ok(opened) => return opened,
            Err(error) => last = error.to_string(),
        }
        tokio::time::sleep(Duration::from_millis(50)).await;
    }
    panic!("the last owner never let go: {last}")
}

async fn serve(root: tempfile::TempDir) -> Served {
    let index = released(async || {
        ReservoirCustody::fixture(persona())
            .open_index(root.path())
            .await
    })
    .await;
    let mut store = ReservoirStore::open(index, persona()).await.unwrap();
    store
        .ensure(DomainId::new("notes").unwrap(), 1)
        .await
        .unwrap();
    drop(store);
    let reservoir = ResidentReservoir::open_fixture(root.path(), persona())
        .await
        .unwrap();
    let catalog = AppEndpointCatalog::new(ResidentEndpointCatalog::new());
    let route = ResidentEndpointRoute::new(ROUTE, Duration::from_millis(50)).unwrap();
    let index = ResidentEndpointRoute::new("reservoir", Duration::from_millis(50)).unwrap();
    let grants = AppRouteGrants::new(AllowedAppRoutes::new([
        (AppId::new("knot-editor"), route.clone()),
        (AppId::new("knot-editor"), index),
        (AppId::new("intruder"), route),
    ]));
    let routes = MereRoutes::new(
        root.path().into(),
        persona(),
        catalog.clone(),
        grants.clone(),
    )
    .with_registry(&DomainRegistry::mere_defaults(persona()))
    .unwrap();
    routes.load_access(&reservoir).await.unwrap();
    let meres = reservoir.meres().await.unwrap();
    routes.serve(&meres[0]).await.unwrap();
    catalog
        .update(|catalog| reservoir.register(catalog, Some(routes.clone())))
        .await
        .unwrap();
    let (endpoint, socket) = socket();
    let serving = endpoint.clone();
    let server = tokio::spawn(async move {
        let _ = serve_app_broker(&serving, resident_host(), grants, 60_000, None, catalog).await;
    });
    Served {
        root,
        routes,
        endpoint,
        server,
        _socket: socket,
    }
}

fn used(endpoint: &str, app: &str) -> LogUse {
    LogUse {
        endpoint: endpoint.into(),
        app: AppId::new(app),
        declaration: AppDeclaration {
            routes: vec![NamePattern::exact(ROUTE), NamePattern::exact("reservoir")],
            ..AppDeclaration::default()
        },
        domain: "notes".into(),
        persona: persona().as_uuid().to_string(),
    }
}

async fn connect(endpoint: &str, app: &str) -> Result<LogDoorClient, LogDoorError> {
    for _ in 0..100 {
        match LogDoorClient::open(&used(endpoint, app)).await {
            Err(LogDoorError::Door(ostiary::app_client::AppClientError::Io(_))) => {
                tokio::time::sleep(Duration::from_millis(20)).await;
            },
            other => return other,
        }
    }
    panic!("the door never opened");
}

async fn held(served: &Served) -> HeldLog {
    connect(&served.endpoint, "knot-editor")
        .await
        .unwrap()
        .close()
        .await
        .unwrap();
    let used = used(&served.endpoint, "knot-editor");
    tokio::task::spawn_blocking(move || HeldLog::open(used))
        .await
        .unwrap()
        .unwrap()
}

fn operation(key: &SigningKey, seq: u32, backlink: Option<Hash>, payload: &[u8]) -> Operation<()> {
    let header = Header::<()>::builder()
        .body(payload)
        .seq_num(seq)
        .backlink(backlink)
        .build(key, ());
    Operation {
        hash: header.hash(),
        header,
        body: Some(Body::from_bytes(payload)),
    }
}

async fn stored(log: &HeldLog, key: &SigningKey) -> usize {
    MunimentStore::<_, ()>::new(log.clone())
        .get_log_entries(&key.verifying_key(), &0u64, None, None)
        .await
        .unwrap()
        .map_or(0, |entries| entries.len())
}

#[tokio::test(flavor = "multi_thread")]
async fn a_signed_history_is_kept_across_restarts_and_cannot_be_rewritten() {
    let served = serve(tempfile::tempdir().unwrap()).await;
    let log = held(&served).await;
    let key = SigningKey::generate();
    let store = MunimentStore::<_, ()>::new(log.clone());
    let long: Vec<u8> = (0..700_000u32).map(|n| (n % 251) as u8).collect();
    let first = operation(&key, 0, None, &long);
    let second = operation(&key, 1, Some(first.hash), b"two");
    for entry in [&first, &second] {
        assert!(
            store
                .insert_operation_tx(&entry.hash, entry, &0u64)
                .await
                .unwrap()
        );
    }
    log.put("knot-sync/checkpoint/x", b"sealed").await.unwrap();

    let entry = log.list("log/").await.unwrap().into_iter().next().unwrap();
    let removed = log.delete(&entry).await.unwrap_err().to_string();
    assert!(removed.contains("cannot be removed"), "{removed}");
    let forged = log.put(&entry, b"not an operation").await;
    assert!(matches!(forged, Err(StoreError::Backend(_))));

    drop((store, log));
    let Served {
        root,
        routes,
        server,
        ..
    } = served;
    server.abort();
    let _ = server.await;
    routes.close_domains().await.unwrap();
    drop(routes);

    let served = serve(root).await;
    let log = held(&served).await;
    assert_eq!(stored(&log, &key).await, 2);
    let back = MunimentStore::<_, ()>::new(log.clone())
        .get_operation(&first.hash)
        .await
        .unwrap()
        .unwrap();
    assert_eq!(back, first);
    assert_eq!(
        log.get("knot-sync/checkpoint/x").await.unwrap(),
        Some(b"sealed".to_vec())
    );
    assert_eq!(log.get("absent").await.unwrap(), None);
}

#[tokio::test(flavor = "multi_thread")]
async fn two_connections_take_turns_and_hear_each_other() {
    let served = serve(tempfile::tempdir().unwrap()).await;
    let one = held(&served).await;
    let two = held(&served).await;
    let mut heard = two.changes();
    heard.mark_unchanged();

    let turn = one.enter().await.unwrap();
    let waiting = {
        let two = two.clone();
        tokio::spawn(async move { two.put("b", b"2").await })
    };
    tokio::time::sleep(Duration::from_millis(300)).await;
    assert!(!waiting.is_finished());
    one.apply(&[WriteOp::Put {
        key: "a".into(),
        value: b"1".to_vec(),
    }])
    .await
    .unwrap();
    drop(turn);
    waiting.await.unwrap().unwrap();
    assert_eq!(one.get("b").await.unwrap(), Some(b"2".to_vec()));
    assert_eq!(two.get("a").await.unwrap(), Some(b"1".to_vec()));
    tokio::time::timeout(Duration::from_secs(5), heard.changed())
        .await
        .unwrap()
        .unwrap();

    let mut lost = connect(&served.endpoint, "knot-editor").await.unwrap();
    lost.done(LogOp::Enter).await.unwrap();
    drop(lost);
    tokio::time::timeout(Duration::from_secs(10), one.put("c", b"3"))
        .await
        .unwrap()
        .unwrap();
}

#[tokio::test(flavor = "multi_thread")]
async fn another_personas_history_is_refused() {
    let served = serve(tempfile::tempdir().unwrap()).await;
    drop(held(&served).await);
    let mut used = used(&served.endpoint, "knot-editor");
    used.persona = Uuid::from_u128(9).to_string();
    let refused = tokio::task::spawn_blocking(move || HeldLog::open(used).err())
        .await
        .unwrap();
    assert!(refused.unwrap().contains("another persona"));
}

#[tokio::test(flavor = "multi_thread")]
async fn only_the_owning_application_opens_it_and_only_in_turn() {
    let served = serve(tempfile::tempdir().unwrap()).await;
    let mut owner = connect(&served.endpoint, "knot-editor").await.unwrap();
    assert!(connect(&served.endpoint, "intruder").await.is_err());
    let early = owner
        .apply(&[WriteOp::Delete { key: "a".into() }])
        .await
        .unwrap_err()
        .to_string();
    assert!(early.contains("turn"), "{early}");
}
