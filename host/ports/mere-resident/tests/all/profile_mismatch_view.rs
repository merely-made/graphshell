//! A late unlock under another profile: the vault card and the status name
//! both profiles (custody D21).

use dramatis::view::{
    CarryView, IdentitySurfaceSnapshot, ProfileMismatch, VaultLockView, VaultProtectionView, VaultView,
};
use mere_resident::door::identity_projection::project_identity;
use mere_resident::status_profile::ProfileMismatchV1;

fn snapshot(mismatch: Option<ProfileMismatch>) -> IdentitySurfaceSnapshot {
    IdentitySurfaceSnapshot {
        vault: VaultView {
            protection: VaultProtectionView::Passphrase,
            lock: VaultLockView::Unlocked,
            profile_mismatch: mismatch,
        },
        profiles: Vec::new(),
        carry: CarryView::default(),
    }
}

fn profile_line(snapshot: &IdentitySurfaceSnapshot) -> Option<String> {
    let cards = project_identity(snapshot);
    let vault = cards.iter().find(|card| card.key == "identity:vault")?;
    vault.card.values.iter().find(|v| v.label == "Profile").map(|v| v.value.clone())
}

#[test]
fn the_vault_card_names_both_profiles() {
    let found = ProfileMismatch { held: "work".into(), wanted: "home".into() };
    let line = profile_line(&snapshot(Some(found))).expect("a mismatch shows");
    assert!(line.contains("work") && line.contains("home") && line.contains("switch"), "{line}");
    assert_eq!(profile_line(&snapshot(None)), None, "no mismatch, no line");
}

#[test]
fn the_status_carries_both_names_and_the_way_out() {
    let status = ProfileMismatchV1::from(ProfileMismatch { held: "work".into(), wanted: "home".into() });
    assert_eq!((status.held.as_str(), status.wanted.as_str()), ("work", "home"));
    assert!(status.resolve.contains("switch"));
}
