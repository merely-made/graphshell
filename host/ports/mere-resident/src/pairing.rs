// Copyright 2026 Mark Alan Boykin
// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.
// SPDX-License-Identifier: MPL-2.0

//! Recording, forgetting and disclosing paired devices.
//!
//! These edit the settings file and compute public key material; none of them
//! open the personal-graph store. That separation is deliberate, and it is why
//! they live apart from [`crate::personal_sync`], which brings the store
//! and the transport up: the store is single-writer and the resident host
//! holds its lock, so a management verb that needed it could not run while the
//! host was up. Everything here works with the host running, which is when you
//! actually want it.

use std::path::{Path, PathBuf};

use personae::{IdentityProvider, ProfileId};

use crate::personal_sync::{DeviceSyncError, personal_graph_id};
use crate::settings::{self as owner_settings, OwnerSettings, SyncSettings};
use crate::sync::personal_sync_host::PersonalSyncHostError;

/// What a pairing attempt did.
#[derive(Debug, PartialEq, Eq)]
pub enum PairOutcome {
    Added {
        path: PathBuf,
        /// True when no roster root was supplied, so the device will receive
        /// this graph but its writes will be refused.
        receive_only: bool,
    },
    AlreadyPaired,
}

/// What an unpairing attempt did.
#[derive(Debug, PartialEq, Eq)]
pub enum UnpairOutcome {
    Removed { path: PathBuf },
    NotPaired,
}

/// Record a paired device in a profile's settings.
///
/// Three writers share the settings file, from separate processes: this,
/// [`unpair_device`], and the resident host, which records a fresh dial hint
/// for a connected device. Each edits through [`OwnerSettings::update`], which
/// writes only if the file is still what the edit started from; on a conflict
/// it reloads and reapplies the edit, and after three conflicts it reports one.
pub fn pair_device(
    app_dir: &Path,
    profile: &ProfileId,
    node_id: [u8; 32],
    root: Option<[u8; 32]>,
    label: &str,
    at_ms: u64,
) -> Result<PairOutcome, DeviceSyncError> {
    pair_device_with_prekey(app_dir, profile, node_id, root, label, at_ms, None)
}

/// Pair a device, carrying a pre-key it has no way to publish itself.
///
/// The pre-key is only meaningful for a device with no roster root: it authors
/// nothing, so nothing it says reaches the lane, and without a relay it would
/// be reachable and never readable.
pub fn pair_device_with_prekey(
    app_dir: &Path,
    profile: &ProfileId,
    node_id: [u8; 32],
    root: Option<[u8; 32]>,
    label: &str,
    at_ms: u64,
    prekey: Option<String>,
) -> Result<PairOutcome, DeviceSyncError> {
    let path = owner_settings::settings_path(app_dir, profile);
    OwnerSettings::update(&path, |settings| {
        let sync = settings.sync.get_or_insert_with(SyncSettings::default);
        // Refuse to record a peer for a graph that does not exist: the pairing
        // would look accepted and then never join anything.
        if sync.graph.trim().is_empty() {
            return Err(DeviceSyncError::NoGraphConfigured {
                profile: profile.0.clone(),
                path: path.display().to_string(),
            });
        }
        Ok(
            if sync.pair_with_prekey(node_id, root, label, at_ms, prekey.clone()) {
                PairOutcome::Added {
                    path: path.clone(),
                    receive_only: root.is_none(),
                }
            } else {
                PairOutcome::AlreadyPaired
            },
        )
    })
}

/// Forget a paired device.
///
/// The resident host notices the removal and drops the device from the live
/// overlay, so unpairing does not wait for a restart.
pub fn unpair_device(
    app_dir: &Path,
    profile: &ProfileId,
    node_id: [u8; 32],
) -> Result<UnpairOutcome, DeviceSyncError> {
    let path = owner_settings::settings_path(app_dir, profile);
    OwnerSettings::update(&path, |settings| {
        let Some(sync) = settings.sync.as_mut() else {
            return Ok(UnpairOutcome::NotPaired);
        };
        Ok(if sync.unpair(node_id) {
            UnpairOutcome::Removed { path: path.clone() }
        } else {
            UnpairOutcome::NotPaired
        })
    })
}

/// What the other device needs in order to pair with this one.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PairingFacts {
    pub graph: [u8; 32],
    /// Reachability. Derived per graph, so it is unlinkable across graphs.
    pub node_id: [u8; 32],
    /// Authority. Common to every graph this profile joins, so it is disclosed
    /// on request rather than logged.
    pub root: [u8; 32],
    /// Readability: this device's group pre-key bundle, hex encoded.
    ///
    /// Here because a receive-only device cannot put it on the lane itself. It
    /// has no roster root, so every operation it authors is refused, including
    /// the one that would announce it. Without somebody carrying this, such a
    /// device could be admitted as a reader and never actually keyed, which
    /// would make read-without-write a promise the design could not keep.
    ///
    /// Safe to paste. The bundle attests back to `root`, so relaying it proves
    /// nothing about the relay and everything about its subject; a forged one
    /// is refused when the lane admits it.
    ///
    /// Empty when this device has no key group session yet.
    pub prekey: String,
}

/// Compute this device's pairing facts without opening the store.
///
/// A graph that opens listed (persona document D84) pairs by its carrier key
/// and its listed seat's pre-key (D80).
pub fn pairing_facts<P: IdentityProvider + ?Sized>(
    identity: &P,
    listed: Option<&crate::sync::listed_device::ListedCustody>,
    app_dir: &Path,
    profile: &ProfileId,
    data_root: Option<&Path>,
) -> Result<Option<PairingFacts>, DeviceSyncError> {
    let stored = OwnerSettings::load(&owner_settings::settings_path(app_dir, profile))?;
    let Some(sync) = stored.sync.filter(|sync| !sync.graph.trim().is_empty()) else {
        return Ok(None);
    };
    let graph = personal_graph_id(&sync.graph);
    let store = data_root.map(|root| graph_store_path(root, &sync, graph));
    if let (Some(custody), Some(store)) = (listed, &store)
        && let Some(device) = custody.open(graph, store)?
    {
        return listed_facts(&device, graph, store).map(Some);
    }
    let transport_key = identity
        .derive_keypair(&incipit_session::personal_sync::personal_graph_identity_salt(
            graph,
        ))
        .map_err(|error| {
            DeviceSyncError::Host(PersonalSyncHostError::Transport(error.to_string()))
        })?;
    // Read from the session this device already has rather than minting one:
    // creating a second session would orphan the first, and this device's seat
    // is whichever one the lane has heard of.
    let prekey = match store {
        Some(store) => {
            let key_root = store.with_extension("keys");
            match crate::sync::graph_keys::GraphKeyGroup::open(identity, graph, &key_root) {
                Ok(opened) => hex(opened.group.published_bundle()),
                Err(error) => {
                    tracing::warn!(
                        %error,
                        "could not read this device's group pre-key; a device pairing with                          these facts will be reachable but not readable"
                    );
                    String::new()
                },
            }
        },
        None => String::new(),
    };
    Ok(Some(PairingFacts {
        graph,
        node_id: transport_key.public_key().to_bytes(),
        root: identity.master_public_key().to_bytes(),
        prekey,
    }))
}

/// The listed facts: carrier key, persona, and the listed seat's pre-key,
/// read from the seat beside the store, made there if new as `start` would.
fn listed_facts(
    device: &crate::sync::listed_device::ListedDevice,
    graph: [u8; 32],
    store: &Path,
) -> Result<PairingFacts, DeviceSyncError> {
    let writer = device.writer()?;
    let seat = crate::sync::graph_keys::GraphKeyGroup::open_listed(
        &writer,
        &device.agreement()?,
        graph,
        &store.with_extension("listed-keys"),
    );
    let prekey = match seat {
        Ok(opened) => hex(opened.group.published_bundle()),
        Err(error) => {
            tracing::warn!(%error, "could not read this device's listed pre-key");
            String::new()
        },
    };
    Ok(PairingFacts {
        graph,
        node_id: personae::CarrierKeypair::keypair(&device.carrier()?).public_key().to_bytes(),
        root: device.master(),
        prekey,
    })
}

/// The graph's store, as `start` finds it; the key group's sealed sessions
/// live beside it and are named for the same graph.
fn graph_store_path(
    data_root: &Path,
    sync: &owner_settings::SyncSettings,
    graph: [u8; 32],
) -> std::path::PathBuf {
    sync.store_path.clone().unwrap_or_else(|| {
        data_root
            .join("personal-sync")
            .join(format!("{}.redb", owner_settings::hex32(&graph)))
    })
}

fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|byte| format!("{byte:02x}")).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn profile() -> ProfileId {
        ProfileId("default".into())
    }

    fn configured(directory: &Path) -> PathBuf {
        let path = owner_settings::settings_path(directory, &profile());
        OwnerSettings {
            projection_providers: Vec::new(),
            applications: None,
            refused_applications: Vec::new(),
            coop_relay_urls: Vec::new(),
            sync: Some(SyncSettings {
                graph: "personal".into(),
                ..SyncSettings::default()
            }),
            supervised: None,
            distillery: None,
            inference: None,
            reservoir: Default::default(),
            content: Default::default(),
        }
        .save(&path)
        .unwrap();
        path
    }

    #[test]
    fn pairing_refuses_when_no_graph_is_configured() {
        let directory = tempfile::tempdir().unwrap();
        let error =
            pair_device(directory.path(), &profile(), [0x31; 32], None, "qpc", 1).unwrap_err();
        assert!(
            matches!(error, DeviceSyncError::NoGraphConfigured { .. }),
            "pairing into a profile with no graph must fail rather than \
             record a peer that could never join anything: {error}"
        );
    }

    #[test]
    fn pairing_writes_once_and_is_idempotent() {
        let directory = tempfile::tempdir().unwrap();
        let path = configured(directory.path());

        assert!(matches!(
            pair_device(
                directory.path(),
                &profile(),
                [0x31; 32],
                Some([0xa1; 32]),
                "qpc",
                100
            )
            .unwrap(),
            PairOutcome::Added { .. }
        ));
        assert_eq!(
            pair_device(
                directory.path(),
                &profile(),
                [0x31; 32],
                Some([0xa1; 32]),
                "qpc",
                200
            )
            .unwrap(),
            PairOutcome::AlreadyPaired
        );

        let reloaded = OwnerSettings::load(&path).unwrap().sync.unwrap();
        assert_eq!(reloaded.paired_devices.len(), 1);
        assert_eq!(reloaded.paired_devices[0].label, "qpc");
        assert_eq!(reloaded.paired_devices[0].added_ms, 100);
        assert_eq!(
            reloaded.graph, "personal",
            "pairing must not disturb the rest of the settings"
        );
    }

    #[test]
    fn unpairing_revokes_write_authority_along_with_reachability() {
        let directory = tempfile::tempdir().unwrap();
        let path = owner_settings::settings_path(directory.path(), &profile());
        OwnerSettings {
            projection_providers: Vec::new(),
            applications: None,
            refused_applications: Vec::new(),
            coop_relay_urls: Vec::new(),
            sync: Some(SyncSettings {
                graph: "personal".into(),
                roster_roots: vec![owner_settings::hex32(&[0xc0; 32])],
                ..SyncSettings::default()
            }),
            supervised: None,
            distillery: None,
            inference: None,
            reservoir: Default::default(),
            content: Default::default(),
        }
        .save(&path)
        .unwrap();
        pair_device(
            directory.path(),
            &profile(),
            [0x51; 32],
            Some([0xd1; 32]),
            "thinkpad",
            1,
        )
        .unwrap();

        let paired = OwnerSettings::load(&path).unwrap().sync.unwrap();
        let mut roster = paired.roster_root_keys().unwrap();
        roster.sort_unstable();
        assert_eq!(
            roster,
            vec![[0xc0; 32], [0xd1; 32]],
            "a paired device's root must join the roster, or its writes are \
             refused while it looks paired"
        );

        unpair_device(directory.path(), &profile(), [0x51; 32]).unwrap();
        let dropped = OwnerSettings::load(&path).unwrap().sync.unwrap();
        assert_eq!(
            dropped.roster_root_keys().unwrap(),
            vec![[0xc0; 32]],
            "unpairing must revoke write authority too: a root left behind is \
             authority the owner believes they removed"
        );
        assert!(
            dropped.paired_node_keys().unwrap().is_empty(),
            "and reachability goes with it"
        );
    }

    #[test]
    fn a_device_paired_without_a_root_is_receive_only_and_says_so() {
        let directory = tempfile::tempdir().unwrap();
        let path = configured(directory.path());

        assert_eq!(
            pair_device(directory.path(), &profile(), [0x61; 32], None, "reader", 1).unwrap(),
            PairOutcome::Added {
                path: path.clone(),
                receive_only: true
            }
        );
        let stored = OwnerSettings::load(&path).unwrap().sync.unwrap();
        assert!(
            stored.roster_root_keys().unwrap().is_empty(),
            "no root was given, so nothing joins the roster"
        );
        assert_eq!(
            stored.receive_only_devices().len(),
            1,
            "and the device is reportable as receive-only rather than looking \
             like a fully paired peer that mysteriously cannot write"
        );
    }

    #[test]
    fn unpairing_twice_and_unpairing_an_unconfigured_profile_are_not_errors() {
        let directory = tempfile::tempdir().unwrap();
        assert_eq!(
            unpair_device(directory.path(), &profile(), [0x43; 32]).unwrap(),
            UnpairOutcome::NotPaired,
            "a profile with no sync section has nothing to forget"
        );
        configured(directory.path());
        pair_device(
            directory.path(),
            &profile(),
            [0x41; 32],
            Some([0xa1; 32]),
            "imac",
            1,
        )
        .unwrap();
        unpair_device(directory.path(), &profile(), [0x41; 32]).unwrap();
        assert_eq!(
            unpair_device(directory.path(), &profile(), [0x41; 32]).unwrap(),
            UnpairOutcome::NotPaired
        );
    }

    #[test]
    fn a_device_can_be_paired_again_after_being_unpaired() {
        let directory = tempfile::tempdir().unwrap();
        let path = configured(directory.path());

        pair_device(
            directory.path(),
            &profile(),
            [0x44; 32],
            Some([0xa4; 32]),
            "imac",
            1,
        )
        .unwrap();
        unpair_device(directory.path(), &profile(), [0x44; 32]).unwrap();
        assert!(
            matches!(
                pair_device(
                    directory.path(),
                    &profile(),
                    [0x44; 32],
                    Some([0xa4; 32]),
                    "imac again",
                    3
                )
                .unwrap(),
                PairOutcome::Added { .. }
            ),
            "unpairing must not leave a tombstone that blocks re-pairing"
        );
        let again = OwnerSettings::load(&path).unwrap().sync.unwrap();
        assert_eq!(again.paired_devices.len(), 1);
        assert_eq!(again.paired_devices[0].added_ms, 3);
    }

    #[test]
    fn a_dial_hint_and_a_pair_from_separate_loads_both_reach_the_file() {
        let directory = tempfile::tempdir().unwrap();
        let path = configured(directory.path());
        pair_device(
            directory.path(),
            &profile(),
            [0x31; 32],
            Some([0xa1; 32]),
            "qpc",
            1,
        )
        .unwrap();
        let mut attempts = 0;

        // The resident's edit has loaded the file when a management verb pairs
        // a second device, so its first commit is stale.
        OwnerSettings::update(
            &path,
            |settings| -> Result<(), owner_settings::OwnerSettingsError> {
                attempts += 1;
                if attempts == 1 {
                    pair_device(
                        directory.path(),
                        &profile(),
                        [0x32; 32],
                        Some([0xa2; 32]),
                        "thinkpad",
                        2,
                    )
                    .unwrap();
                }
                let sync = settings.sync.as_mut().unwrap();
                assert!(sync.record_endpoint(&[0x31; 32], "ticket-for-qpc"));
                Ok(())
            },
        )
        .unwrap();

        assert_eq!(attempts, 2, "the stale commit is refused and reapplied");
        let stored = OwnerSettings::load(&path).unwrap().sync.unwrap();
        let labels: Vec<_> = stored
            .paired_devices
            .iter()
            .map(|device| device.label.as_str())
            .collect();
        assert_eq!(
            labels,
            ["qpc", "thinkpad"],
            "the hint must not undo the pair"
        );
        assert_eq!(
            stored.paired_devices[0].last_endpoint.as_deref(),
            Some("ticket-for-qpc")
        );
    }

    /// D80: a graph that opens listed pairs by its carrier key and its
    /// listed seat's pre-key; the root stays the persona master.
    #[test]
    fn a_listed_graph_pairs_by_its_carrier_key() {
        use crate::sync::graph_keys::GraphKeyGroup;
        use crate::sync::listed_device::ListedCustody;
        use crate::sync::listed_device::tests::{custody, publish_elsewhere};
        let directory = tempfile::tempdir().unwrap();
        let path = configured(directory.path());
        let data = directory.path().join("data");
        let (host, wallet) = custody(&directory.path().join("custody"));
        let listed = ListedCustody {
            custody: host.clone(),
            wallet: wallet.clone(),
        };
        let facts = || {
            pairing_facts(host.as_ref(), Some(&listed), directory.path(), &profile(), Some(&data))
                .unwrap()
                .unwrap()
        };
        let attested = facts();
        publish_elsewhere(&host, &wallet);
        let listed_facts = facts();
        let sync = OwnerSettings::load(&path).unwrap().sync.unwrap();
        let store = graph_store_path(&data, &sync, listed_facts.graph);
        let device = listed.open(listed_facts.graph, &store).unwrap().unwrap();
        let carrier = personae::CarrierKeypair::keypair(&device.carrier().unwrap()).public_key();
        assert_eq!(listed_facts.node_id, carrier.to_bytes());
        assert_ne!(listed_facts.node_id, attested.node_id);
        assert_eq!(listed_facts.root, attested.root);
        let writer = device.writer().unwrap();
        let seat = GraphKeyGroup::open_listed(
            &writer,
            &device.agreement().unwrap(),
            listed_facts.graph,
            &store.with_extension("listed-keys"),
        )
        .unwrap();
        assert!(seat.publish.is_none(), "the facts made the seat the host opens");
        assert_eq!(listed_facts.prekey, hex(seat.group.published_bundle()));
        let bundle = stickleback::GroupPrekeyBundle::from_bytes(seat.group.published_bundle());
        let listed_seat = bundle.unwrap().listed_seat().unwrap().unwrap();
        assert_eq!(listed_seat.author, writer.public_key());
    }
}
