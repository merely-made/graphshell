// Copyright 2026 Mark Alan Boykin
// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.
// SPDX-License-Identifier: MPL-2.0

//! Explicit synthetic Djinn custody fixture. Never opens the user's vault.
use castellan::{
    authority::PersonaeHost,
    custody::{
        IdentityStorage, IdentityVault, Profile, SealedProfileStorage,
        wallet::{bootstrap_wallet_state, create_wallet_padlock_with_passphrase},
    },
};
use castellan_client::custody_client::CustodyClient;
use djinn::door::app_admission::{AllowedAppRoutes, AppRouteGrants};
use dramatis::view::VaultProtectionView;
use dramatis_resident::keeper::Keeper;
use mere_resident::door::app_broker::AppEndpointCatalog;
use mere_resident::door::app_broker::serve_app_broker;
use ostiary::app_admission::AppId;
use personae::carry::PersonaChainRoot;
use personae::{Ed25519Keypair, ProfileId};
use std::{path::PathBuf, sync::Arc, time::Duration};

/// The synthetic wallet's padlock passphrase: public, test-only, never a user's.
const FIXTURE_WALLET_TEST_PASSPHRASE: &str = "Tucket synthetic custody receipt wallet (test only)";

#[tokio::main]
async fn main() {
    let args: Vec<_> = std::env::args().skip(1).collect();
    assert_eq!(
        args.len(),
        3,
        "usage: tucket-custody-receipt-host <endpoint> <new-root> <unlocked|locked|no-wallet|woodshed-practice>"
    );
    let endpoint = args[0].clone();
    let root = PathBuf::from(&args[1]);
    assert!(!root.exists(), "fixture root must be new");
    assert!(matches!(
        args[2].as_str(),
        "unlocked" | "locked" | "no-wallet" | "woodshed-practice"
    ));
    std::fs::create_dir_all(&root).unwrap();
    std::fs::write(
        root.join(".tucket-custody-generated"),
        b"isolated synthetic Djinn fixture",
    )
    .unwrap();
    let storage = SealedProfileStorage::open_with_key(root.join("vault"), [0x3d; 32]);
    storage
        .enroll_passphrase(b"Tucket synthetic custody receipt")
        .unwrap();
    let master = Ed25519Keypair::from_seed([0x5c; 32]);
    let owner = PersonaChainRoot(master.public_key().to_bytes());
    let profile = Profile::new(ProfileId("default".into()), "Tucket custody receipt", master);
    storage.save_profile(&profile).unwrap();
    let wallet_root = root.join("wallet");
    let has_wallet = matches!(args[2].as_str(), "unlocked" | "locked");
    if has_wallet {
        // The wallet lives only in this process: a passphrase padlock, held
        // open for it, keys it on every platform (custody D5, D9).
        create_wallet_padlock_with_passphrase(&wallet_root, FIXTURE_WALLET_TEST_PASSPHRASE).unwrap();
        bootstrap_wallet_state(&wallet_root, owner, "Tucket custody fixture").unwrap();
    }
    let host = Arc::new(PersonaeHost::new(
        IdentityVault::open(storage, &profile.id).unwrap(),
        has_wallet.then(|| wallet_root.clone()),
        VaultProtectionView::Passphrase,
    ));
    if args[2] == "locked" {
        host.lock_vault().unwrap();
    }
    let keeper = Arc::new(Keeper::new(host.clone()));
    let grants = AppRouteGrants::new(AllowedAppRoutes::none());
    mere_resident::custody::grant(&grants).unwrap();
    let policy = if args[2] == "woodshed-practice" {
        use ostiary::declaration::{
            AppDeclaration, CustodyOperation as Op, CustodyUse, NamePattern, SaltPattern, SaltUse,
        };
        let woodshed = AppDeclaration {
            routes: vec![NamePattern::exact("custody")],
            custody: CustodyUse {
                operations: [
                    Op::Status,
                    Op::Roster,
                    Op::WatchLock,
                    Op::Release,
                    Op::ChooseProfile,
                ]
                .into(),
                secrets: vec![SaltUse::persona(SaltPattern::Exact(
                    "woodshed.practice-session.seal.v1".into(),
                ))],
                ..CustodyUse::default()
            },
            ..AppDeclaration::default()
        };
        vec![mere_resident::applications::grant_for(
            &AppId::new("woodshed"),
            &woodshed,
            None,
        )]
    } else {
        // Signalman, granted what it declares (`station_custody::declaration`),
        // and the receipt's other application, granted the whole Signalman
        // wallet namespace, which still does not reach a station's keys.
        use ostiary::declaration::{
            AppDeclaration, CustodyOperation as Op, CustodyUse, NamePattern, SaltPattern, SaltUse,
        };
        let declared = |operations: Vec<Op>, namespaces: &[&str]| AppDeclaration {
            routes: vec![NamePattern::exact("custody")],
            custody: CustodyUse {
                operations: operations.into_iter().collect(),
                secrets: namespaces
                    .iter()
                    .map(|namespace| SaltUse::wallet(SaltPattern::Prefix((*namespace).into())))
                    .collect(),
                ..CustodyUse::default()
            },
            ..AppDeclaration::default()
        };
        let signalman = declared(
            vec![
                Op::Status,
                Op::WatchLock,
                Op::Release,
                Op::IssueStationGrant,
                Op::RevokeDevice,
            ],
            &[
                "mere.castellan.reticulum.station/v1",
                "mere.castellan.reticulum.controller/v1",
                "mere/signalman/sited-station-control/v1/",
                "mere/signalman/sited-station-storage/v1/",
                "mere.signalman.tucket.station/v1/",
                "mere.signalman.sennet.station/v1/",
            ],
        );
        let broad = declared(
            vec![Op::Release, Op::Attest, Op::Sign],
            &["mere.signalman."],
        );
        vec![
            mere_resident::applications::grant_for(&AppId::new("signalman"), &signalman, None),
            mere_resident::applications::grant_for(&AppId::new("turnstone"), &broad, None),
        ]
    };
    mere_resident::applications::install(&grants, policy);
    let serving = endpoint.clone();
    let mut server = tokio::spawn(async move {
        serve_app_broker(
            &serving,
            keeper,
            grants,
            60_000,
            None,
            AppEndpointCatalog::default(),
        )
        .await
    });
    let mut ready = false;
    for _ in 0..200 {
        if ostiary::local_endpoint::connect_local(&endpoint)
            .await
            .is_ok()
        {
            ready = true;
            break;
        }
        tokio::time::sleep(Duration::from_millis(25)).await;
    }
    assert!(ready, "custody broker did not bind");
    std::fs::write(root.join("ready"), args[2].as_bytes()).unwrap();
    let mut locked = args[2] == "locked";
    loop {
        tokio::select! {
            result = &mut server => { result.unwrap().unwrap(); break; },
            _ = tokio::time::sleep(Duration::from_millis(25)) => {
                if !locked && root.join("lock").is_file() { host.lock_vault().unwrap(); locked = true; }
                if root.join("stop").is_file() { server.abort(); let _ = server.await; break; }
            }
        }
    }
}
