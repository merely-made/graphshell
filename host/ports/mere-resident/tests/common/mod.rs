#![allow(dead_code)]

use std::path::{Path, PathBuf};

use castellan::custody::IdentityVault;
use castellan::custody::bootstrap::{self, Unlock};
use mere_resident::resident::DjinnResident;
use mere_resident::settings::{DistilleryLaneSettings, OwnerSettings};
use sporran::{DeviceSettings, MeshLendingSettings, StatedConditionSettings};
use personae::ProfileId;

pub const PASSPHRASE: &[u8] = b"djinn-distillery-lane-receipt-passphrase";

pub fn unlock() -> Unlock {
    Unlock::passphrase(PASSPHRASE)
}

pub fn profile() -> ProfileId {
    ProfileId("works".into())
}

pub fn now_ms() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|elapsed| elapsed.as_millis() as u64)
        .unwrap_or(0)
}

pub fn open_vault(
    root: &Path,
) -> (
    PathBuf,
    IdentityVault<Box<dyn castellan::custody::IdentityStorage>>,
) {
    let vault_dir = root.join("vault");
    let opened = bootstrap::open_storage(&vault_dir, unlock()).expect("open vault storage");
    let (record, _created) =
        bootstrap::load_or_create_profile(&*opened.storage, &profile()).expect("create profile");
    (
        vault_dir,
        IdentityVault::with_profile(opened.storage, record),
    )
}

pub fn open_custody(
    root: &Path,
) -> (
    std::sync::Arc<dyn dramatis_resident::custody_host::ResidentCustody>,
    PathBuf,
) {
    let (_, vault) = open_vault(root);
    let master = personae::IdentityProvider::master_public_key(&vault).to_bytes();
    let wallet = root.join("wallet");
    castellan::custody::os_kek::install_memory_os_kek(&wallet);
    let chain = personae::carry::PersonaChainRoot(master);
    castellan::custody::wallet::ensure_wallet_state(&wallet, chain, "resident test").unwrap();
    let host = castellan::authority::PersonaeHost::new(
        vault,
        None,
        dramatis::view::VaultProtectionView::OsProtected,
    );
    let persona = personae::PersonaId::for_master(&master);
    dramatis_resident::custody_host::ResidentCustody::device_carrier_key(
        &host,
        &wallet,
        persona,
        Some("test device"),
        b"mint",
    )
    .unwrap();
    (std::sync::Arc::new(host), wallet)
}

pub fn lending() -> MeshLendingSettings {
    MeshLendingSettings {
        min_idle_ms: 1,
        min_battery_pct: 0,
        max_thermal_c: 0,
        min_network: "offline".into(),
        max_bandwidth_in_use_kbps: 0,
        quiet_hours: None,
        max_concurrent_jobs: 1,
        allowed_resources: vec!["mesh.blake3/v1".into()],
        accepted_checkpoints: vec!["restart".into()],
        reclaim_grace_ms: 0,
        supervises_leases: true,
        stated: StatedConditionSettings {
            idle_ms: Some(600_000),
            battery_pct: None,
            on_mains: None,
            thermal_c: None,
            network: Some("wired".into()),
            bandwidth_in_use_kbps: None,
        },
    }
}

pub fn lane() -> DistilleryLaneSettings {
    DistilleryLaneSettings {
        tick_every_ms: 25,
        maintenance_every_ms: None,
        blob_gc_every_ms: 1_000,
        collect_after_checkpoint: true,
        retention_revision: "3f".repeat(32),
        promised_floor: "forever".into(),
        privacy_ceiling: "until-checkpoint".into(),
        erase_terminal_at_checkpoint: true,
        max_skew_ms: 0,
        trainer: None,
        accept_personas: Vec::new(),
        redial_ceiling_secs: 600,
    }
}

pub fn write_device_settings(data_root: &Path, mesh_lending: Option<MeshLendingSettings>) {
    sporran::save_device_settings(
        data_root,
        &DeviceSettings {
            mesh_lending,
            ..DeviceSettings::default()
        },
    )
    .expect("write device settings");
}

pub async fn refusal_from(opened: Result<DjinnResident, String>, why: &str) -> String {
    match opened {
        Err(refusal) => refusal,
        Ok(resident) => {
            let _ = resident.shutdown().await;
            panic!("{why}");
        },
    }
}

pub fn owner(lane: Option<DistilleryLaneSettings>) -> OwnerSettings {
    OwnerSettings {
        distillery: lane,
        ..OwnerSettings::default()
    }
}

#[cfg(feature = "trainer")]
mod trainer;
#[cfg(feature = "trainer")]
#[allow(unused_imports)]
pub use trainer::*;

#[cfg(feature = "inference")]
pub mod inference_door;
