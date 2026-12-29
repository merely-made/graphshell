use super::*;
use crate::{Permission, VERSION, scope};
use insigne::delegation::{DelegationCertificate, DelegationParent, SignedDelegationCertificate};
use insigne::document::root::RootRecord;
use personae::{IdentityProvider, InMemoryProvider, delegation::Issue};

fn provider(seed: u8) -> InMemoryProvider {
    InMemoryProvider::from_seed([seed; 32])
}

fn key(seed: u8) -> [u8; 32] {
    provider(seed).master_public_key().to_bytes()
}

fn permission(root: u8, writer: u8, ends: u64, created: &str) -> Permission {
    let parent = DelegationCertificate::new(
        DelegationParent::Root(key(root)),
        key(root),
        key(writer),
        scope(&key(root), &key(2)),
        10,
        10,
        Some(100),
        1,
        [4; 32],
    );
    let child = DelegationCertificate::new(
        DelegationParent::Certificate(parent.id()),
        key(writer),
        key(3),
        parent.scope.clone(),
        20,
        20,
        Some(ends),
        0,
        [5; 32],
    );
    let root_proof = RootRecord::new(key(1), key(root))
        .unwrap()
        .sign(created, |msg| {
            Ok::<_, std::convert::Infallible>(provider(1).master_keypair().sign(msg).to_bytes())
        })
        .unwrap();
    Permission {
        reading_permission: VERSION,
        from: "Friend".into(),
        computer: key(2),
        relays: vec!["https://relay.test".into()],
        grant: SignedDelegationCertificate::issue(&provider(writer), child).unwrap(),
        machine: Some(SignedDelegationCertificate::issue(&provider(root), parent).unwrap()),
        signed_root: Some(serde_json::Value::Object(root_proof).to_string()),
    }
}

const FIRST: &str = "2026-12-28T01:00:00Z";
const LATER: &str = "2026-12-28T02:00:00Z";

#[test]
fn verifies_parent_endpoint_reader_and_both_dates_and_refuses_stripping() {
    let original = permission(4, 5, 100, FIRST);
    original.held_by(&key(3), 100).unwrap();
    assert!(original.held_by(&key(3), 101).is_err());
    assert!(original.held_by(&key(7), 30).is_err());
    assert!(permission(4, 5, 101, FIRST).check().is_err());
    let mut changed = original.clone();
    changed.computer = key(7);
    assert!(changed.check().is_err());
    let mut changed = original.clone();
    changed.machine = None;
    assert!(changed.check().is_err());
    let mut changed = original.clone();
    changed.machine = permission(4, 6, 100, FIRST).machine;
    assert!(changed.check().is_err());
    let mut changed = original;
    changed.signed_root = permission(8, 5, 100, LATER).signed_root;
    assert!(changed.check().is_err());
}

#[test]
fn two_machines_and_recovery_have_one_contact_and_an_older_root_cannot_replace_it() {
    let one = permission(4, 5, 70, FIRST);
    let two = permission(4, 6, 80, FIRST);
    let later = permission(7, 8, 90, LATER);
    let mut friend = one.contact(None).unwrap();
    friend.petname = "Local name".into();
    let friend = two.contact(Some(friend)).unwrap();
    assert_eq!(friend.attested().len(), 2);
    let friend = later.contact(Some(friend)).unwrap();
    assert_eq!(friend.petname, "Local name");
    assert_eq!(friend.anchor().as_key(), Some(&TypedKey::ed25519(key(1))));
    assert_eq!(friend.root(), Some(&TypedKey::ed25519(key(7))));
    assert_eq!(friend.attested().len(), 3);
    assert!(one.contact(Some(friend)).is_err());
}

#[test]
fn original_single_signature_files_still_open() {
    let mut direct = permission(4, 5, 70, FIRST);
    direct.signed_root = None;
    direct.machine = None;
    let certificate = DelegationCertificate::new(
        DelegationParent::Root(key(4)),
        key(4),
        key(3),
        scope(&key(4), &key(2)),
        10,
        10,
        Some(80),
        0,
        [6; 32],
    );
    direct.grant = SignedDelegationCertificate::issue(&provider(4), certificate).unwrap();
    let file = serde_json::to_vec(&direct).unwrap();
    assert_eq!(Permission::open(&file).unwrap(), direct);
    assert_eq!(direct.persona().unwrap(), key(4));
}

#[test]
fn a_contact_proof_omits_routes_and_is_rechecked_by_the_recipient() {
    let original = permission(4, 5, 100, FIRST);
    let proof = original.contact_proof().unwrap();
    assert!(!proof.contains(&original.relays[0]));
    assert!(Permission::open(proof.as_bytes()).is_err());
    let person = Permission::receive_contact(proof.as_bytes(), None).unwrap();
    assert_eq!(person.anchor(), original.contact(None).unwrap().anchor());
    let mut bad: Permission = serde_json::from_str(&proof).unwrap();
    bad.computer[0] ^= 1;
    assert!(Permission::receive_contact(&serde_json::to_vec(&bad).unwrap(), None).is_err());
    assert!(Permission::receive_contact(&serde_json::to_vec(&original).unwrap(), None).is_err());
}
