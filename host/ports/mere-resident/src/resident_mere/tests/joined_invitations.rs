//! Invitations from and to a machine whose own custody holds no main key.
use super::*;
use crate::remote_search::{self, RemoteSearch};
use crate::resident_mere_coop_identity::ResidentParty;
use crate::test_custody::{enroll_second, list_without, seat_under, start_wallet};
use castellan::custody::{IdentityVault, InMemoryStorage, Profile};
use dramatis_resident::custody_host::ResidentCustody;
use graphshell_host::coop::{self, control, network};
use graphshell_host::invitation::Contact;
use mere_overmap::owner_window::Focus;
use pandect::SessionId;
use personae::{Ed25519Keypair, IdentityProvider, ProfileId};

mod asked;

struct Computer {
    folder: tempfile::TempDir,
    custody: Arc<dyn ResidentCustody>,
}

/// One person: a computer with the main key, and one that joined.
struct Person {
    /// Signs their list of machines.
    key: Ed25519Keypair,
    persona: PersonaId,
    main: Computer,
    joined: Computer,
}

fn computer(folder: tempfile::TempDir, profile: Profile) -> Computer {
    let custody = Arc::new(castellan::authority::PersonaeHost::new(
        IdentityVault::with_profile(InMemoryStorage::new(), profile),
        Some(folder.path().to_path_buf()),
        dramatis::view::VaultProtectionView::Ephemeral,
    ));
    custody.name_device(Some("fixture".into()));
    Computer { folder, custody }
}

impl Computer {
    fn wallet(&self) -> &std::path::Path {
        self.folder.path()
    }
    fn hears(&self, list: &str) {
        self.custody.take_persona_document(self.wallet(), list).unwrap();
    }
    fn party(&self) -> ResidentParty {
        ResidentParty::new(self.custody.clone(), self.wallet().into())
    }
    fn owner(&self) -> CoopOwner {
        (self.custody.clone(), self.wallet().into())
    }
}

impl Person {
    fn new(seed: u8) -> Self {
        Self::signing_with(seed, None)
    }
    /// Someone whose persona has recovery words, so another key signs for it.
    fn with_words(seed: u8) -> Self {
        Self::signing_with(seed, Some([seed ^ 0xff; 32]))
    }
    fn signing_with(seed: u8, root: Option<[u8; 32]>) -> Self {
        let named = Ed25519Keypair::from_seed([seed; 32]);
        let key = Ed25519Keypair::from_seed(root.unwrap_or([seed; 32]));
        let id = || ProfileId("joined-fixture".into());
        let start = || {
            let folder = tempfile::tempdir().unwrap();
            start_wallet(folder.path(), [seed; 32], "fixture").unwrap();
            let mut holding = Profile::new(id(), "Fixture", Ed25519Keypair::from_seed([seed; 32]));
            if let Some(root) = root {
                let root = Ed25519Keypair::from_seed(root);
                holding.master = seat_under(folder.path(), &named, root).unwrap();
            }
            computer(folder, holding)
        };
        let (main, enrolling) = (start(), start());
        let both = [&main, &enrolling].map(|computer| (&computer.custody, computer.wallet()));
        enroll_second(&key, both, [0x5a; 32]).unwrap();
        let only_named = Profile::elsewhere(id(), "Fixture", named.public_key());
        let joined = computer(enrolling.folder, only_named);
        assert!(joined.custody.sign_delegation("any", b"any", b"any").is_err());
        assert!(joined.custody.derive_keypair(b"any").is_err());
        let persona = PersonaId::for_master(&named.public_key().to_bytes());
        Self { key, persona, main, joined }
    }
    fn root(&self) -> [u8; 32] {
        self.key.public_key().to_bytes()
    }
    fn id(&self) -> u128 {
        self.persona.as_uuid().as_u128()
    }
    /// A newer list of their machines, without the one that joined.
    fn list_without_joined(&self) -> String {
        let at = |computer: &Computer| computer.custody.documents(computer.wallet(), None).unwrap();
        let tag = at(&self.joined).tag.unwrap();
        list_without(&self.key, &at(&self.main).persona.unwrap(), &tag).unwrap()
    }
}

#[test]
fn a_different_signing_root_does_not_rename_the_same_personas_vault() {
    let vault = |seed, root| {
        let held = Person::signing_with(seed, Some([root; 32]));
        let custody = crate::reservoir_custody::ReservoirCustody::new(
            held.main.custody.clone(), held.main.wallet().into(), held.persona,
        );
        custody.vault_id().unwrap()
    };
    assert_eq!(vault(0x41, 0x42), vault(0x41, 0x43));
    assert_ne!(vault(0x41, 0x42), vault(0x44, 0x42));
}

fn search(fixture: &Fixture, computer: &Computer) -> Arc<RemoteSearch> {
    RemoteSearch::new(
        fixture.routes.clone(),
        fixture.reservoir.weak_reader(),
        computer.custody.clone(),
        fixture.root(),
        transport::BindIps::LOOPBACK,
    )
}

/// Writes one record, and gives its graph.
async fn marsh_wren(fixture: &Fixture) -> Focus {
    let mut writer = fixture.attach("knot-editor").await;
    let shown = graph(&mut writer);
    let edits = apply(&shown, vec![node(1), retitle(1, "Marsh wren")]);
    assert_eq!(writer.invoke(edits).unwrap(), IntentResult::Accepted);
    let row = fixture.reservoir.meres().await.unwrap().remove(0);
    let saved = fixture.routes.owner_saved_graph(&row, None).await.unwrap();
    Focus {
        domain: Some(row.domain.clone()),
        mere_id: Some(row.id),
        graph: saved.selected,
    }
}

fn issuer(file: &[u8]) -> [u8; 32] {
    let held: serde_json::Value = serde_json::from_slice(file).unwrap();
    let invitation = held["invitation"].clone();
    serde_json::from_value::<coop::Invitation>(invitation).unwrap().issuer()
}

fn read_contact(party: &ResidentParty) -> Vec<u8> {
    serde_json::to_vec(&Contact::create(party, &remote_search::TERMS).unwrap()).unwrap()
}

#[tokio::test(flavor = "multi_thread")]
async fn remote_search_takes_joined_machines_and_refuses_removed_ones() {
    search_between(Person::new(0x71), Person::with_words(0x72)).await;
}

#[tokio::test(flavor = "multi_thread")]
async fn a_joined_machine_of_a_persona_with_words_invites_to_remote_search() {
    search_between(Person::with_words(0x77), Person::new(0x78)).await;
}

async fn search_between(alice: Person, bob: Person) {
    let from_joined = fixture(alice.id(), "scratch").await;
    let from_main = fixture(alice.id(), "scratch").await;
    let reading = fixture(bob.id(), "scratch").await;
    let (joined, main) = (search(&from_joined, &alice.joined), search(&from_main, &alice.main));
    let reader = search(&reading, &bob.joined);
    let (focus, at_main) = (marsh_wren(&from_joined).await, marsh_wren(&from_main).await);
    joined.enable(true).await.unwrap();
    main.enable(true).await.unwrap();
    let contact = reader.contact().unwrap();

    // Both of Alice's machines invite Bob's joined one.
    let file = joined.issue(&focus, &contact).await.unwrap();
    let old = main.issue(&at_main, &contact).await.unwrap();
    assert_ne!(issuer(&file), alice.root(), "signed with the machine's own key");
    assert_eq!(issuer(&old), alice.root(), "the main machine signs as before");
    let mut swapped: serde_json::Value = serde_json::from_slice(&file).unwrap();
    let main_file: serde_json::Value = serde_json::from_slice(&old).unwrap();
    swapped["invitation"]["owner"] = main_file["invitation"]["owner"].clone();
    let refused = reader.import(&serde_json::to_vec(&swapped).unwrap()).unwrap_err();
    assert!(refused.contains("does not bind"), "another machine's key: {refused}");
    reader.import(&file).unwrap();
    let key = reader.status().await.sources.remove(0).0;
    let found = reader.search(&key, "wren".into()).await.unwrap();
    assert_eq!(found[0].title, "Marsh wren");

    // A newer list reaches Bob with the same grant, before the removed machine hears.
    reader.import(&old).unwrap();
    let without = alice.list_without_joined();
    alice.main.hears(&without);
    let newer = main.issue(&at_main, &contact).await.unwrap();
    assert!(joined.issue(&focus, &contact).await.is_ok(), "it has not heard");
    let grant = |file: &[u8]| serde_json::from_slice::<serde_json::Value>(file).unwrap()["invitation"]["grant"].clone();
    assert_eq!(grant(&newer), grant(&old), "the new list needs no new grant");
    reader.import(&newer).unwrap();
    reader.import(&old).unwrap(); // replay cannot roll the newer list back
    let refused = reader.verify(&key).await.unwrap_err();
    assert!(refused.contains("no longer on its owner's list"), "{refused}");
    assert!(reader.import(&file).is_err());
    let sources = reader.status().await.sources;
    assert_eq!(sources.len(), 1);
    let main_key = sources[0].0.clone();
    reader.verify(&main_key).await.unwrap();

    alice.joined.hears(&without);
    assert!(joined.issue(&focus, &contact).await.is_err());
    assert!(joined.status().await.issued.is_empty());

    // Alice hears that Bob's machine is gone from the contact of his other one.
    let without = bob.list_without_joined();
    bob.main.hears(&without);
    main.issue(&at_main, &read_contact(&bob.main.party())).await.unwrap();
    assert!(reader.verify(&main_key).await.is_err());
    assert!(main.issue(&at_main, &contact).await.is_err());
    bob.joined.hears(&without);
    assert!(reader.contact().is_err());
}

fn ask(
    door: &mut ResidentEndpointSession,
    revision: &mut u64,
    request: control::Request,
) -> Result<control::Reply, String> {
    let offer = door.describe().projections.remove(0).request;
    let answered = door.invoke(IntentInvocation {
        session: offer.session.clone(),
        target: InstanceId(0),
        observed_epoch: SceneEpoch(1),
        observed_revision: Revision(*revision),
        intent: control::INTENT.into(),
        payload: chirograph::wire::encode(&request).unwrap(),
    });
    match answered.unwrap() {
        IntentResult::Accepted => *revision += 1,
        IntentResult::Rejected { reason } => return Err(reason),
        other => panic!("unexpected answer: {other:?}"),
    }
    let shown = door.snapshot(offer.clone()).unwrap();
    let resource = shown.presentation.offers.values().flatten().next().unwrap().resource;
    let session = offer.session;
    let held = door.resource(ResourceRequest { session, resource }).unwrap();
    let card: chirograph::PortableCardV1 = serde_json::from_slice(&held.bytes).unwrap();
    Ok(serde_json::from_str(&card.values[0].value).unwrap())
}

async fn coop_door(
    persona: u128,
    computer: &Computer,
    folder: tempfile::TempDir,
) -> (Fixture, ResidentEndpointSession) {
    let handlers = HandlerRegistry::default();
    let at = (folder, computer.owner());
    let fixture = fixture_owned(persona, "scratch", None, None, handlers, None, at).await;
    let open = |catalog: &mut ResidentEndpointCatalog| {
        catalog.open("coop/scratch", &context("graphshell"))
    };
    let door = fixture.catalog.update(open).await.unwrap();
    (fixture, door)
}

fn coop_contact(computer: &Computer) -> Contact {
    Contact::create(&computer.party(), &coop::TERMS).unwrap()
}

/// Connects as a guest does, from its own thread and runtime.
async fn visit<T: Send + 'static>(
    guest: &Computer,
    reply: &control::Reply,
    then: impl FnOnce(Result<network::Guest, String>) -> T + Send + 'static,
) -> T {
    let (party, card) = (guest.party(), reply.contact.clone());
    let invitation = reply.invitation.clone().unwrap();
    let visit = move || {
        let runtime = tokio::runtime::Runtime::new().unwrap();
        then(network::Guest::connect(&runtime, &party, invitation, card))
    };
    tokio::task::spawn_blocking(visit).await.unwrap()
}

#[tokio::test(flavor = "multi_thread")]
async fn coop_takes_joined_machines_and_stops_for_removed_ones() {
    coop_between(Person::new(0x73), Person::with_words(0x74)).await;
}

#[tokio::test(flavor = "multi_thread")]
async fn a_joined_machine_of_a_persona_with_words_invites_to_coop() {
    coop_between(Person::with_words(0x79), Person::new(0x7a)).await;
}

async fn coop_between(alice: Person, bob: Person) {
    let folder = tempfile::tempdir().unwrap();
    let (fixture, mut door) = coop_door(alice.id(), &alice.joined, folder).await;
    let shared = marsh_wren(&fixture).await.graph.unwrap();
    let mut revision = 0;
    let invite = || control::Request::Invite {
        graph: shared,
        guest: coop_contact(&bob.joined),
        write: true,
    };
    let reply = ask(&mut door, &mut revision, invite()).unwrap();
    assert_ne!(reply.invitation.as_ref().unwrap().issuer(), alice.root());
    let title = visit(&bob.joined, &reply, |guest| {
        guest.unwrap().data.unwrap().nodes[0].title.clone()
    });
    assert_eq!(title.await, "Marsh wren");

    // It can end an invitation it signed, still knows that after a restart, and can give another.
    ask(&mut door, &mut revision, control::Request::Revoke { graph: shared }).unwrap();
    assert!(visit(&bob.joined, &reply, |guest| guest.is_err()).await);
    drop(door);
    let Fixture { _root: folder, reservoir, catalog, grants, routes, retained_host, .. } = fixture;
    drop((reservoir, catalog, grants, routes, retained_host));
    let (_fixture, mut door) = coop_door(alice.id(), &alice.joined, folder).await;
    let mut revision = 0;
    let read = ask(&mut door, &mut revision, control::Request::Read { graph: shared }).unwrap();
    assert_eq!(read.invitation, reply.invitation);
    assert!(visit(&bob.joined, &read, |guest| guest.is_err()).await);
    let again = ask(&mut door, &mut revision, invite()).unwrap();
    assert!(visit(&bob.joined, &again, |guest| guest.is_ok()).await);

    // Once its own custody hears, it serves nobody and invites nobody.
    alice.joined.hears(&alice.list_without_joined());
    let refused = visit(&bob.joined, &again, |guest| guest.err().unwrap()).await;
    assert!(refused.contains("refused"), "{refused}");
    assert!(ask(&mut door, &mut revision, invite()).is_err());
}

#[tokio::test(flavor = "multi_thread")]
async fn a_removed_guest_machine_stops_using_a_coop_invitation() {
    let (alice, bob) = (Person::new(0x75), Person::new(0x76));
    let folder = tempfile::tempdir().unwrap();
    let (fixture, mut door) = coop_door(alice.id(), &alice.main, folder).await;
    let shared = marsh_wren(&fixture).await.graph.unwrap();
    let guest = coop_contact(&bob.joined);
    let invite = control::Request::Invite { graph: shared, guest, write: false };
    let reply = ask(&mut door, &mut 0, invite).unwrap();
    assert_eq!(reply.invitation.as_ref().unwrap().issuer(), alice.root());
    assert!(visit(&bob.joined, &reply, |guest| guest.is_ok()).await);
    bob.joined.hears(&bob.list_without_joined());
    let refused = visit(&bob.joined, &reply, |guest| guest.err().unwrap()).await;
    assert!(refused.contains("device-not-listed"), "{refused}");
    assert!(Contact::create(&bob.joined.party(), &coop::TERMS).is_err());
}
