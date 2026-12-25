//! The list kept by a real Djinn, whose validator is this domain's own.

use std::path::Path;
use std::process::Command;

use community_records::{Community, Seen};
use domain_store::{Attached, Embedded, SESSION, SessionDomain};
use eidetic::pack::{PackHeader, Part, SignedPack, WASM_COMPONENT};
use kernel::graph::{Graph, difference::difference};
use mere_resident::authority_guest::{AuthorityReview, GuestStore, POWER};
use mere_resident::embedded_reservoir::{ReservoirAttachment, ReservoirAttachmentOptions};
use mere_resident::test_custody;
use ostiary::app_admission::AppId;
use ostiary::declaration::NamePattern;
use personae::{InMemoryProvider, PersonaId};

use super::*;

const APP: &str = "communities-test";
const GUEST: &str = "communities-authority";

fn declared() -> AppDeclaration {
    AppDeclaration {
        routes: ["reservoir", "mere/communities"]
            .map(NamePattern::exact)
            .into(),
        ..Default::default()
    }
}

fn component() -> Vec<u8> {
    let guest = Path::new(env!("CARGO_MANIFEST_DIR")).join("authority-guest");
    let mut cargo = Command::new("cargo");
    cargo
        .current_dir(&guest)
        .args(["build", "--release", "--target", "wasm32-wasip2"]);
    for (key, _) in std::env::vars() {
        let kept = ["CARGO_HOME", "CARGO_BUILD_JOBS"].contains(&key.as_str());
        let set = ["CARGO", "RUSTC", "RUSTUP", "RUSTFLAGS", "RUSTDOCFLAGS"];
        if !kept && set.iter().any(|prefix| key.starts_with(prefix)) {
            cargo.env_remove(key);
        }
    }
    let target = guest.join("target");
    cargo.env("CARGO_TARGET_DIR", &target);
    assert!(cargo.status().unwrap().success(), "the guest did not build");
    let built = "wasm32-wasip2/release/community_authority_guest.wasm";
    std::fs::read(target.join(built)).unwrap()
}

fn install(shared_root: &Path, persona: PersonaId) {
    let component = component();
    let author = InMemoryProvider::from_seed([0x58; 32]);
    let id = format!("https://example.test/packs/{GUEST}");
    let mut header = PackHeader::participant(&id, "1.0.0", "MPL-2.0", GUEST);
    header.scopes = vec![POWER.into()];
    header.parts = vec![Part::of(
        &format!("{GUEST}.wasm"),
        WASM_COMPONENT,
        "application/wasm",
        &component,
    )];
    let pack = SignedPack::seal(&header, author.master_keypair()).unwrap();
    let hash = SignedPack::open(&pack).unwrap().address.to_hex();
    let review = AuthorityReview::prepare(&pack, &hash, &component).unwrap();
    assert_eq!(review.domain, DOMAIN);
    let store = GuestStore::at(shared_root, persona);
    review.approve(&store, AppId::new(APP), false).unwrap();
}

fn begun(mere: &Attached, name: &str) -> Result<(), String> {
    let belonging = Belonging {
        moot: Moot([4; 32]),
        community: Community {
            founder: None,
            chosen: Chosen::Joined,
            at_ms: 1,
        },
        seen: Some(Seen {
            name: name.into(),
            standing: WRITES,
            roles: Vec::new(),
            at_ms: 1,
        }),
        place: None,
    };
    let mut records = Records::default();
    belonging.put(&mut records).unwrap();
    let mut graph = Graph::new();
    VOCABULARY.write(&mut graph, &records).unwrap();
    mere.begin(difference(&Graph::new(), &graph).edits)
        .map(drop)
}

#[test]
fn djinn_keeps_the_list_and_refuses_one_its_rules_do_not_allow() {
    let root = tempfile::tempdir().unwrap();
    let label = root.path().file_name().unwrap().to_string_lossy();
    let label = label.replace('.', "-");
    let endpoint = if cfg!(windows) {
        format!(r"\\.\pipe\communities-{label}")
    } else {
        format!("/tmp/communities-{label}.sock")
    };
    let shared_root = root.path().join("shared");
    std::fs::create_dir_all(&shared_root).unwrap();
    let persona = test_custody::start_wallet(&shared_root, ROOT, "desk").unwrap();
    install(&shared_root, persona);
    let options = ReservoirAttachmentOptions {
        endpoint: endpoint.clone(),
        application: AppId::new(APP),
        declaration: declared(),
        grants: Vec::new(),
        shared_root,
        persona,
        domain: catchment::DomainId::new(DOMAIN).unwrap(),
        session_duration: SESSION,
    };
    let _djinn = Embedded::hold(APP, async move || {
        let custody = test_custody::in_memory("desk", "Synthetic reader", ROOT);
        ReservoirAttachment::open(options, || async { Ok(custody) })
            .await
            .map_err(|error| error.to_string())
    })
    .unwrap();

    let attached = move || Attached::open(&used(APP, declared()), endpoint.clone(), None, None);
    let mere = attached().unwrap();
    let open = move || Ok((attached()?, persona_of(&ROOT)));
    let folder = tempfile::tempdir().unwrap();
    let every = Duration::from_millis(20);
    let keeper = Keeper::start(
        folder.path(),
        open,
        Default::default,
        every,
        Arc::new(|| {}),
    )
    .unwrap();
    let device = Device { folder, keeper };
    device.told(opened(true, WRITES, 10));
    device.shows(&[AWAY]);
    device.told(told(Event::Left, 30));
    device.shows(&["River side: left at 30"]);

    begun(&mere, "River side").unwrap();
    let refused = begun(&mere, "River\nside").unwrap_err();
    assert!(refused.contains("a community's name"), "{refused}");
}
