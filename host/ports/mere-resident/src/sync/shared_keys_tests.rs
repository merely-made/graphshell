use castellan_client::custody::{SharedKeyAct, SharedKeyState};
use personae::InMemoryProvider;

use super::*;
use crate::sync::paired_devices::{Device, pair_joined, wait};

const ONE: &[u8] = b"personae/gemini-client-identity/v1/gemini://one.test";
const TWO: &[u8] = b"personae/gemini-client-identity/v1/gemini://two.test";

fn key(device: &Device, salt: &[u8], act: SharedKeyAct) -> SharedKeyState {
    device.custody.shared_key(None, salt, &act).unwrap()
}

/// One machine's passes, added up.
struct Machine {
    device: Device,
    seen: Carried,
    all: Carry,
}

impl Machine {
    fn of(device: Device) -> Self {
        Self {
            device,
            seen: Carried::default(),
            all: Carry::default(),
        }
    }

    /// One pass that lists custody's keys, as when custody says one may have changed.
    async fn pass(&mut self) -> Carry {
        self.seen.list_again();
        let pass = self
            .device
            .host
            .carry_shared_keys(&mut self.seen)
            .await
            .unwrap();
        self.all.published += pass.published;
        self.all.used += pass.used;
        self.all.rivals += pass.rivals;
        pass
    }

    /// Passes until everything so far adds up to `published`, `used` and `rivals`.
    async fn carries(&mut self, stage: &str, published: usize, used: usize, rivals: usize) {
        let wanted = Carry {
            published,
            used,
            rivals,
            waiting: 0,
        };
        wait(stage, async || {
            self.pass().await;
            self.all == wanted
        })
        .await;
    }
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_key_one_machine_holds_is_used_on_the_other_and_a_choice_reaches_both() {
    let temp = tempfile::tempdir().unwrap();
    let identity = InMemoryProvider::from_seed([0x72; 32]);
    let (main, joined) = pair_joined(&identity, temp.path()).await;
    let (mut main, mut joined) = (Machine::of(main), Machine::of(joined));

    let made = key(&main.device, ONE, SharedKeyAct::Make)
        .public_key
        .unwrap();
    assert_eq!(
        key(&joined.device, ONE, SharedKeyAct::Look),
        SharedKeyState::default()
    );
    assert_eq!(
        main.pass().await,
        Carry {
            published: 1,
            ..Carry::default()
        }
    );
    assert_eq!(
        main.pass().await,
        Carry::default(),
        "the same copy is never published twice"
    );
    joined
        .carries("the main machine's key at the joined one", 0, 1, 0)
        .await;
    assert_eq!(
        key(&joined.device, ONE, SharedKeyAct::Look).public_key,
        Some(made)
    );

    let theirs = key(&joined.device, TWO, SharedKeyAct::Make)
        .public_key
        .unwrap();
    let ours = key(&main.device, TWO, SharedKeyAct::Make)
        .public_key
        .unwrap();
    assert_ne!(theirs, ours, "made apart");
    joined
        .carries("the joined machine's own key published", 1, 1, 0)
        .await;
    main.carries("both keys at the main machine", 2, 0, 1).await;
    joined
        .carries("both keys at the joined machine", 1, 1, 1)
        .await;
    assert_eq!(key(&main.device, TWO, SharedKeyAct::Look).rivals, [theirs]);
    assert_eq!(key(&joined.device, TWO, SharedKeyAct::Look).rivals, [ours]);

    let settled = SharedKeyState {
        public_key: Some(ours),
        rivals: Vec::new(),
        login: None,
    };
    let choose = SharedKeyAct::Choose { public_key: ours };
    assert_eq!(key(&joined.device, TWO, choose), settled);
    joined.carries("the choice published", 2, 1, 1).await;
    main.carries("the choice at the main machine", 2, 1, 1)
        .await;
    assert_eq!(key(&main.device, TWO, SharedKeyAct::Look), settled);
    assert_eq!(key(&joined.device, TWO, SharedKeyAct::Look), settled);
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn the_original_certificate_and_key_travel_from_a_joined_machine_as_one_sealed_copy() {
    use castellan_client::custody::GeminiLogin;
    let temp = tempfile::tempdir().unwrap();
    let identity = InMemoryProvider::from_seed([0x46; 32]);
    let (main, joined) = pair_joined(&identity, temp.path()).await;
    let (mut main, mut joined) = (Machine::of(main), Machine::of(joined));
    let original = rcgen::generate_simple_self_signed(vec!["one.test".into()]).unwrap();
    let login = GeminiLogin {
        certificate: original.cert.der().to_vec(),
        pkcs8: original.signing_key.serialize_der(),
    };
    let bring = SharedKeyAct::BringLogin {
        login: login.clone(),
    };
    assert!(key(&joined.device, ONE, bring).login.is_none());
    joined.carries("the imported pair published", 1, 0, 0).await;
    main.carries("the imported pair at the main machine", 0, 1, 0)
        .await;
    for machine in [&main, &joined] {
        let opened = key(&machine.device, ONE, SharedKeyAct::OpenLogin);
        assert!(opened.login.as_ref() == Some(&login));
        let copies = machine.device.host.shared_key_copies().await.unwrap();
        assert_eq!(copies.len(), 1);
        for bytes in [&login.pkcs8, &login.certificate] {
            assert!(
                !copies[0]
                    .windows(bytes.len())
                    .any(|w| w == bytes.as_slice())
            );
        }
    }

    // The old pair is already known (D18). The removed wallet must still refuse
    // to open it, take a new copy, or issue another after it hears the list.
    let held = &main.device.custody;
    let before = held
        .documents(&held.wallet_dir().unwrap(), None)
        .unwrap()
        .persona
        .unwrap();
    let removal =
        crate::test_custody::list_without(identity.master_keypair(), &before, &joined.device.tag())
            .unwrap();
    let other = &joined.device.custody;
    let wallet = other.wallet_dir().unwrap();
    let named = personae::PersonaId::for_master(&held.persona_public_key().to_bytes());
    let copy = main
        .device
        .host
        .shared_key_copies()
        .await
        .unwrap()
        .remove(0);
    assert_eq!(other.shared_keys(&wallet, named).unwrap().len(), 1);
    other.take_persona_document(&wallet, &removal).unwrap();
    assert!(
        other
            .shared_key(None, ONE, &SharedKeyAct::OpenLogin)
            .is_err()
    );
    assert!(other.shared_key(None, TWO, &SharedKeyAct::Make).is_err());
    assert!(other.shared_keys(&wallet, named).is_err());
    assert!(other.take_shared_key(&wallet, named, &copy).is_err());
    assert!(
        key(&main.device, ONE, SharedKeyAct::OpenLogin)
            .login
            .as_ref()
            == Some(&login)
    );
}
