use std::collections::BTreeSet;
use std::path::PathBuf;
use std::sync::{Arc, Mutex};

use djinn::door::app_admission::AppRouteGrants;
use ostiary::app_admission::AppId;
use ostiary::declaration::{
    AppDeclaration, AppGrant, AppIdentity, CustodyGrant, NamePattern, SaltPattern, SaltSource,
    SaltUse, WindowsAppIdentity,
};

use dramatis_resident::identity_ui::NativeIdentityUi;
use crate::identity_ui::{shown, shown_name, shown_windows_path};
use crate::resident_blob_door::BlobDoor;
use crate::resident_devices::DEVICE_DIRECTORY_ROUTE;
use crate::resident_status::{RESIDENT_APP, RESIDENT_CONTROL_ROUTE, RESIDENT_STATUS_ROUTE};
use crate::settings::OwnerSettings;

#[derive(Debug, thiserror::Error)]
pub enum ApplicationPolicyError {
    #[error("application grants are malformed: {0}")]
    Malformed(String),
    #[error("{0} is granted twice")]
    Duplicate(String),
}

const RESIDENT_ROUTES: [&str; 3] = [
    RESIDENT_STATUS_ROUTE,
    RESIDENT_CONTROL_ROUTE,
    DEVICE_DIRECTORY_ROUTE,
];

pub fn resident_declaration() -> AppDeclaration {
    AppDeclaration {
        routes: RESIDENT_ROUTES.into_iter().map(NamePattern::exact).collect(),
        ..AppDeclaration::default()
    }
}

pub fn resident_grant() -> AppGrant {
    let mut grant = AppGrant::new(AppId::new(RESIDENT_APP));
    grant.routes = resident_declaration().routes;
    grant
}

pub fn validated(grants: Vec<AppGrant>) -> Result<Vec<AppGrant>, ApplicationPolicyError> {
    let mut seen = BTreeSet::new();
    for grant in &grants {
        grant
            .validate()
            .map_err(|error| ApplicationPolicyError::Malformed(error.to_string()))?;
        if !seen.insert(grant.app.clone()) {
            return Err(ApplicationPolicyError::Duplicate(grant.app.to_string()));
        }
    }
    Ok(grants)
}

pub fn install(grants: &AppRouteGrants, policy: Vec<AppGrant>) {
    grants.update(|routes| {
        for grant in policy {
            routes.grant_app(grant);
        }
    });
}

pub fn grant_for(app: &AppId, declaration: &AppDeclaration, peer: Option<&peer_facts::Peer>) -> AppGrant {
    let custody = &declaration.custody;
    AppGrant {
        app: app.clone(),
        routes: declaration.routes.clone(),
        custody: CustodyGrant {
            operations: custody.operations.clone(),
            epoch: custody.epoch.iter().map(|used| NamePattern::exact(&used.context)).collect(),
            secrets: custody.secrets.clone(),
            acts: custody.acts.clone(),
            payload_scope: custody.payload_scope.clone(),
            device_labels: custody.device_labels.clone(),
        },
        identity: pin(peer),
        agent: false,
    }
}

fn pin(peer: Option<&peer_facts::Peer>) -> Option<AppIdentity> {
    match peer? {
        peer_facts::Peer::Windows { image: Some(image), .. } => Some(AppIdentity {
            windows: Some(WindowsAppIdentity { image: image.clone() }),
            ..AppIdentity::default()
        }),
        _ => None,
    }
}

pub trait ApplicationConsent: Send + Sync {
    fn ask(&self, app: &AppId, declaration: &AppDeclaration, peer: Option<&peer_facts::Peer>);
    fn ask_wider(&self, app: &AppId, declaration: &AppDeclaration);
}

#[derive(Clone)]
pub struct OwnerConsent {
    settings: PathBuf,
    grants: AppRouteGrants,
    ui: Arc<dyn NativeIdentityUi>,
    asked: Arc<Mutex<BTreeSet<(AppId, bool)>>>,
}

impl OwnerConsent {
    pub fn new(settings: PathBuf, grants: AppRouteGrants, ui: Arc<dyn NativeIdentityUi>) -> Self {
        Self { settings, grants, ui, asked: Arc::default() }
    }

    pub fn decide(&self, app: &AppId, declaration: &AppDeclaration, peer: Option<&peer_facts::Peer>) -> Result<bool, String> {
        let refused = OwnerSettings::load(&self.settings)
            .map_err(|error| error.to_string())?
            .refused_applications
            .contains(app);
        if refused {
            return Ok(false);
        }
        let grant = grant_for(app, declaration, peer);
        let yes = self
            .ui
            .confirm_application(app.as_str(), &describe(&grant))
            .map_err(|failure| format!("{failure:?}"))?;
        OwnerSettings::update(&self.settings, |settings| {
            match yes {
                true => {
                    let grants = settings.applications.get_or_insert_with(Vec::new);
                    grants.retain(|existing| existing.app != grant.app);
                    grants.push(grant.clone());
                },
                false => {
                    settings.refused_applications.push(app.clone());
                },
            }
            Ok::<_, crate::settings::OwnerSettingsError>(())
        })
        .map_err(|error| error.to_string())?;
        if yes {
            self.grants.update(|routes| routes.grant_app(grant));
        }
        Ok(yes)
    }

    pub fn widen(&self, app: &AppId, declaration: &AppDeclaration) -> Result<bool, String> {
        let current = self.grants.current();
        let Some(mut grant) = current.app_grant(app).cloned() else {
            return Ok(false);
        };
        for route in &declaration.routes {
            if !grant.routes.contains(route) {
                grant.routes.push(route.clone());
            }
        }
        let yes = self
            .ui
            .confirm_application(app.as_str(), &describe(&grant))
            .map_err(|failure| format!("{failure:?}"))?;
        if !yes {
            return Ok(false);
        }
        let kept = OwnerSettings::update(&self.settings, |settings| {
            let held = settings
                .applications
                .iter_mut()
                .flatten()
                .find(|held| held.app == grant.app);
            let kept = held.map(|held| held.routes = grant.routes.clone()).is_some();
            Ok::<_, crate::settings::OwnerSettingsError>(kept)
        })
        .map_err(|error| error.to_string())?;
        if kept {
            self.grants.update(|routes| routes.grant_app(grant));
        }
        Ok(kept)
    }

    fn first(&self, app: &AppId, wider: bool) -> bool {
        let mut asked = self.asked.lock().expect("consent set");
        asked.insert((app.clone(), wider))
    }
}

impl ApplicationConsent for OwnerConsent {
    fn ask(&self, app: &AppId, declaration: &AppDeclaration, peer: Option<&peer_facts::Peer>) {
        if !self.first(app, false) {
            return;
        }
        let (consent, app, declaration, peer) = (self.clone(), app.clone(), declaration.clone(), peer.cloned());
        std::thread::spawn(move || match consent.decide(&app, &declaration, peer.as_ref()) {
            Ok(granted) => tracing::info!(app = %app, granted, "the owner answered an application's declaration"),
            Err(error) => tracing::warn!(app = %app, %error, "an application's declaration was not put to the owner"),
        });
    }

    fn ask_wider(&self, app: &AppId, declaration: &AppDeclaration) {
        if !self.first(app, true) {
            return;
        }
        let (consent, app, declaration) = (self.clone(), app.clone(), declaration.clone());
        std::thread::spawn(move || match consent.widen(&app, &declaration) {
            Ok(granted) => tracing::info!(app = %app, granted, "the owner answered an application's added routes"),
            Err(error) => tracing::warn!(app = %app, %error, "an application's added routes were not put to the owner"),
        });
    }
}

pub struct GrantWatch {
    settings: PathBuf,
    grants: AppRouteGrants,
    blobs: BlobDoor,
    known: BTreeSet<AppId>,
}

impl GrantWatch {
    pub fn new(
        settings: PathBuf,
        grants: AppRouteGrants,
        blobs: BlobDoor,
        known: impl IntoIterator<Item = AppId>,
    ) -> Self {
        Self { settings, grants, blobs, known: known.into_iter().collect() }
    }

    pub async fn remove(&mut self, app: &AppId) -> Result<usize, String> {
        self.known.remove(app);
        self.grants.update(|routes| routes.grant_app(AppGrant::new(app.clone())));
        self.blobs.revoke(app.as_str()).await
    }

    pub async fn reconcile(&mut self) -> Result<Vec<AppId>, String> {
        let owner = OwnerSettings::load(&self.settings).map_err(|error| error.to_string())?;
        let granted: BTreeSet<AppId> = owner
            .applications
            .iter()
            .flatten()
            .map(|grant| grant.app.clone())
            .collect();
        for app in granted.difference(&self.known) {
            self.blobs.restore(app.as_str());
        }
        let gone: Vec<AppId> = self.known.difference(&granted).cloned().collect();
        self.known.extend(granted);
        for app in &gone {
            self.remove(app).await?;
        }
        Ok(gone)
    }
}

pub fn describe(grant: &AppGrant) -> String {
    let names = |patterns: &[NamePattern]| {
        patterns
            .iter()
            .map(|pattern| match pattern {
                NamePattern::Exact(name) => shown_name(name),
                NamePattern::Prefix(prefix) => format!("{} (any ending)", shown_name(prefix)),
            })
            .collect::<Vec<_>>()
    };
    let salts = |uses: &[SaltUse]| {
        uses.iter()
            .map(|used| {
                let root = match used.source {
                    SaltSource::Persona => "persona",
                    SaltSource::Wallet => "wallet",
                };
                match &used.name {
                    SaltPattern::Exact(name) => format!("{root} {}", shown_name(name)),
                    SaltPattern::Prefix(prefix) => format!("{root} {} (any ending)", shown_name(prefix)),
                    SaltPattern::DelegationScope(domain) => {
                        format!("{root} {} (delegation keys)", shown_name(domain))
                    },
                }
            })
            .collect::<Vec<_>>()
    };
    let mut lines = Vec::new();
    let mut section = |title: &str, items: Vec<String>| {
        if !items.is_empty() {
            lines.push(format!("{title}: {}", items.join(", ")));
        }
    };
    section("Routes", names(&grant.routes));
    section(
        "Custody calls",
        grant.custody.operations.iter().map(|operation| operation.name().to_string()).collect(),
    );
    section("Epoch keys", names(&grant.custody.epoch));
    section("Secrets released", salts(&grant.custody.secrets));
    section("Keys signed with", salts(&grant.custody.acts));
    section(
        "Seals content under",
        grant.custody.payload_scope.iter().map(|scope| shown_name(scope)).collect(),
    );
    lines.extend(identity_lines(grant.identity.as_ref()));
    lines.join("\n")
}

fn identity_lines(identity: Option<&AppIdentity>) -> Vec<String> {
    let AppIdentity { macos, windows, linux } = identity.cloned().unwrap_or_default();
    let pinned_here = if cfg!(windows) {
        windows.is_some()
    } else if cfg!(target_os = "macos") {
        macos.is_some()
    } else {
        linux.is_some()
    };
    let mut lines = Vec::new();
    if let Some(windows) = windows {
        lines.push(format!("Identity (Windows): {}", shown_windows_path(&windows.image)));
    }
    if let Some(macos) = macos {
        lines.push(format!(
            "Identity (macOS): signed by team {}, identifier {}",
            shown_name(&macos.team),
            shown_name(&macos.identifier)
        ));
    }
    if let Some(linux) = linux {
        lines.push(format!("Identity (Linux): {}", shown(&linux.executable)));
        if !linux.args.is_empty() {
            let args: Vec<_> = linux.args.iter().map(|arg| shown_name(arg)).collect();
            lines.push(format!("Arguments (Linux): {}", args.join(", ")));
        }
    }
    if !pinned_here {
        lines.push("Identity: not pinned (development mode): any program may use this name.".into());
    }
    lines
}

#[cfg(test)]
mod tests {
    use super::*;
    use ostiary::declaration::{CustodyOperation, CustodyUse, EpochUse, SaltPattern, SaltUse};

    #[test]
    fn the_resident_grant_names_only_its_own_routes() {
        let grant = resident_grant();
        assert_eq!(grant.routes.len(), RESIDENT_ROUTES.len());
        assert!(grant.custody == CustodyGrant::default(), "the command line holds no custody");
        assert!(validated(vec![grant]).is_ok());
    }

    #[test]
    fn a_yes_grants_exactly_the_declaration() {
        let declaration = AppDeclaration {
            routes: vec![NamePattern::exact("custody")],
            custody: CustodyUse {
                operations: [CustodyOperation::Status].into_iter().collect(),
                epoch: vec![EpochUse::secret("app.key", false)],
                secrets: vec![SaltUse::persona(SaltPattern::Prefix("app/".into()))],
                acts: Vec::new(),
                payload_scope: None,
                device_labels: Vec::new(),
            },
            ..AppDeclaration::default()
        };
        let windows = peer_facts::Peer::Windows {
            sid: "S-1".into(),
            pid: 7,
            image: Some("C:\\app.exe".into()),
        };
        let grant = grant_for(&AppId::new("app"), &declaration, Some(&windows));
        assert_eq!(grant.routes, declaration.routes);
        assert_eq!(grant.custody.epoch, vec![NamePattern::exact("app.key")]);
        assert_eq!(grant.custody.secrets, declaration.custody.secrets);
        assert!(grant.identity.as_ref().and_then(|pin| pin.windows.as_ref()).is_some_and(|w| w.matches("c:/APP.exe")));
        let unix = peer_facts::Peer::Unix { uid: 1, gid: 1, pid: Some(2) };
        assert!(grant_for(&AppId::new("app"), &declaration, Some(&unix)).identity.is_none());
        assert!(describe(&grant).contains("custody"));
    }

    fn turnstone() -> AppDeclaration {
        use CustodyOperation as Op;
        let exact = |text: &str| SaltUse::persona(SaltPattern::Exact(text.into()));
        let prefix = |text: &str| SaltUse::persona(SaltPattern::Prefix(text.into()));
        let scope = |domain: &str| SaltUse::persona(SaltPattern::DelegationScope(domain.into()));
        AppDeclaration {
            routes: vec![
                NamePattern::exact("custody"),
                NamePattern::exact("identity"),
                NamePattern::exact("knot"),
                NamePattern::prefix("mere/"),
                NamePattern::prefix("coop/"),
                NamePattern::exact("inference.ask"),
                NamePattern::exact("published-pages-v1"),
            ],
            custody: CustodyUse {
                operations: [Op::Status, Op::WatchLock, Op::Release, Op::Attest, Op::Sign, Op::Payload].into(),
                secrets: vec![
                    prefix("turnstone.place.secrets.v1/"),
                    prefix("personae/gemini-client-identity/v1/"),
                ],
                acts: vec![
                    prefix("turnstone.place.founding.v1/"),
                    prefix("turnstone.place.delegation.v1/"),
                    prefix("turnstone.place.protected-catalogue-id.v1/"),
                    prefix("turnstone/projection-endpoint/"),
                    exact("turnstone.clip-edition.v1"),
                    exact("mere/knot-publish/reader/v1"),
                    prefix("mere.gemot.membership.v1/"),
                    prefix("mere.gemot.objects.v1/"),
                    prefix("gemot/catalogue-advertisement/v1/"),
                    prefix("mere.commons.writer.v1/"),
                    prefix("mere.commons.chat.writer.v1/"),
                    prefix("stickleback/group-key-writer/v1/"),
                    prefix("stickleback/group-prekey-identity/v1"),
                    scope("moot"),
                    scope("mere.knot"),
                    scope("mere.graphshell"),
                ],
                ..CustodyUse::default()
            },
            ..AppDeclaration::default()
        }
    }

    fn isocosm() -> AppDeclaration {
        use CustodyOperation as Op;
        AppDeclaration {
            routes: vec![NamePattern::exact("custody")],
            custody: CustodyUse {
                operations: [Op::Status, Op::WatchLock, Op::Attest, Op::Sign, Op::DeviceCarrierKey].into(),
                device_labels: vec![NamePattern::exact("isocosm")],
                acts: vec![
                    SaltUse::persona(SaltPattern::Exact("isocosm/table/records/v1".into())),
                    SaltUse::persona(SaltPattern::DelegationScope("mere.graphshell".into())),
                ],
                ..CustodyUse::default()
            },
            ..AppDeclaration::default()
        }
    }

    fn at(path: &str) -> peer_facts::Peer {
        peer_facts::Peer::Windows { sid: "S-1".into(), pid: 7, image: Some(path.into()) }
    }

    fn long_path() -> String {
        let path = format!("C:\\Users\\someone\\AppData\\Local\\Programs\\{}\\app.exe", "d".repeat(211));
        assert_eq!(path.len(), 259);
        path
    }

    #[test]
    fn turnstone_and_isocosm_fit_in_the_dialog() {
        for (app, declaration) in [("turnstone", turnstone()), ("isocosm", isocosm())] {
            declaration.validate().unwrap();
            for peer in [None, Some(at(&long_path()))] {
                let grant = grant_for(&AppId::new(app), &declaration, peer.as_ref());
                let message = crate::identity_ui::application_message(app, &describe(&grant));
                let (chars, lines) = (message.chars().count(), message.lines().count());
                println!("{app}, path {}: {chars} characters, {lines} lines", peer.is_some());
                assert!(crate::identity_ui::fits(&message), "{app}: {chars} characters, {lines} lines");
                assert!(!message.contains("[U+"), "{app}'s names are shown as they are: {message}");
            }
        }
    }

    #[test]
    fn a_path_too_long_to_show_does_not_fit() {
        let grant = grant_for(&AppId::new("app"), &isocosm(), Some(&at(&format!("C:\\{}", "d".repeat(3000)))));
        assert!(!crate::identity_ui::fits(&crate::identity_ui::application_message("app", &describe(&grant))));
    }

    #[test]
    fn every_kind_of_pin_is_named() {
        use ostiary::declaration::{LinuxLaunch, SignedAppIdentity};
        let lines = |identity: AppIdentity| {
            let mut grant = AppGrant::new(AppId::new("app"));
            grant.identity = Some(identity);
            describe(&grant).lines().map(str::to_owned).collect::<Vec<_>>()
        };
        let windows = AppIdentity {
            windows: Some(WindowsAppIdentity { image: "C:\\Apps\\Mark's\\app.exe".into() }),
            ..AppIdentity::default()
        };
        assert_eq!(lines(windows)[0], "Identity (Windows): C:/Apps/Mark[U+0027]s/app.exe");
        let macos = AppIdentity {
            macos: Some(SignedAppIdentity { team: "HWVZ5S7ACJ".into(), identifier: "com.x, y".into() }),
            ..AppIdentity::default()
        };
        assert_eq!(
            lines(macos)[0],
            "Identity (macOS): signed by team HWVZ5S7ACJ, identifier com.x[U+002C][U+0020]y"
        );
        let linux = AppIdentity {
            linux: Some(LinuxLaunch { executable: "/opt/a\\b/app".into(), args: vec!["--x".into(), "y z".into()] }),
            ..AppIdentity::default()
        };
        let linux = lines(linux);
        assert_eq!(linux[0], "Identity (Linux): /opt/a[U+005C]b/app");
        assert_eq!(linux[1], "Arguments (Linux): --x, y[U+0020]z");
        assert_eq!(
            lines(AppIdentity::default()),
            ["Identity: not pinned (development mode): any program may use this name."]
        );
    }

    #[test]
    fn one_name_cannot_read_as_two_or_as_a_note() {
        let declaration = AppDeclaration {
            routes: vec![NamePattern::exact("a,b"), NamePattern::exact("c\u{3164}(any\u{3164}ending)")],
            ..AppDeclaration::default()
        };
        declaration.validate().expect("ostiary admits both names");
        let text = describe(&grant_for(&AppId::new("app"), &declaration, None));
        assert_eq!(
            text.lines().next(),
            Some("Routes: a[U+002C]b, c[U+3164][U+0028]any[U+3164]ending[U+0029]")
        );
    }

    #[test]
    fn an_application_cannot_be_granted_twice() {
        let twice = vec![AppGrant::new(AppId::new("app")), AppGrant::new(AppId::new("APP"))];
        assert!(matches!(validated(twice), Err(ApplicationPolicyError::Duplicate(_))));
        let mut spaced = AppGrant::new(AppId::new("app"));
        spaced.routes.push(NamePattern::exact("a b"));
        assert!(matches!(validated(vec![spaced]), Err(ApplicationPolicyError::Malformed(_))));
    }
}
