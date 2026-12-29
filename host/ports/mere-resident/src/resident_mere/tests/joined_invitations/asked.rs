//! What a person is asked when a joined machine invites someone (machine joining D27),
//! with a custodian that asks and a machine that joined through a real pairing.
use super::*;
use castellan_client::custody::{PairingCall, PairingMade};
use djinn_custodian::consent::{Mechanism, message};
use djinn_custodian::core::Prompt;
use dramatis::intents::SwitchProfileIntentV1;
use std::sync::Mutex;
use std::sync::atomic::{AtomicBool, Ordering};

#[path = "../../../../tests/custodian_fixture/mod.rs"]
mod custodian_fixture;
use custodian_fixture::TestCustodian;

/// Someone at the machine, who gives one answer to everything until told otherwise.
struct Owner {
    asked: Mutex<Vec<String>>,
    says: AtomicBool,
}

impl Mechanism for Owner {
    fn present(&self, prompt: &Prompt) -> bool {
        self.asked.lock().unwrap().push(message(&prompt.petition));
        self.says.load(Ordering::SeqCst)
    }
}

impl Owner {
    fn will_say(&self, yes: bool) {
        self.says.store(yes, Ordering::SeqCst);
    }
    /// Checks how often they were asked to let someone in since the last look, and for nothing else.
    fn was_asked(&self, times: usize) {
        let asked = std::mem::take(&mut *self.asked.lock().unwrap());
        assert_eq!(asked.len(), times, "{asked:?}");
        assert!(asked.iter().all(|asked| asked.contains("delegation:mere.graphshell")), "{asked:?}");
    }
}

struct Joined {
    owner: Arc<Owner>,
    persona: u128,
    computer: Computer,
    main: Arc<dyn ResidentCustody>,
    _custodians: [TestCustodian; 2],
}

/// A custodian with Djinn's installed permissions, opened by Djinn.
fn custodian(seed: u8, owner: &Arc<Owner>) -> (TestCustodian, Arc<dyn ResidentCustody>) {
    let grants = djinn_custodian::policy::djinn_grants("per-generation", "per-operation");
    let asks = Some(Arc::clone(owner) as Arc<dyn Mechanism>);
    let profiles = [("owner", [seed; 32])];
    let custodian = TestCustodian::start_with("fixture", &profiles, grants, "prompt", asks);
    castellan::custody::os_kek::install_memory_os_kek(&custodian.wallet);
    let remote = custodian.remote();
    remote.unlock_with_passphrase(b"fixture").unwrap();
    remote.name_device(Some("fixture".into()));
    (custodian, remote)
}

fn joined(seed: u8) -> Joined {
    let owner = Arc::new(Owner { asked: Mutex::default(), says: AtomicBool::new(true) });
    let (first, main) = custodian(seed, &owner);
    let (second, joining) = custodian(seed ^ 0xff, &owner);
    let at_main = |step| main.pairing(step).unwrap();
    let there = |step| joining.pairing(step).unwrap();
    let now = coop::now_ms();
    let ticket = at_main(PairingCall::Open {
        pair_by_ms: now + 600_000,
        expires_at_ms: now + 7 * 24 * 60 * 60 * 1000,
        scopes: vec!["identity.act".into(), "private.read".into()],
        attenuations: Vec::new(),
    });
    let sent = |made: PairingMade| made.message.unwrap();
    let ticket = sent(ticket);
    let answer = PairingCall::Answer { ticket, device_label: Some("fixture".into()), exposed: false };
    let accepted = at_main(PairingCall::Accept { response: sent(there(answer)) });
    let code = accepted.code.clone().unwrap();
    there(PairingCall::Reveal { reveal: sent(accepted) });
    let bundle = sent(at_main(PairingCall::Confirm { code: code.clone() }));
    there(PairingCall::Confirm { code });
    let profile = ProfileId("joined".into());
    there(PairingCall::Install { bundle, profile, display_name: "Joined".into() });
    joining.switch_profile(SwitchProfileIntentV1 { profile: "joined".into() }).unwrap();
    // Unlocking answers for what is allowed once per unlock, and a switch ends that.
    joining.lock_vault().unwrap();
    joining.unlock_with_passphrase(b"fixture").unwrap();
    owner.asked.lock().unwrap().clear();

    let persona = PersonaId::for_master(&main.persona_public_key().to_bytes());
    assert_eq!(joining.persona_public_key(), main.persona_public_key());
    let refused = joining.sign_delegation("mere.graphshell", b"any", b"any");
    assert!(refused.is_err(), "it holds no main key");
    let computer = Computer { folder: tempfile::tempdir().unwrap(), custody: joining };
    let persona = persona.as_uuid().as_u128();
    Joined { owner, persona, computer, main, _custodians: [first, second] }
}

#[tokio::test(flavor = "multi_thread")]
async fn a_joined_machine_asks_before_each_remote_search_invitation() {
    let (joined, bob) = (joined(0x7b), Person::new(0x7c));
    let fixture = fixture(joined.persona, "scratch").await;
    let service = search(&fixture, &joined.computer);
    let focus = marsh_wren(&fixture).await;
    service.enable(true).await.unwrap();
    let contact = read_contact(&bob.joined.party());
    joined.owner.was_asked(0);

    joined.owner.will_say(false);
    let refused = service.issue(&focus, &contact).await.unwrap_err();
    assert!(refused.contains("consent-denied"), "{refused}");
    joined.owner.was_asked(1);
    assert!(service.status().await.issued.is_empty(), "a no leaves no invitation");

    joined.owner.will_say(true);
    let first = service.issue(&focus, &contact).await.unwrap();
    joined.owner.was_asked(1);
    joined.owner.will_say(false);
    let again = service.issue(&focus, &contact).await.unwrap();
    let grant = |file: &[u8]| serde_json::from_slice::<serde_json::Value>(file).unwrap()["invitation"]["grant"].clone();
    assert_eq!(grant(&first), grant(&again), "reuse the signed grant, including its expiry");
    assert_eq!(service.status().await.issued.len(), 1);
    joined.owner.was_asked(0);
    let key = service.status().await.issued.remove(0).0;
    service.withdraw(&key).unwrap();
    joined.owner.was_asked(0);
    let refused = service.issue(&focus, &contact).await.unwrap_err();
    assert!(refused.contains("consent-denied"), "{refused}");
    joined.owner.was_asked(1);
    assert!(service.status().await.issued.is_empty());
}

#[tokio::test(flavor = "multi_thread")]
async fn a_joined_machine_asks_once_for_a_coop_invitation_and_not_for_work_under_it() {
    let (joined, bob) = (joined(0x7d), Person::new(0x7e));
    let folder = tempfile::tempdir().unwrap();
    let (fixture, mut door) = coop_door(joined.persona, &joined.computer, folder).await;
    let shared = marsh_wren(&fixture).await.graph.unwrap();
    let mut revision = 0;
    let mut send = |request| ask(&mut door, &mut revision, request);
    let invite = || control::Request::Invite {
        graph: shared,
        guest: coop_contact(&bob.joined),
        write: true,
    };

    joined.owner.will_say(false);
    let refused = send(invite()).unwrap_err();
    assert!(refused.contains("consent-denied"), "{refused}");
    joined.owner.was_asked(1);
    let read = send(control::Request::Read { graph: shared }).unwrap();
    assert!(read.invitation.is_none(), "a no leaves no invitation");

    joined.owner.will_say(true);
    let reply = send(invite()).unwrap();
    joined.owner.was_asked(1);
    assert!(visit(&bob.joined, &reply, |guest| guest.is_ok()).await);
    let again = send(invite()).unwrap();
    assert_eq!(again.invitation, reply.invitation, "the one still valid");
    assert!(visit(&bob.joined, &again, |guest| guest.is_ok()).await);
    joined.owner.was_asked(0);
    joined.owner.will_say(false);
    let end = || control::Request::Revoke { graph: shared };
    let refused = send(end()).unwrap_err();
    assert!(refused.contains("consent-denied"), "{refused}");
    joined.owner.was_asked(1);
    assert_eq!(send(invite()).unwrap().invitation, reply.invitation);
    assert!(visit(&bob.joined, &reply, |guest| guest.is_ok()).await);
    joined.owner.was_asked(0);

    joined.owner.will_say(true);
    send(end()).unwrap();
    joined.owner.was_asked(1);
    assert!(visit(&bob.joined, &reply, |guest| guest.is_err()).await);
    joined.owner.was_asked(0);

    send(invite()).unwrap();
    joined.owner.was_asked(1);
}

#[tokio::test(flavor = "multi_thread")]
async fn replacing_an_expired_coop_grant_for_the_same_guest_asks_only_for_the_new_one() {
    use crate::resident_mere_coop_identity::{OwnerIdentity, wallet_root};
    use incipit_session::{IncipitSession, IncipitSessions};
    let (joined, bob) = (joined(0x68), Person::new(0x69));
    let backend = muniment::MemoryBackend::new();
    let sessions = crate::MereSessions::new(backend.clone());
    let mut graph = sessions.begin(pandect::Author::person("fixture"), None);
    graph.flush(std::time::SystemTime::now()).await.unwrap();
    let id = graph.id();
    let custody = &joined.computer.custody;
    let wallet = wallet_root(custody.as_ref(), joined.computer.wallet());
    let signer = OwnerIdentity::bind(custody.clone(), wallet, id).unwrap();
    let root = signer.master_public_key().to_bytes();
    let mut owner = coop::Owner::open(backend, id, root).await.unwrap();
    let guest = coop_contact(&bob.joined);
    let expires = coop::now_ms() + 1500;
    let first = owner.invite(&signer, guest.clone(), true, expires).await.unwrap();
    joined.owner.was_asked(1);
    while coop::now_ms() <= expires {
        tokio::time::sleep(std::time::Duration::from_millis(25)).await;
    }
    joined.owner.will_say(false);
    assert!(owner.invite(&signer, guest.clone(), true, coop::now_ms() + 60_000).await.is_err());
    joined.owner.was_asked(1);
    assert!(owner.guest_data(guest.peer()).is_err());
    joined.owner.will_say(true);
    let next = owner.invite(&signer, guest.clone(), true, coop::now_ms() + 60_000).await.unwrap();
    joined.owner.was_asked(1);
    assert_ne!(first.grant, next.grant);
    let same = owner.invite(&signer, guest, true, coop::now_ms() + 70_000).await.unwrap();
    assert_eq!(same, next);
    joined.owner.was_asked(0);
}

mod reading;
