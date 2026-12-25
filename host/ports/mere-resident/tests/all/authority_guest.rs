use eidetic::pack::{PackHeader, Part, SignedPack, WASM_COMPONENT};
use mere_resident::authority_guest::{
    AuthorityReview, GuestStore, POWER, Pin, PinAgreement, ReviewError, component_hash,
};
use mere_resident::domain_registry::{Authority, DomainRegistry, PENDING};
use ostiary::app_admission::AppId;
use personae::{IdentityProvider, InMemoryProvider, PersonaId};
use uuid::Uuid;

fn persona() -> PersonaId {
    PersonaId::from_uuid(Uuid::from_u128(0x7033_6775_6573))
}

fn component() -> Vec<u8> {
    let path = concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../../crates/script/authority-host/guest/target/wasm32-wasip2/release/authority_fixture_guest.wasm"
    );
    std::fs::read(path).unwrap_or_else(|error| {
        panic!("fixture guest missing ({error}); build authority-host with test-support (its build.rs builds the guest)")
    })
}

fn pack(seed: u8, component: &[u8], scopes: &[&str]) -> (Vec<u8>, String) {
    let author = InMemoryProvider::from_seed([seed; 32]);
    let mut header = PackHeader::participant("https://example.test/packs/fixture", "1.0.0", "MIT", "fixture-authority");
    header.scopes = scopes.iter().map(|s| s.to_string()).collect();
    header.parts = vec![Part::of("fixture.wasm", WASM_COMPONENT, "application/wasm", component)];
    let bytes = SignedPack::seal(&header, author.master_keypair()).unwrap();
    let hash = eidetic::Hash::of(&header.to_canonical().unwrap()).to_hex();
    (bytes, hash)
}

fn review(seed: u8) -> AuthorityReview {
    let component = component();
    let (bytes, hash) = pack(seed, &component, &[POWER]);
    AuthorityReview::prepare(&bytes, &hash, &component).unwrap()
}

fn graph_titled(title: &str) -> kernel::graph::Graph {
    let mut graph = kernel::graph::Graph::new();
    let key = kernel::graph::apply::add_node(
        &mut graph,
        None,
        "https://example.test/".into(),
        kernel::geometry::PortablePoint::new(0.0, 0.0),
    );
    kernel::graph::apply::apply_graph_delta(
        &mut graph,
        kernel::graph::apply::GraphDelta::SetNodeTitle { key, title: title.into() },
    );
    graph
}

fn approved() -> (tempfile::TempDir, GuestStore, Pin) {
    let root = tempfile::tempdir().unwrap();
    let store = GuestStore::at(root.path(), persona());
    let pin = review(1).approve(&store, AppId::new("fixture-app"), false).unwrap();
    (root, store, pin)
}

fn only(store: &GuestStore) -> mere_resident::domain_registry::DomainRegistration {
    let mut registrations = store.registrations();
    assert_eq!(registrations.len(), 1);
    registrations.remove(0)
}

#[test]
fn review_names_what_the_owner_decides_and_grants_nothing() {
    let review = review(1);
    assert_eq!(review.domain, "fixture");
    assert_eq!(review.version, "v1");
    assert_eq!(review.graph_format, authority_host::GRAPH_SNAPSHOT_AND_FACETS);
    assert!(review.admission);
    assert!(review.causal_history);
    assert_eq!(review.author.len(), 64);
    assert_eq!(review.component, component_hash(&component()));
    let root = tempfile::tempdir().unwrap();
    let store = GuestStore::at(root.path(), persona());
    assert!(store.pins().is_empty() && store.registrations().is_empty(), "review installs nothing");
}

#[test]
fn review_refuses_a_pack_that_does_not_verify_or_asks_for_more() {
    let component = component();
    let (bytes, hash) = pack(1, &component, &[POWER]);
    assert!(matches!(
        AuthorityReview::prepare(&bytes, "00", &component),
        Err(ReviewError::Pack(_))
    ));
    let mut tampered = bytes.clone();
    let at = tampered.windows(10).position(|w| w == b"fixture-au").unwrap();
    tampered[at] = b'F';
    assert!(matches!(
        AuthorityReview::prepare(&tampered, &hash, &component),
        Err(ReviewError::Pack(message)) if message.contains("signature failed")
    ), "a pack changed after signing");
    assert!(matches!(
        AuthorityReview::prepare(&bytes, &hash, b"another component"),
        Err(ReviewError::Pack(_))
    ));
    for scopes in [vec![], vec!["power:navigate"], vec![POWER, "power:navigate"]] {
        let (bytes, hash) = pack(1, &component, &scopes);
        assert!(matches!(
            AuthorityReview::prepare(&bytes, &hash, &component),
            Err(ReviewError::Scope(_))
        ), "{scopes:?}");
    }
}

#[test]
fn an_approved_guest_is_registered_as_a_guest_authority_and_decides_candidates() {
    let (_root, store, pin) = approved();
    assert_eq!(pin.domain, "fixture");
    let registration = only(&store);
    assert!(pin.causal_history && registration.causal_history());
    assert_eq!(registration.domain, "fixture");
    assert_eq!(registration.owner.as_str(), "fixture-app");
    assert_eq!(registration.authority.kind(), "guest");
    let Authority::Guest(guest) = &registration.authority else { unreachable!() };
    let runtime = guest.runtime().expect("loaded");
    assert!(runtime.validate(&graph_titled("Allowed")).is_ok());
    assert_eq!(
        runtime.validate(&graph_titled("Forbidden")).unwrap_err(),
        "fixture forbids the complete candidate"
    );
    let holding = |iris: &[&str]| {
        let mut graph = kernel::graph::Graph::new();
        for iri in iris {
            mere_records::put_bare(&mut graph, iri).unwrap();
        }
        graph
    };
    let (none, one) = (holding(&[]), holding(&["item/a"]));
    let (both, lone) = (holding(&["item/a", "item/b?a"]), holding(&["item/b?a"]));
    assert_eq!(runtime.validate_from(None, &both), Ok(()));
    assert_eq!(runtime.validate_from(Some(&one), &both), Ok(()));
    let refused = Err("item/b?a needs item/a".to_owned());
    assert_eq!(runtime.validate_from(None, &lone), refused);
    assert_eq!(runtime.validate_from(Some(&none), &lone), refused);
    let page = graph_titled("Forbidden");
    let whole = Err("fixture forbids the complete candidate".to_owned());
    assert_eq!(runtime.validate_from(None, &page), whole, "a page is judged whole");
    assert!(runtime.admit(&graph_titled("a"), &graph_titled("b")).is_ok());
    assert_eq!(
        runtime.admit(&graph_titled("a"), &graph_titled("Forbidden")).unwrap_err(),
        "fixture forbids the transition"
    );
    let stats = runtime.stats();
    assert_eq!((stats.calls, stats.refused, stats.trapped), (9, 5, 0));
    assert!(stats.max_fuel > 0 && stats.encode > std::time::Duration::ZERO);
    let registry = DomainRegistry::resident_defaults(persona(), &store).unwrap();
    assert_eq!(registry.domains(), ["fixture", "notes", "personal-facts", "projects"]);
}

#[test]
fn the_owner_sets_a_domains_fuel_per_call() {
    let (_root, store, pin) = approved();
    assert_eq!(pin.fuel, None);
    let budget = |store: &GuestStore| {
        let registration = only(store);
        let Authority::Guest(guest) = &registration.authority else { unreachable!() };
        guest.runtime().expect("loaded").budget()
    };
    assert_eq!(budget(&store), authority_host::Budget::default());
    assert_eq!(store.set_fuel("fixture", Some(60_000_000_000)).unwrap().fuel, Some(60_000_000_000));
    assert_eq!(budget(&store).fuel, 60_000_000_000);
    review(1).approve(&store, AppId::new("fixture-app"), false).unwrap();
    assert_eq!(store.pin("fixture").unwrap().fuel, Some(60_000_000_000));
    for fuel in [authority_host::Budget::MIN_FUEL - 1, authority_host::Budget::MAX_FUEL + 1] {
        assert!(matches!(store.set_fuel("fixture", Some(fuel)), Err(ReviewError::Store(_))), "{fuel}");
    }
    assert_eq!(store.pin("fixture").unwrap().fuel, Some(60_000_000_000));
    assert!(store.set_fuel("elsewhere", Some(60_000_000_000)).is_err());
    store.set_fuel("fixture", None).unwrap();
    assert_eq!(budget(&store), authority_host::Budget::default());
}

#[test]
fn the_domain_is_bound_to_the_first_authors_key() {
    let (_root, store, pin) = approved();
    let other = review(2);
    let offered = other.author.clone();
    assert_eq!(
        other.approve(&store, AppId::new("fixture-app"), false).unwrap_err(),
        ReviewError::AuthorMismatch { domain: "fixture".into(), bound: pin.author.clone(), offered },
    );
    assert_eq!(store.pin("fixture").unwrap(), pin, "a refused review changes nothing");
    review(1).approve(&store, AppId::new("fixture-app"), false).unwrap();
    let rebound = review(2).approve(&store, AppId::new("fixture-app"), true).unwrap();
    assert_ne!(rebound.author, pin.author);
    assert_eq!(rebound.compare(&pin), PinAgreement::AuthorDiffers);
    let mut moved = pin.clone();
    moved.component = "00".repeat(32);
    assert_eq!(pin.compare(&moved), PinAgreement::ComponentDiffers);
    assert_eq!(pin.compare(&pin.clone()), PinAgreement::Agree);
}

#[test]
fn an_approval_stored_before_the_pack_format_changed_still_agrees() {
    let (_root, store, pin) = approved();
    let stored = format!(
        r#"{{"domain":"fixture","author":"{}","component":"{}","version":"v1","owner":"fixture-app","revoked":false,"causal_history":true}}"#,
        review(1).author,
        component_hash(&component()).iter().map(|b| format!("{b:02x}")).collect::<String>(),
    );
    let stored: Pin = serde_json::from_str(&stored).unwrap();
    assert_eq!(stored.compare(&pin), PinAgreement::Agree);
    assert_eq!(store.pin("fixture").unwrap(), stored);
}

fn refusal_of(registration: &mere_resident::domain_registry::DomainRegistration) -> String {
    let Authority::Guest(guest) = &registration.authority else { panic!("a guest authority") };
    assert!(guest.runtime().is_none());
    registration.validate(&kernel::graph::Graph::new()).unwrap_err()
}

#[test]
fn a_guest_that_goes_absent_refuses_every_candidate_as_pending() {
    let (_root, store, _) = approved();
    store.revoke("fixture").unwrap();
    assert!(store.pin("fixture").unwrap().revoked);
    let text = refusal_of(&only(&store));
    assert!(text.starts_with(&format!("{PENDING} for fixture")) && text.contains("revoked"), "{text}");

    let (root, store, _) = approved();
    std::fs::remove_file(root.path().join("authority-guests").join(persona().as_uuid().to_string()).join("fixture/component.wasm")).unwrap();
    let text = refusal_of(&only(&store));
    assert!(text.starts_with(&format!("{PENDING} for fixture")), "{text}");

    let (root, store, _) = approved();
    let path = root.path().join("authority-guests").join(persona().as_uuid().to_string()).join("fixture/component.wasm");
    let mut bytes = std::fs::read(&path).unwrap();
    let last = bytes.len() - 1;
    bytes[last] ^= 0xff;
    std::fs::write(&path, bytes).unwrap();
    let text = refusal_of(&only(&store));
    assert!(text.starts_with(&format!("{PENDING} for fixture")), "{text}");

    let (root, store, _) = approved();
    let swapped = component();
    let (other_pack, _) = pack(9, &swapped, &[POWER]);
    std::fs::write(
        root.path().join("authority-guests").join(persona().as_uuid().to_string()).join("fixture/pack.cbor"),
        other_pack,
    )
    .unwrap();
    let text = refusal_of(&only(&store));
    assert!(text.starts_with(&format!("{PENDING} for fixture")) && text.contains("bound to author"), "{text}");
}

#[test]
fn a_guest_cannot_take_a_domain_mere_registers_itself() {
    let (root, store, pin) = approved();
    let base = root.path().join("authority-guests").join(persona().as_uuid().to_string());
    std::fs::rename(base.join("fixture"), base.join("personal-facts")).unwrap();
    let mut forged = pin;
    forged.domain = "personal-facts".into();
    std::fs::write(base.join("personal-facts/pin.json"), serde_json::to_vec(&forged).unwrap()).unwrap();
    let registration = only(&store);
    assert_eq!(registration.domain, "personal-facts");
    assert!(refusal_of(&registration).starts_with(&format!("{PENDING} for personal-facts")));
    assert!(DomainRegistry::resident_defaults(persona(), &store).is_err());
}
