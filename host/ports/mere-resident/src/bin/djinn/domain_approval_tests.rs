use super::DomainRequest;
use eidetic::pack::{PackHeader, Part, SignedPack, WASM_COMPONENT};
use mere_resident::authority_guest::{GuestStore, POWER};
use personae::{IdentityProvider, InMemoryProvider, PersonaId};
use std::path::Path;

fn asked(arguments: &[&str]) -> Result<Option<DomainRequest>, String> {
    let mut request = DomainRequest::default();
    let mut argv = arguments.iter().map(|argument| argument.to_string());
    while let Some(flag) = argv.next() {
        assert!(request.take(&flag, &mut argv)?, "{flag}");
    }
    request.checked()
}

fn component() -> Vec<u8> {
    let path = concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../../crates/script/authority-host/guest/target/wasm32-wasip2/release/authority_fixture_guest.wasm"
    );
    std::fs::read(path).expect("build authority-host with test-support first")
}

fn signed(dir: &Path, seed: u8) -> [String; 3] {
    let component = component();
    let author = InMemoryProvider::from_seed([seed; 32]);
    let id = "https://example.test/packs/fixture";
    let mut header = PackHeader::participant(id, "1.0.0", "MIT", "fixture-authority");
    header.scopes = vec![POWER.into()];
    let part = Part::of(
        "fixture.wasm",
        WASM_COMPONENT,
        "application/wasm",
        &component,
    );
    header.parts = vec![part];
    let bytes = SignedPack::seal(&header, author.master_keypair()).unwrap();
    let address = SignedPack::open(&bytes).unwrap().address.to_hex();
    let (pack, wasm) = (dir.join(format!("{seed}.pack")), dir.join("fixture.wasm"));
    std::fs::write(&pack, bytes).unwrap();
    std::fs::write(&wasm, component).unwrap();
    let shown = |path: &Path| path.to_str().unwrap().to_owned();
    [shown(&pack), address, shown(&wasm)]
}

fn approve(
    store: &GuestStore,
    [pack, address, wasm]: &[String; 3],
    extra: &[&str],
) -> Result<String, String> {
    let mut arguments = vec![
        "--approve-domain",
        pack,
        "--pack-address",
        address,
        "--domain-component",
        wasm,
        "--domain-owner",
        "fixture-app",
    ];
    arguments.extend(extra);
    asked(&arguments)?.unwrap().apply(store)
}

#[test]
fn a_signed_validator_is_approved_listed_and_revoked() {
    let root = tempfile::tempdir().unwrap();
    let store = GuestStore::at(root.path(), PersonaId::from_uuid(uuid::Uuid::from_u128(7)));
    let first = signed(root.path(), 1);
    let said = approve(&store, &first, &[]).unwrap();
    assert!(
        said.starts_with("fixture v1 is approved for fixture-app"),
        "{said}"
    );
    assert_eq!(store.registrations().len(), 1);

    let other = signed(root.path(), 2);
    let bound = store.pin("fixture");
    approve(&store, &other, &[]).unwrap_err();
    assert_eq!(store.pin("fixture"), bound);
    approve(&store, &other, &["--new-domain-author"]).unwrap();
    assert_ne!(store.pin("fixture"), bound);

    let list = || {
        asked(&["--approved-domains"])
            .unwrap()
            .unwrap()
            .apply(&store)
            .unwrap()
    };
    assert!(list().contains("fixture v1 approved"));
    asked(&["--revoke-domain", "fixture"])
        .unwrap()
        .unwrap()
        .apply(&store)
        .unwrap();
    assert!(list().contains("fixture v1 revoked"));
}

#[test]
fn an_altered_pack_or_a_half_given_request_approves_nothing() {
    let root = tempfile::tempdir().unwrap();
    let store = GuestStore::at(root.path(), PersonaId::from_uuid(uuid::Uuid::from_u128(7)));
    let mut wrong = signed(root.path(), 1);
    wrong[1] = "0".repeat(64);
    approve(&store, &wrong, &[]).unwrap_err();
    let pack = ["--approve-domain", wrong[0].as_str()];
    asked(&pack).unwrap().unwrap().apply(&store).unwrap_err();
    assert!(store.pins().is_empty());
    assert!(asked(&[]).unwrap().is_none());
    assert!(asked(&["--domain-owner", "fixture-app"]).is_err());
    assert!(asked(&["--approved-domains", "--revoke-domain", "fixture"]).is_err());
}
