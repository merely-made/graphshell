use std::path::Path;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::Arc;
use std::time::Duration;

use castellan::authority::PersonaeHost;
use castellan::custody::{IdentityStorage, IdentityVault, InMemoryStorage, Profile};
use djinn::door::app_admission::{AllowedAppRoutes, AppRouteGrants};
use ostiary::app_admission::{AppAdmissionError, AppId, AppRequest, AppRouteId};
use castellan_client::custody::CustodyRefusal;
use castellan_client::custody_client::{CustodyClient, CustodyClientError};
use ostiary::declaration::{AppDeclaration, CustodyOperation, CustodyUse, NamePattern};
use dramatis::view::VaultProtectionView;
use mere_resident::applications::OwnerConsent;
use mere_resident::door::app_broker::{AppEndpointCatalog, serve_app_broker};
use dramatis_resident::native::NativeIdentityFailure;
use dramatis_resident::identity_ui::NativeIdentityUi;
use dramatis_resident::keeper::Keeper;
use mere_resident::settings::OwnerSettings;
use personae::{Ed25519Keypair, ProfileId};

fn endpoint_name() -> String {
    #[cfg(windows)]
    return format!(r"\\.\pipe\app-consent-{}", uuid::Uuid::new_v4());
    #[cfg(not(windows))]
    return std::env::temp_dir()
        .join(format!("app-consent-{}.sock", uuid::Uuid::new_v4()))
        .display()
        .to_string();
}

fn resident_host() -> Arc<PersonaeHost<InMemoryStorage>> {
    let profile = Profile::new(ProfileId("default".into()), "Default", Ed25519Keypair::from_seed([0x6d; 32]));
    let storage = InMemoryStorage::new();
    storage.save_profile(&profile).unwrap();
    Arc::new(PersonaeHost::new(
        IdentityVault::with_profile(storage, profile),
        None,
        VaultProtectionView::Ephemeral,
    ))
}

struct Owner {
    yes: bool,
    asked: AtomicUsize,
}

impl NativeIdentityUi for Owner {
    fn confirm_application(&self, _app: &str, grant: &str) -> Result<bool, NativeIdentityFailure> {
        assert!(grant.contains("status"), "the dialog lists the declared calls: {grant}");
        self.asked.fetch_add(1, Ordering::SeqCst);
        Ok(self.yes)
    }
}

fn declaration() -> AppDeclaration {
    AppDeclaration {
        routes: vec![NamePattern::exact("custody")],
        custody: CustodyUse {
            operations: [CustodyOperation::Status, CustodyOperation::Roster].into(),
            ..CustodyUse::default()
        },
        ..AppDeclaration::default()
    }
}

struct UnavailableOwner;

impl NativeIdentityUi for UnavailableOwner {
    fn confirm_application(&self, _: &str, _: &str) -> Result<bool, NativeIdentityFailure> {
        Err(NativeIdentityFailure::UiUnavailable)
    }
}

#[test]
fn a_native_backend_failure_does_not_become_a_remembered_no() {
    let directory = tempfile::tempdir().unwrap();
    let settings = directory.path().join("settings.json");
    let consent = OwnerConsent::new(
        settings.clone(), AppRouteGrants::new(AllowedAppRoutes::none()), Arc::new(UnavailableOwner),
    );
    assert!(consent.decide(&AppId::new("fixture-app"), &declaration(), None).is_err());
    assert!(!settings.exists(), "no owner decision was supplied");
    let kept = OwnerSettings::load(&settings).unwrap();
    assert!(kept.applications.is_none());
    assert!(kept.refused_applications.is_empty());
}

async fn serve(settings: &Path, owner: Arc<Owner>) -> (String, AppRouteGrants) {
    let grants = AppRouteGrants::new(AllowedAppRoutes::none());
    mere_resident::custody::grant(&grants).unwrap();
    let catalog = AppEndpointCatalog::default();
    catalog.set_consent(Arc::new(OwnerConsent::new(settings.to_path_buf(), grants.clone(), owner)));
    let endpoint = endpoint_name();
    let keeper = Arc::new(Keeper::new(resident_host()));
    let (serving, served) = (endpoint.clone(), grants.clone());
    tokio::spawn(async move {
        let _ = serve_app_broker(&serving, keeper, served, 60_000, None, catalog).await;
    });
    (endpoint, grants)
}

async fn connect(endpoint: &str, app: &str, declaration: Option<AppDeclaration>) -> Result<CustodyClient, CustodyClientError> {
    let mut last = None;
    for _ in 0..150 {
        let opened = match &declaration {
            Some(declaration) => CustodyClient::open_declared_at(endpoint, AppId::new(app), declaration.clone()).await,
            None => CustodyClient::open_at(endpoint, AppId::new(app)).await,
        };
        match opened {
            Ok(client) => return Ok(client),
            Err(error) => last = Some(error),
        }
        tokio::time::sleep(Duration::from_millis(20)).await;
    }
    Err(last.unwrap())
}

fn custody_request(app: &str, declaration: Option<AppDeclaration>) -> AppRequest {
    let mut request = AppRequest::new(AppId::new(app), AppRouteId::new("custody").unwrap());
    request.declaration = declaration;
    request
}

#[tokio::test(flavor = "multi_thread")]
async fn a_former_label_application_gets_nothing_by_its_name() {
    let directory = tempfile::tempdir().unwrap();
    let owner = Arc::new(Owner { yes: false, asked: AtomicUsize::new(0) });
    let (endpoint, grants) = serve(&directory.path().join("settings.json"), owner.clone()).await;
    for app in ["woodshed", "hocket", "cleromancy", "graphshell", "distillery", "signalman", "personae-vault", "dramatis"] {
        assert_eq!(
            grants.current().admit(&custody_request(app, None)),
            Err(AppAdmissionError::NotAllowed(AppId::new(app))),
            "{app} holds no route by label"
        );
        assert!(connect(&endpoint, app, None).await.is_err());
    }
    assert_eq!(owner.asked.load(Ordering::SeqCst), 0, "an undeclared hello is not put to the owner");
}

#[tokio::test(flavor = "multi_thread")]
async fn a_yes_is_kept_and_admits_exactly_the_declaration() {
    let directory = tempfile::tempdir().unwrap();
    let settings = directory.path().join("settings.json");
    let owner = Arc::new(Owner { yes: true, asked: AtomicUsize::new(0) });
    let (endpoint, grants) = serve(&settings, owner.clone()).await;
    let mut client = connect(&endpoint, "fixture-app", Some(declaration())).await.unwrap();
    assert_eq!(owner.asked.load(Ordering::SeqCst), 1, "asked once, then admitted");
    client.status().await.unwrap();
    client.roster().await.unwrap();
    assert!(
        matches!(client.lock_vault().await, Err(CustodyClientError::Refused(CustodyRefusal::Undeclared { .. }))),
        "a call outside the declaration is refused as undeclared"
    );
    let written = OwnerSettings::load(&settings).unwrap().applications.unwrap();
    assert_eq!(written.len(), 1);
    assert_eq!(written[0].app, AppId::new("fixture-app"));
    assert_eq!(written[0].routes, declaration().routes);
    let wider = AppDeclaration {
        routes: vec![NamePattern::exact("custody"), NamePattern::exact("reservoir")],
        ..declaration()
    };
    let mut beyond = custody_request("fixture-app", Some(wider));
    beyond.route = AppRouteId::new("reservoir").unwrap();
    assert!(
        matches!(grants.current().admit(&beyond), Err(AppAdmissionError::RouteNotGranted { .. })),
        "a route beyond the grant is refused with its reason"
    );
    let mut undeclared = custody_request("fixture-app", Some(declaration()));
    undeclared.route = AppRouteId::new("reservoir").unwrap();
    assert!(matches!(
        grants.current().admit(&undeclared),
        Err(AppAdmissionError::RouteUndeclared { .. })
    ));
}

#[tokio::test(flavor = "multi_thread")]
async fn a_no_is_kept_and_not_asked_again() {
    let directory = tempfile::tempdir().unwrap();
    let settings = directory.path().join("settings.json");
    let owner = Arc::new(Owner { yes: false, asked: AtomicUsize::new(0) });
    let (endpoint, _) = serve(&settings, owner.clone()).await;
    assert!(connect(&endpoint, "fixture-app", Some(declaration())).await.is_err());
    assert_eq!(owner.asked.load(Ordering::SeqCst), 1, "asked once for every retry");
    let kept = OwnerSettings::load(&settings).unwrap();
    assert_eq!(kept.refused_applications, vec![AppId::new("fixture-app")]);
    assert!(kept.applications.is_none());

    let again = Arc::new(Owner { yes: true, asked: AtomicUsize::new(0) });
    let (endpoint, _) = serve(&settings, again.clone()).await;
    assert!(connect(&endpoint, "fixture-app", Some(declaration())).await.is_err());
    assert_eq!(again.asked.load(Ordering::SeqCst), 0);
}

#[tokio::test(flavor = "multi_thread")]
async fn an_admitted_application_that_declares_a_new_route_is_put_to_the_owner() {
    for yes in [true, false] {
        let directory = tempfile::tempdir().unwrap();
        let settings = directory.path().join("settings.json");
        let app = AppId::new("fixture-app");
        let mut held = mere_resident::applications::grant_for(&app, &declaration(), None);
        held.routes = vec![NamePattern::exact("reservoir")];
        OwnerSettings::update(&settings, |kept| {
            kept.applications = Some(vec![held.clone()]);
            Ok::<_, mere_resident::settings::OwnerSettingsError>(())
        })
        .unwrap();
        let owner = Arc::new(Owner { yes, asked: AtomicUsize::new(0) });
        let (endpoint, grants) = serve(&settings, owner.clone()).await;
        grants.update(|routes| routes.grant_app(held.clone()));

        let opened = connect(&endpoint, "fixture-app", Some(declaration())).await;
        assert_eq!(opened.is_ok(), yes);
        assert_eq!(owner.asked.load(Ordering::SeqCst), 1, "asked once for every retry");
        let kept = OwnerSettings::load(&settings).unwrap();
        assert!(kept.refused_applications.is_empty());
        let mut wanted = held.routes.clone();
        if yes {
            wanted.extend(declaration().routes);
        }
        assert_eq!(kept.applications.unwrap()[0].routes, wanted);
    }
}
