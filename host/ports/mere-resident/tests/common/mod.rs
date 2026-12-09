// Copyright 2026 Mark Alan Boykin
// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.
// SPDX-License-Identifier: MPL-2.0

//! Fixtures shared by the Distillery lane receipts.
//!
//! Three integration tests open the same resident from the same kind of owner
//! statement — `distillery_lane.rs` proves the lane runs a job at all,
//! `distillery_trainer.rs` proves the trainer it composes produces real
//! artifacts, and `distillery_trainer_gpu.rs` proves the same composition on
//! this machine's discrete GPU — and a second copy of the vault, profile,
//! device-settings and lending-posture setup would be a place for the receipts
//! to silently disagree about what "the same device" means.
//!
//! The GPU receipt sharing this fixture is load-bearing rather than tidy: its
//! tallies are only interpretable against the CPU receipt's because both runs
//! train on byte-identical weights and the same held-out partition.
//!
//! The trainer half (behind the `trainer` feature) additionally carries the
//! tiny synthetic llama fixture. That is one more copy of the fixture that
//! lives in `distillery/tests/trainer.rs`, and it is deliberate: the two
//! crates share no dev-dependency seam, and inventing a fixture crate to hold
//! sixty lines of deterministic weights would cost more than the duplication
//! does.

// Each test binary compiles this module whole and uses a different part of it,
// so an unused helper here means "the other receipt wanted it", not "nobody
// does".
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

/// Open the shared Personae vault the way `bin/djinn.rs` does, and keep it
/// open.
///
/// Holding it across [`DjinnResident::open`] is the point: the lane derives its
/// mesh author from the same vault directory and therefore opens it a *second*
/// time in this process. If Personae's storage opens were exclusive, every test
/// here would fail at that second open rather than at its assertion.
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

/// `open_vault`'s persona as in-process custody with a wallet, where its
/// personal graphs open listed (dramatis persona document D58).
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
    // Custody mints this machine's device identity, publishing nothing.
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

/// A lending posture whose one enabled rule is idle time.
///
/// Every other check is switched off *by the owner*, and each `0` here is a
/// statement rather than a shrug:
///
/// - `max_thermal_c: 0` because this build has no thermometer, which is
///   precisely what the lane's second refusal test proves is refused when it
///   is non-zero.
/// - `min_network: "offline"` because a network floor cannot be rescued by a
///   stated value: a sensed `Offline` is a real observation and beats the
///   owner's word, so a machine with no default gateway (a CI box, a laptop on
///   a plane) would withhold forever and these receipts would hang instead of
///   failing. The floor is exercised by unit conversion, not by these runs.
/// - `quiet_hours: None` because a wall-clock window would make these receipts
///   pass or fail depending on the hour they were run.
///
/// `min_idle_ms: 1` is the enabled rule the sensor genuinely covers: sensed
/// from `GetLastInputInfo` on Windows, and stated below so the same settings
/// are coverable anywhere. A machine actively driving a test run is rarely
/// idle, so `stated.idle_ms` is what a run actually leans on — the owner's
/// word standing in for a reading that would otherwise withhold forever.
///
/// Taken together that is what lets these receipts run off Windows, where
/// nothing is sensed at all: `validate_policy_coverage` refuses an enabled
/// rule resting on an absent signal, one rule is enabled, and that one rule
/// has a stated value. The invariant to keep is that pairing — enabling a rule
/// here without stating a fallback for it would compose on Windows and refuse
/// everywhere else, which is precisely the shape of bug a Windows-only receipt
/// used to hide.
///
/// `allowed_resources` and `accepted_checkpoints` are stated narrowly rather
/// than left `[]`: `["mesh.blake3/v1"]` is the one job the lane receipt
/// actually posts, so the posture explicitly permits the job under test rather
/// than permitting everything by omission, and `["restart"]` matches the
/// checkpoint class `JobSpec::simple` gives it. The trainer receipt narrows
/// `allowed_resources` to the trainer's own id in exactly the same way.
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

/// The lane the receipts run, composing no trainer.
///
/// The trainer receipt takes this and says `trainer: Some(...)` itself, so the
/// difference between the two runs is exactly the one field under test.
pub fn lane() -> DistilleryLaneSettings {
    DistilleryLaneSettings {
        tick_every_ms: 25,
        // Explicit-only: these receipts are about running work, and a
        // maintenance cadence firing mid-run would put a checkpoint between the
        // job and the assertion about it.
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

/// The refusal text, or a failure that closes the resident it should not have
/// been handed. [`DjinnResident`] is not `Debug`, so `expect_err` cannot be
/// used, and leaking an opened blob store on the failing path would bury the
/// real message under a store-lock error in the next test.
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

// The tiny synthetic base model and corpus the trainer receipt trains on.
#[cfg(feature = "trainer")]
mod trainer;
#[cfg(feature = "trainer")]
#[allow(unused_imports)]
pub use trainer::*;

#[cfg(feature = "inference")]
pub mod inference_door;
