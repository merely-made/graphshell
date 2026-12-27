use std::sync::Arc;
use std::time::Duration;

use castellan::authority::PersonaeHost;
use castellan::custody::{IdentityStorage, IdentityVault, InMemoryStorage, Profile};
use mere_resident::door::app_broker::{AppEndpointCatalog, serve_app_broker};
use mere_resident::resident_status::{ConnectionLedger, ResidentStatusSource};
use dramatis_resident::keeper::Keeper;
use djinn::door::app_admission::{AllowedAppRoutes, AppRouteGrants};
use ostiary::app_admission::{AppId, AppRouteId};
use ostiary::app_client::AppConnection;
use ostiary::frame::{read_cbor_message_async, write_cbor_message_async};
use ostiary::local_endpoint::LocalStream;
use ostiary::wire::{AppHostMessage, AppMessage};
use castellan_client::custody::{CUSTODY_ROUTE, CustodyAnswer, CustodyCall, CustodyRefusal, KeySource};
use castellan_client::custody_client::{CustodyClient, CustodyClientError};
use dramatis::view::{VaultLockView, VaultProtectionView};
use ostiary::declaration::{
    AppDeclaration, CustodyOperation, CustodyUse, NamePattern, SaltPattern, SaltUse,
};
use personae::{Ed25519Keypair, IdentityProvider, ProfileId};
use serde::de::IgnoredAny;
use uuid::Uuid;

use crate::vault_lock_doors::{lockable, status_fixture};

const STILL: Duration = Duration::from_millis(300);

fn endpoint_name() -> String {
    #[cfg(windows)]
    return format!(r"\\.\pipe\djinn-custody-receipt-{}", Uuid::new_v4());
    #[cfg(not(windows))]
    return std::env::temp_dir()
        .join(format!("djinn-custody-receipt-{}.sock", Uuid::new_v4()))
        .display()
        .to_string();
}

fn resident_host() -> Arc<PersonaeHost<InMemoryStorage>> {
    let profile = Profile::new(
        ProfileId("default".into()),
        "Default",
        Ed25519Keypair::from_seed([0x5c; 32]),
    );
    let storage = InMemoryStorage::new();
    storage.save_profile(&profile).unwrap();
    Arc::new(PersonaeHost::new(
        IdentityVault::with_profile(storage, profile),
        None,
        VaultProtectionView::Ephemeral,
    ))
}

fn app_declaration() -> AppDeclaration {
    use CustodyOperation as Op;
    AppDeclaration {
        routes: vec![NamePattern::exact("custody")],
        custody: CustodyUse {
            operations: [Op::Status, Op::WatchLock, Op::Roster, Op::Release, Op::Attest, Op::Sign].into(),
            secrets: vec![
                SaltUse::persona(SaltPattern::Exact("fixture.seal".into())),
                SaltUse::wallet(SaltPattern::Prefix("mere.castellan.reticulum.station/v1".into())),
            ],
            acts: vec![SaltUse::persona(SaltPattern::Prefix("graphshell/endpoint-session/".into()))],
            ..CustodyUse::default()
        },
        ..AppDeclaration::default()
    }
}

fn vault_declaration() -> AppDeclaration {
    AppDeclaration {
        routes: vec![NamePattern::exact("custody")],
        custody: CustodyUse {
            operations: [CustodyOperation::Status, CustodyOperation::VaultCommand].into(),
            ..CustodyUse::default()
        },
        ..AppDeclaration::default()
    }
}

async fn open(endpoint: &str, app: &str) -> Result<CustodyClient, CustodyClientError> {
    let declaration = match app {
        "personae-vault" => vault_declaration(),
        _ => app_declaration(),
    };
    CustodyClient::open_declared_at(endpoint, AppId::new(app), declaration).await
}

fn serve(keeper: Keeper, catalog: AppEndpointCatalog) -> String {
    let grants = AppRouteGrants::new(AllowedAppRoutes::none());
    mere_resident::custody::grant(&grants).unwrap();
    mere_resident::applications::install(
        &grants,
        vec![
            mere_resident::applications::grant_for(&AppId::new("fixture-app"), &app_declaration(), None),
            mere_resident::applications::grant_for(&AppId::new("personae-vault"), &vault_declaration(), None),
        ],
    );
    let endpoint = endpoint_name();
    let served = endpoint.clone();
    tokio::spawn(async move {
        let _ = serve_app_broker(&served, Arc::new(keeper), grants, 60_000, None, catalog).await;
    });
    endpoint
}

async fn admitted(endpoint: &str) -> CustodyClient {
    for _ in 0..100 {
        if let Ok(opened) = open(endpoint, "fixture-app").await {
            return opened;
        }
        tokio::time::sleep(Duration::from_millis(20)).await;
    }
    panic!("a declared, granted app is admitted to custody");
}

#[tokio::test(flavor = "multi_thread")]
async fn an_app_reads_and_releases_through_djinn_and_nothing_else_leaves() {
    let host = resident_host();
    let endpoint = serve(Keeper::new(host.clone()), AppEndpointCatalog::default());
    let mut client = admitted(&endpoint).await;

    let status = client.status().await.unwrap();
    assert_eq!(status.lock, VaultLockView::Unlocked);
    assert_eq!(status.profile, Some(ProfileId("default".into())));
    assert_eq!(
        status.persona_public_key,
        Some(host.master_public_key().to_bytes())
    );
    assert_eq!(
        status.wallet_public_key, None,
        "this resident holds no wallet"
    );

    let roster = client.roster().await.unwrap();
    assert_eq!(roster.chosen, ProfileId("default".into()));
    assert_eq!(roster.entries.len(), 1);

    let mut released = client
        .release(KeySource::Persona, vec![b"fixture.seal".to_vec()])
        .await
        .unwrap();
    assert_eq!(
        *released.take(b"fixture.seal").unwrap(),
        *host.derive_secret(b"fixture.seal").unwrap()
    );
    assert_eq!(released.master, host.master_public_key());

    for salt in [b"knot".to_vec(), Vec::new()] {
        assert!(matches!(
            client.release(KeySource::Persona, vec![salt]).await,
            Err(CustodyClientError::Refused(CustodyRefusal::Undeclared { .. }))
        ));
    }
    assert!(matches!(
        client.attest(KeySource::Persona, b"knot".to_vec()).await,
        Err(CustodyClientError::Refused(CustodyRefusal::Undeclared { .. }))
    ));
    let station = personae::reticulum::station_salts(b"device")[0].clone();
    assert!(matches!(
        client.release(KeySource::Wallet, vec![station]).await,
        Err(CustodyClientError::Refused(CustodyRefusal::NoWallet))
    ));

    let session = graphshell_door::profile::session_salt("receipt");
    let (public_key, signature) = client
        .sign(
            KeySource::Persona,
            session.clone(),
            b"signed in djinn".to_vec(),
        )
        .await
        .unwrap();
    assert_eq!(
        public_key,
        host.derive_keypair(&session)
            .unwrap()
            .public_key()
            .to_bytes()
    );
    assert_eq!(signature.len(), 64);

    let command = CustodyCall::VaultCommand {
        profile: ProfileId("default".into()),
        command: "new-profile".into(),
        args: vec!["cli-persona".into()],
    };
    assert!(matches!(
        client.call(command.clone()).await,
        Err(CustodyClientError::Refused(CustodyRefusal::Undeclared { .. }))
    ));
    let mut cli = open(&endpoint, "personae-vault").await.unwrap();
    assert!(matches!(cli.call(command).await.unwrap(),
        CustodyAnswer::VaultOutput { text } if text.contains("created profile")));
    assert!(host.has_profile(&ProfileId("cli-persona".into())).unwrap());
    assert_eq!(
        host.current_profile_id(),
        ProfileId("default".into()),
        "creation must not switch persona"
    );
    assert!(
        cli.call(CustodyCall::VaultCommand {
            profile: ProfileId("default".into()),
            command: "new-profile".into(),
            args: vec!["../escape".into()],
        })
        .await
        .is_err()
    );
    assert!(matches!(cli.call(CustodyCall::VaultCommand {
        profile: ProfileId("default".into()), command: "enroll-host".into(),
        args: vec!["user@unused.invalid".into()],
    }).await.unwrap(), CustodyAnswer::VaultEnrollment { target, script, .. }
        if target == "user@unused.invalid" && script.contains("cert-authority")
            && !script.contains("PRIVATE KEY")));
    assert_eq!(cli.status().await.unwrap().lock, VaultLockView::Unlocked);

    let unknown = open(&endpoint, "someone-elses-app").await;
    assert!(matches!(&unknown, Err(error) if error.is_pending()));
}

#[tokio::test(flavor = "multi_thread")]
async fn a_lock_watch_ends_with_an_app_that_leaves_and_answers_one_that_stays() {
    let dir = tempfile::tempdir().unwrap();
    let host = lockable(dir.path());
    let status = ResidentStatusSource::new(status_fixture());
    let catalog = AppEndpointCatalog::default();
    catalog.set_connection_ledger(ConnectionLedger::new(status.clone()));
    let endpoint = serve(Keeper::new(host.clone()), catalog);

    let mut leaving = admitted(&endpoint).await;
    let mut staying = admitted(&endpoint).await;
    assert!(
        tokio::time::timeout(STILL, leaving.watch_lock(VaultLockView::Unlocked))
            .await
            .is_err(),
        "an unlocked vault gives the watch nothing to answer"
    );
    let watch = tokio::spawn(async move { staying.watch_lock(VaultLockView::Unlocked).await });
    assert_eq!(status.read().connections.len(), 2);

    drop(leaving);
    tokio::time::timeout(Duration::from_secs(30), async {
        while status.read().connections.len() > 1 {
            tokio::time::sleep(Duration::from_millis(20)).await;
        }
    })
    .await
    .expect("the session of an app that left ends while the vault stays unlocked");
    tokio::time::sleep(STILL).await;
    assert_eq!(status.read().connections.len(), 1, "the app that stayed keeps its session");
    assert!(!watch.is_finished(), "the app that stayed keeps its watch");

    host.lock_vault().unwrap();
    assert_eq!(watch.await.unwrap().unwrap(), VaultLockView::Locked);
}

#[tokio::test(flavor = "multi_thread")]
async fn a_call_sent_during_a_lock_watch_is_answered_after_it() {
    let dir = tempfile::tempdir().unwrap();
    let host = lockable(dir.path());
    let endpoint = serve(Keeper::new(host.clone()), AppEndpointCatalog::default());
    drop(admitted(&endpoint).await);

    let mut app = AppConnection::open_declared_route_at(
        &endpoint,
        AppId::new("fixture-app"),
        AppRouteId::new(CUSTODY_ROUTE).unwrap(),
        app_declaration(),
    )
    .await
    .unwrap()
    .into_stream();
    let seen = VaultLockView::Unlocked;
    for (id, call) in [(1, CustodyCall::WatchLock { seen }), (2, CustodyCall::Status)] {
        write_cbor_message_async(&mut app, &AppMessage::<(), _>::Call { id, call }).await.unwrap();
    }
    assert!(
        tokio::time::timeout(STILL, answer(&mut app)).await.is_err(),
        "the watch keeps its place ahead of the later call"
    );

    host.lock_vault().unwrap();
    assert!(matches!(answer(&mut app).await, (1, Ok(CustodyAnswer::Lock(VaultLockView::Locked)))));
    assert!(matches!(answer(&mut app).await,
        (2, Ok(CustodyAnswer::Status(status))) if status.lock == VaultLockView::Locked));
}

async fn answer(app: &mut Box<dyn LocalStream>) -> (u64, Result<CustodyAnswer, CustodyRefusal>) {
    type Message = AppHostMessage<IgnoredAny, IgnoredAny, Result<CustodyAnswer, CustodyRefusal>>;
    match read_cbor_message_async::<_, Message>(app).await.unwrap() {
        Some(AppHostMessage::Answer { id, answer }) => (id, answer),
        _ => panic!("expected a custody answer"),
    }
}

#[tokio::test]
async fn an_absent_djinn_is_pending_not_a_fallback() {
    let absent = open(&endpoint_name(), "fixture-app").await;
    assert!(matches!(&absent, Err(error) if error.is_pending()));
}
