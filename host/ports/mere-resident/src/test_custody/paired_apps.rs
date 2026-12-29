//! Two disposable application doors. Only a test declaration, test profiles and
//! private endpoints are installed. No configured wallet, service or OS prompt.
use super::*;
use crate::door::app_broker::{AppEndpointCatalog, serve_app_broker};
use castellan_client::custody::{PairingCall, PairingMade};
use castellan_client::custody_identity::CustodyIdentity;
use djinn::door::app_admission::{AllowedAppRoutes, AppRouteGrants};
use dramatis::intents::SwitchProfileIntentV1;
use dramatis_resident::keeper::Keeper;
use ostiary::{app_admission::AppId, declaration::AppDeclaration};
use std::time::{Duration, Instant};

#[path = "../../tests/custodian_fixture/mod.rs"]
mod custodian_fixture;
use custodian_fixture::TestCustodian;

struct FixtureOwner;

impl djinn_custodian::consent::Mechanism for FixtureOwner {
    fn present(&self, _: &djinn_custodian::core::Prompt) -> bool {
        true
    }
}

struct Machine {
    host: Arc<dyn ResidentCustody>,
    service: TestCustodian,
}

impl Machine {
    fn new(seed: u8) -> Self {
        let grants = djinn_custodian::policy::djinn_grants("per-generation", "per-operation");
        let service = TestCustodian::start_with(
            "fixture",
            &[("owner", [seed; 32])],
            grants,
            "prompt",
            Some(Arc::new(FixtureOwner)),
        );
        os_kek::install_memory_os_kek(&service.wallet);
        let host = service.remote();
        host.unlock_with_passphrase(b"fixture").unwrap();
        host.name_device(Some("fixture".into()));
        Self { host, service }
    }

    fn serve(
        &self,
        runtime: &tokio::runtime::Runtime,
        app: &str,
        declaration: &AppDeclaration,
    ) -> (String, tokio::task::JoinHandle<()>) {
        let grants = AppRouteGrants::new(AllowedAppRoutes::none());
        crate::custody::grant(&grants).unwrap();
        let grant = crate::applications::grant_for(&AppId::new(app), declaration, None);
        crate::applications::install(
            &grants,
            crate::applications::validated(vec![grant]).unwrap(),
        );
        #[cfg(windows)]
        let endpoint = format!(r"\\.\pipe\joining-fixture-{}", uuid::Uuid::new_v4());
        #[cfg(not(windows))]
        let endpoint = self
            .service
            .dir
            .path()
            .join("app.sock")
            .display()
            .to_string();
        let serving = endpoint.clone();
        let keeper = Arc::new(Keeper::new(self.host.clone()));
        let task = runtime.spawn(async move {
            serve_app_broker(
                &serving,
                keeper,
                grants,
                600_000,
                None,
                AppEndpointCatalog::default(),
            )
            .await
            .expect("serve fixture broker");
        });
        (endpoint, task)
    }

    fn app(
        &self,
        runtime: &tokio::runtime::Runtime,
        app: &str,
        declaration: &AppDeclaration,
    ) -> CustodyIdentity {
        let (endpoint, task) = self.serve(runtime, app, declaration);
        let deadline = Instant::now() + Duration::from_secs(10);
        loop {
            match CustodyIdentity::connect_declared_at_timeout(
                &endpoint,
                app,
                declaration.clone(),
                Duration::from_secs(3),
            ) {
                Ok(client) => return client.with_device_label(Some("fixture".into())),
                Err(error) if task.is_finished() || Instant::now() >= deadline => {
                    panic!("fixture door: {error}")
                },
                Err(_) => std::thread::sleep(Duration::from_millis(50)),
            }
        }
    }
}

pub struct PairedApps {
    runtime: tokio::runtime::Runtime,
    first: Machine,
    second: Machine,
    persona: PersonaId,
}

impl PairedApps {
    pub fn new(seed: u8) -> Self {
        let first = Machine::new(seed);
        let second = Machine::new(!seed);
        let main = |step| first.host.pairing(step).unwrap();
        let other = |step| second.host.pairing(step).unwrap();
        let sent = |made: PairingMade| made.message.unwrap();
        let now = graphshell_host::coop::now_ms();
        let ticket = sent(main(PairingCall::Open {
            pair_by_ms: now + 600_000,
            expires_at_ms: now + 7 * 24 * 60 * 60 * 1000,
            scopes: vec!["identity.act".into(), "private.read".into()],
            attenuations: Vec::new(),
        }));
        let response = sent(other(PairingCall::Answer {
            ticket,
            device_label: Some("fixture".into()),
            exposed: false,
        }));
        let accepted = main(PairingCall::Accept { response });
        let code = accepted.code.clone().unwrap();
        other(PairingCall::Reveal {
            reveal: sent(accepted),
        });
        let bundle = sent(main(PairingCall::Confirm { code: code.clone() }));
        other(PairingCall::Confirm { code });
        other(PairingCall::Install {
            bundle,
            profile: ProfileId("joined".into()),
            display_name: "Joined".into(),
        });
        second
            .host
            .switch_profile(SwitchProfileIntentV1 {
                profile: "joined".into(),
            })
            .unwrap();
        second.host.lock_vault().unwrap();
        second.host.unlock_with_passphrase(b"fixture").unwrap();
        assert_eq!(
            first.host.persona_public_key(),
            second.host.persona_public_key()
        );
        assert!(
            second
                .host
                .sign_delegation("mere.graphshell", b"test", b"test")
                .is_err()
        );
        let persona = PersonaId::for_master(&first.host.persona_public_key().to_bytes());
        let runtime = tokio::runtime::Builder::new_multi_thread()
            .worker_threads(2)
            .enable_all()
            .build()
            .unwrap();
        Self {
            runtime,
            first,
            second,
            persona,
        }
    }

    pub fn connect(
        &self,
        app: &str,
        declaration: AppDeclaration,
    ) -> (CustodyIdentity, CustodyIdentity) {
        (
            self.first.app(&self.runtime, app, &declaration),
            self.second.app(&self.runtime, app, &declaration),
        )
    }

    /// Explicit fixture delivery of sealed records. This is not a sync transport.
    pub fn pass_keys(&self, from_joiner: bool) -> Result<usize, String> {
        let (from, to) = if from_joiner {
            (&self.second, &self.first)
        } else {
            (&self.first, &self.second)
        };
        let entries = from
            .host
            .shared_keys(&from.service.wallet, self.persona)
            .map_err(|e| e.to_string())?;
        for entry in &entries {
            to.host
                .take_shared_key(&to.service.wallet, self.persona, &entry.copy.0)
                .map_err(|e| e.to_string())?;
        }
        Ok(entries.len())
    }

    pub fn remove_joiner(&self) {
        let device = self
            .second
            .host
            .roster_device_id(&self.second.service.wallet)
            .unwrap()
            .unwrap();
        self.first
            .host
            .revoke_device(&self.first.service.wallet, device)
            .unwrap();
        let list = self
            .first
            .host
            .documents(&self.first.service.wallet, Some(self.persona))
            .unwrap();
        self.second
            .host
            .take_persona_document(&self.second.service.wallet, &list.persona.unwrap())
            .unwrap();
    }
}

#[cfg(test)]
#[test]
fn both_doors_match_a_large_unmarked_knot_edit_from_before_removal() {
    use castellan_client::custody::{EpochKeyRequest, KeyMatch, UnmarkedKind};
    use castellan_client::custody_client::BlockingCustodyClient;
    use ostiary::declaration::{CustodyOperation, EpochUse, NamePattern};

    let pair = PairedApps::new(51);
    let persona = *pair.persona.as_uuid();
    let app = AppId::new("knot-editor");
    let context = "mere.knot.persona-vault.root.v1";
    let mut declaration = AppDeclaration::default();
    declaration.routes.push(NamePattern::exact("custody"));
    declaration.custody.operations = [CustodyOperation::ReleaseEpochKeys].into();
    declaration.custody.epoch = vec![EpochUse::secret(context, false)];
    let open = |machine: &Machine| {
        let (endpoint, task) = machine.serve(&pair.runtime, app.as_str(), &declaration);
        let deadline = Instant::now() + Duration::from_secs(10);
        loop {
            match BlockingCustodyClient::open_at_timeout_with(
                &endpoint,
                app.clone(),
                Some(declaration.clone()),
                Duration::from_secs(3),
            ) {
                Ok(client) => break client,
                Err(e) if task.is_finished() || Instant::now() >= deadline => {
                    panic!("fixture door: {e}");
                },
                Err(_) => std::thread::sleep(Duration::from_millis(50)),
            }
        }
    };
    let mut owner = open(&pair.first);
    let mut joined = open(&pair.second);
    let key = || EpochKeyRequest::secret(context, false);
    let older = joined
        .release_epoch_keys(persona, None, vec![key()])
        .unwrap()
        .remove(0);
    let sync = zeroize::Zeroizing::new(blake3::derive_key(
        "mere.knot.personal-vault-sync.v1",
        &older.key,
    ));
    let sealed = personae::seal_bytes(&sync, b"row", &vec![7; 2 * 1024 * 1024 + 19]).unwrap();
    let item = |binding: &[u8]| {
        let mut request = key();
        request.unmarked = Some(KeyMatch::Item {
            kind: UnmarkedKind::KnotSync,
            binding: binding.into(),
            sealed: sealed.as_slice().into(),
        });
        request
    };
    pair.remove_joiner();
    let current = owner
        .release_epoch_keys(persona, None, vec![key()])
        .unwrap()
        .remove(0);
    assert_ne!(current.generation, older.generation);
    assert!(current.key != older.key);
    assert!(
        owner
            .release_epoch_keys(persona, None, vec![item(b"wrong")])
            .is_err()
    );
    let reply = owner
        .release_epoch_keys(persona, None, vec![item(b"row")])
        .unwrap();
    assert_eq!(reply.len(), 1);
    assert_eq!(reply[0].generation, older.generation);
    assert!(reply[0].key == older.key);
    assert!(matches!(
        reply[0].request.unmarked,
        Some(KeyMatch::Matched { .. })
    ));
    let mut exact = key();
    exact.generation = Some(current.generation);
    assert!(
        joined
            .release_epoch_keys(persona, None, vec![exact])
            .is_err()
    );
}

#[cfg(test)]
#[test]
fn two_fixture_doors_open_on_the_same_persona_without_a_second_master() {
    use ostiary::declaration::CustodyOperation;
    use personae::IdentityProvider;
    let pair = PairedApps::new(41);
    let mut app = AppDeclaration::default();
    app.routes
        .push(ostiary::declaration::NamePattern::exact("custody"));
    app.custody.operations = [CustodyOperation::Status, CustodyOperation::WatchLock].into();
    let (owner, peer) = pair.connect("fixture", app);
    assert_eq!(owner.persona_public_key(), peer.persona_public_key());
    pair.remove_joiner();
}
