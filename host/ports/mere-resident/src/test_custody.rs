use std::convert::Infallible;
use std::path::Path;
use std::sync::Arc;

use castellan::authority::PersonaeHost;
use castellan::custody::{IdentityVault, InMemoryStorage, Profile, ProfileMaster, os_kek, wallet};
use dramatis::view::VaultProtectionView;
use dramatis_resident::custody_host::ResidentCustody;
use insigne::document::persona::PersonaDocument;
use insigne::document::root::RootRecord;
use personae::carry::PersonaChainRoot;
use personae::{Ed25519Keypair, PersonaId, ProfileId};
use sporran::wallet_store::{
    load_persona_wallet, root_record_path, save_document, save_persona_wallet,
};

use crate::sync::listed_device::ListedDevice;

mod paired_apps;
pub use paired_apps::PairedApps;

fn chain_root(seed: [u8; 32]) -> PersonaChainRoot {
    PersonaChainRoot(Ed25519Keypair::from_seed(seed).public_key().to_bytes())
}

pub fn start_wallet(root: &Path, seed: [u8; 32], device: &str) -> Result<PersonaId, String> {
    let chain = chain_root(seed);
    let persona = chain.persona_id();
    os_kek::install_memory_os_kek(root);
    wallet::ensure_wallet_state(root, chain, device).map_err(|error| error.to_string())?;
    Ok(persona)
}

/// Puts a persona that has recovery words under `root` in this wallet, and gives what its vault holds.
pub fn seat_under(wallet: &Path, persona: &Ed25519Keypair, root: Ed25519Keypair) -> Result<ProfileMaster, String> {
    let named = persona.public_key();
    let record = RootRecord::new(named.to_bytes(), root.public_key().to_bytes()).map_err(told)?;
    let signed = record
        .sign("2026-01-01T00:00:00Z", |hash| Ok::<_, Infallible>(persona.sign(hash).to_bytes()))
        .map_err(told)?;
    let path = root_record_path(wallet, PersonaId::for_master(&named.to_bytes()));
    save_document(&path, &serde_json::Value::Object(signed).to_string()).map_err(told)?;
    Ok(ProfileMaster::Under { root, persona: named })
}

#[must_use]
pub fn in_memory(profile: &str, name: &str, seed: [u8; 32]) -> Arc<dyn ResidentCustody> {
    in_memory_holding(profile, name, Ed25519Keypair::from_seed(seed).into())
}

#[must_use]
pub fn in_memory_holding(profile: &str, name: &str, master: ProfileMaster) -> Arc<dyn ResidentCustody> {
    let mut profile = Profile::elsewhere(ProfileId(profile.into()), name, master.persona_key());
    profile.master = master;
    Arc::new(PersonaeHost::new(
        IdentityVault::with_profile(InMemoryStorage::new(), profile),
        None,
        VaultProtectionView::Ephemeral,
    ))
}

fn told(error: impl std::fmt::Display) -> String {
    error.to_string()
}

/// One persona document, signed by the person, naming the devices of both.
pub fn list_both(master: &Ed25519Keypair, left: &str, right: &str) -> Result<String, String> {
    let left = PersonaDocument::parse_signed(left).map_err(told)?;
    let right = PersonaDocument::parse_signed(right).map_err(told)?;
    let latest = left.created().max(right.created()).to_owned();
    let mut listing = left.into_document();
    for (tag, key) in right.document().devices() {
        listing = listing.with_device(tag, *key).map_err(told)?;
    }
    signed(master, &listing, &latest)
}

/// The same person's newer document, without one device.
pub fn list_without(master: &Ed25519Keypair, held: &str, dropped: &str) -> Result<String, String> {
    let held = PersonaDocument::parse_signed(held).map_err(told)?;
    let mut listing = match held.document().root() {
        Some(root) => PersonaDocument::under(root),
        None => PersonaDocument::new(*held.document().controller()),
    };
    for (tag, key) in held
        .document()
        .devices()
        .iter()
        .filter(|(tag, _)| *tag != dropped)
    {
        listing = listing.with_device(tag, *key).map_err(told)?;
    }
    for (name, key) in held.document().purpose_keys() {
        listing = listing.with_purpose_key(name, *key).map_err(told)?;
    }
    signed(master, &listing, held.created())
}

fn signed(
    master: &Ed25519Keypair,
    listing: &PersonaDocument,
    latest: &str,
) -> Result<String, String> {
    let created = djinn_custodian::wallet::documents::system_clock(Some(latest));
    let created = created.ok_or("the clock is behind the documents")?;
    let merged = listing
        .sign(&created, |bytes| {
            Ok::<_, Infallible>(master.sign(bytes).to_bytes())
        })
        .map_err(told)?;
    Ok(serde_json::Value::Object(merged).to_string())
}

/// Gives a person's second device what enrollment does: their wallet, their epoch and one
/// document naming both devices, signed with `master`.
pub fn enroll_second(
    master: &Ed25519Keypair,
    devices: [(&Arc<dyn ResidentCustody>, &Path); 2],
    graph: [u8; 32],
) -> Result<(), String> {
    let [(custody, first), (_, second)] = devices;
    let persona = PersonaId::for_master(&custody.persona_public_key().to_bytes());
    let epoch = wallet::load_persona_epoch_bridge(first, persona).map_err(told)?;
    let epoch = epoch.ok_or("the first device has no epoch")?;
    wallet::save_persona_epoch_bridge(second, &epoch).map_err(told)?;
    let held = load_persona_wallet(first, persona).map_err(told)?;
    let held = held.ok_or("the first device has no wallet")?;
    save_persona_wallet(second, &held).map_err(told)?;
    let listing = |(custody, wallet): (&Arc<dyn ResidentCustody>, &Path)| {
        let listed = ListedDevice::open(custody.clone(), wallet.into(), graph).map_err(told)?;
        listed.documents().map(|held| held.persona).map_err(told)
    };
    let both = list_both(master, &listing(devices[0])?, &listing(devices[1])?)?;
    for (custody, wallet) in devices {
        let taken = custody.take_persona_document(wallet, &both);
        taken.map_err(told)?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_wallet_and_the_vault_belong_to_the_same_person() {
        let root = tempfile::tempdir().unwrap();
        let seed = [0x57; 32];
        let persona = start_wallet(root.path(), seed, "Reader").unwrap();
        assert_eq!(persona, chain_root(seed).persona_id());
        let custody = in_memory("reader", "Reader", seed);
        assert_eq!(custody.current_profile_id(), ProfileId("reader".into()));
    }
}
