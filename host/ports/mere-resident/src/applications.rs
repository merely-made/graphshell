// Copyright 2026 Mark Alan Boykin
// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.
// SPDX-License-Identifier: MPL-2.0

//! The owner's admission policy for declared applications (capability door
//! plan, M1, D24, D25).
//!
//! An application states on its hello what it opens, offers and needs
//! (`ostiary::declaration`). The owner's grants decide what it receives;
//! a connection gets only what both name. There are no default grants: the
//! first time an application nobody has granted connects, Djinn asks the
//! owner ([`OwnerConsent`]), and a yes is written to `OwnerSettings::applications`.
//! The one built-in grant is the resident's own command line
//! ([`resident_grant`]). Nothing here names any other application.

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

/// Why an application policy was refused.
#[derive(Debug, thiserror::Error)]
pub enum ApplicationPolicyError {
    #[error("application grants are malformed: {0}")]
    Malformed(String),
    #[error("{0} is granted twice")]
    Duplicate(String),
}

/// The routes the resident's own command line opens: its status, its
/// control (stop and unlock) and the device directory.
const RESIDENT_ROUTES: [&str; 3] = [
    RESIDENT_STATUS_ROUTE,
    RESIDENT_CONTROL_ROUTE,
    DEVICE_DIRECTORY_ROUTE,
];

/// What the resident's own command line declares.
pub fn resident_declaration() -> AppDeclaration {
    AppDeclaration {
        routes: RESIDENT_ROUTES.into_iter().map(NamePattern::exact).collect(),
        ..AppDeclaration::default()
    }
}

/// The resident's own command line: the owner at a terminal, granted by
/// Djinn rather than asked through Djinn's own dialog (D25).
pub fn resident_grant() -> AppGrant {
    let mut grant = AppGrant::new(AppId::new(RESIDENT_APP));
    grant.routes = resident_declaration().routes;
    grant
}

/// Check `grants`: each bounded, and no application granted twice.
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

/// Admit each granted application by its declaration, for connections from
/// now on.
pub fn install(grants: &AppRouteGrants, policy: Vec<AppGrant>) {
    grants.update(|routes| {
        for grant in policy {
            routes.grant_app(grant);
        }
    });
}

/// What an owner's yes grants: exactly what `declaration` names, personas
/// none (D9), pinned to the identity the door read from `peer` where the
/// platform gives one the door can check again (D25). Elsewhere the grant is
/// unpinned, in development mode.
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
        // Marking an agent is the owner's own act (D27), not part of a yes.
        agent: false,
    }
}

/// The identity a grant pins, from what the door read. A Windows image is the
/// one the door reads and checks again; a macOS signature is checked against
/// a pinned team and identifier but not read, and a Linux peer is pinned
/// only by a launch, so both stay unpinned.
fn pin(peer: Option<&peer_facts::Peer>) -> Option<AppIdentity> {
    match peer? {
        peer_facts::Peer::Windows { image: Some(image), .. } => Some(AppIdentity {
            windows: Some(WindowsAppIdentity { image: image.clone() }),
            ..AppIdentity::default()
        }),
        _ => None,
    }
}

/// The owner's answer to an application nobody has granted.
pub trait ApplicationConsent: Send + Sync {
    /// Ask about `app`, once, without waiting for the answer. The connection
    /// that prompted it has already been refused; the application retries.
    fn ask(&self, app: &AppId, declaration: &AppDeclaration, peer: Option<&peer_facts::Peer>);
}

/// Djinn's consent: a native confirm, with the answer kept in the owner's
/// settings. A yes is installed for the next connection; a no is kept as a
/// refusal until the owner removes it; with no dialog the application is
/// refused and asked again only after a restart.
#[derive(Clone)]
pub struct OwnerConsent {
    settings: PathBuf,
    grants: AppRouteGrants,
    ui: Arc<dyn NativeIdentityUi>,
    asked: Arc<Mutex<BTreeSet<AppId>>>,
}

impl OwnerConsent {
    pub fn new(settings: PathBuf, grants: AppRouteGrants, ui: Arc<dyn NativeIdentityUi>) -> Self {
        Self { settings, grants, ui, asked: Arc::default() }
    }

    /// Ask now, on this thread, and keep the answer.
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
}

impl ApplicationConsent for OwnerConsent {
    fn ask(&self, app: &AppId, declaration: &AppDeclaration, peer: Option<&peer_facts::Peer>) {
        if !self.asked.lock().expect("consent set").insert(app.clone()) {
            return;
        }
        let (consent, app, declaration, peer) = (self.clone(), app.clone(), declaration.clone(), peer.cloned());
        std::thread::spawn(move || match consent.decide(&app, &declaration, peer.as_ref()) {
            Ok(granted) => tracing::info!(app = %app, granted, "the owner answered an application's declaration"),
            Err(error) => tracing::warn!(app = %app, %error, "an application's declaration was not put to the owner"),
        });
    }
}

/// The live half of grant removal (cycle breaks P2 remainder, ruling 4).
///
/// The owner's grants are read at start and on the consent dialog's yes; this
/// watches the settings file the owner edits, so removing an application's
/// grant takes effect now and not at its next connection. A removed
/// application's grant is emptied (the door admits it nothing further) and the
/// blob door cuts its live sessions and withdraws its serving authority
/// ([`BlobDoor::revoke`]); its leases and scope ownership are kept. An
/// application the owner grants again is restored to the blob door.
pub struct GrantWatch {
    settings: PathBuf,
    grants: AppRouteGrants,
    blobs: BlobDoor,
    known: BTreeSet<AppId>,
}

impl GrantWatch {
    /// Watch `settings`, `known` being the applications granted at start.
    pub fn new(
        settings: PathBuf,
        grants: AppRouteGrants,
        blobs: BlobDoor,
        known: impl IntoIterator<Item = AppId>,
    ) -> Self {
        Self { settings, grants, blobs, known: known.into_iter().collect() }
    }

    /// Cut `app` off now: empty its grant and revoke its blob custody.
    /// Returns the hashes whose serving authority was withdrawn.
    pub async fn remove(&mut self, app: &AppId) -> Result<usize, String> {
        self.known.remove(app);
        self.grants.update(|routes| routes.grant_app(AppGrant::new(app.clone())));
        self.blobs.revoke(app.as_str()).await
    }

    /// Compare the owner's settings with what was last seen: cut every
    /// application whose grant has gone, admit again any that came back.
    /// Returns the applications removed.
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

/// The dialog's account of a grant: every route, call and namespace, and
/// what the label rests on. The names are the application's own, so each goes
/// through [`shown_name`].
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

/// What each platform's pin names, and whether this platform has one: without
/// it the label is taken as the application states it.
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

    /// Turnstone's declaration, from its `src/identity.rs` (`app_declaration`)
    /// as P5 leaves it, constants written out.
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

    /// Isocosm's largest declaration, a host that keeps records, from its
    /// `crates/isocosm-genet/src/peer_custody.rs` as P5 leaves it.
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

    /// A program at `path`, as the door reads it on Windows.
    fn at(path: &str) -> peer_facts::Peer {
        peer_facts::Peer::Windows { sid: "S-1".into(), pid: 7, image: Some(path.into()) }
    }

    /// A 259-character Windows path, the longest without the long-path prefix.
    fn long_path() -> String {
        let path = format!("C:\\Users\\someone\\AppData\\Local\\Programs\\{}\\app.exe", "d".repeat(211));
        assert_eq!(path.len(), 259);
        path
    }

    /// The limits must leave room for what the owner is really asked, with no
    /// identity pinned and with a long path.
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

    /// A path too long for the dialog makes the request one it refuses whole.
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
        // A pin that names nothing for this platform leaves the label as stated.
        assert_eq!(
            lines(AppIdentity::default()),
            ["Identity: not pinned (development mode): any program may use this name."]
        );
    }

    /// Ostiary refuses whitespace in a name, not a comma or a bracket.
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
