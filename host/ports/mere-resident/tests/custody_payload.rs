// Copyright 2026 Mark Alan Boykin
// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.
// SPDX-License-Identifier: MPL-2.0
//! Actual admitted IPC with a wallet epoch. No keys cross the custody wire.
use castellan::authority::PersonaeHost;
use castellan::custody::{
    IdentityStorage, IdentityVault, Profile, SealedProfileStorage,
};
use mere_resident::door::app_broker::AppEndpointCatalog;
use mere_resident::door::app_broker::serve_app_broker;
use dramatis_resident::keeper::Keeper;
use eidetic::{Hash, PayloadSealer};
use djinn::door::app_admission::{AllowedAppRoutes, AppRouteGrants};
use ostiary::app_admission::AppId;
use castellan_client::custody::{CustodyAnswer, CustodyCall, CustodyRefusal};
use castellan_client::custody_client::{CustodyClient, CustodyClientError};
use castellan_client::custody_identity::CustodyIdentity;
use castellan_client::custody_payload::{
        MAX_PAYLOAD_BYTES, PayloadBytes, PayloadOperation, PayloadRequest, PayloadResult,
    };
use dramatis::view::{VaultLockView, VaultProtectionView};
use personae::carry::PersonaChainRoot;
use personae::{Ed25519Keypair, IdentityProvider, ProfileId};
use std::{sync::Arc, time::Duration};

#[tokio::test(flavor = "multi_thread")]
async fn private_payloads_use_bound_custody_and_survive_epoch_rotation() {
    let root = tempfile::tempdir().unwrap();
    let owner = PersonaChainRoot(Ed25519Keypair::from_seed([0x51; 32]).public_key().to_bytes());
    let persona = owner.persona_id();
    castellan::custody::os_kek::install_memory_os_kek(root.path());
    castellan::custody::wallet::ensure_wallet_state(root.path(), owner, "Retained fixture")
        .unwrap();
    let profile = Profile::new(
        ProfileId("family".into()),
        "Family",
        Ed25519Keypair::from_seed([0x51; 32]),
    );
    let storage = SealedProfileStorage::open_with_key(root.path().join("vault"), [0x62; 32]);
    storage
        .enroll_passphrase(b"isolated retained-content fixture")
        .unwrap();
    storage.save_profile(&profile).unwrap();
    let host = Arc::new(PersonaeHost::new(
        IdentityVault::with_profile(storage, profile),
        None,
        VaultProtectionView::OsProtected,
    ));
    let keeper = Arc::new(Keeper::new(host.clone()));
    keeper
        .configure_payload_custody(
            ProfileId("family".into()),
            persona,
            root.path().to_path_buf(),
        )
        .unwrap();
    let grants = AppRouteGrants::new(AllowedAppRoutes::none());
    mere_resident::custody::grant(&grants).unwrap();
    let mut owner: Vec<ostiary::declaration::AppGrant> =
        serde_json::from_str(include_str!("fixtures/owner_applications.json")).unwrap();
    for app in ["graphshell", "fixture-app"] {
        owner.push(mere_resident::applications::grant_for(&AppId::new(app), &payload_declaration(), None));
    }
    mere_resident::applications::install(&grants, owner);
    #[cfg(unix)]
    let endpoint = root
        .path()
        .join("custody.sock")
        .to_string_lossy()
        .to_string();
    #[cfg(windows)]
    let endpoint = format!(r"\\.\pipe\retained-custody-{}", uuid::Uuid::new_v4());
    let server = tokio::spawn({
        let endpoint = endpoint.clone();
        async move {
            serve_app_broker(
                &endpoint,
                keeper,
                grants,
                60_000,
                None,
                AppEndpointCatalog::default(),
            )
            .await
        }
    });
    let mut client = None;
    for _ in 0..100 {
        if let Ok(opened) = CustodyClient::open_declared_at(&endpoint, AppId::new("turnstone"), turnstone_declaration()).await {
            client = Some(opened);
            break;
        }
        tokio::time::sleep(Duration::from_millis(20)).await;
    }
    let mut client = client.expect("custody starts");
    let clear = b"private retained cafe passage";
    let request = PayloadRequest {
        custody_epoch: None,
        profile: ProfileId("family".into()),
        master: host.master_public_key().to_bytes(),
        content_hash: Hash::of(clear),
        operation: PayloadOperation::Seal {
            bytes: PayloadBytes(clear.to_vec()),
        },
    };
    let CustodyAnswer::Payload {
        result: PayloadResult::Sealed { bytes, marker },
    } = client
        .call(CustodyCall::Payload(request.clone()))
        .await
        .unwrap()
    else {
        panic!("sealed response expected")
    };
    assert_ne!(bytes.0, clear);
    // Both product hosts retain private sources through custody. They use
    // distinct authenticated app scopes even under the same wallet/profile.
    let mut graphshell = CustodyClient::open_declared_at(&endpoint, AppId::new("graphshell"), payload_declaration())
        .await
        .unwrap();
    let CustodyAnswer::Payload {
        result:
            PayloadResult::Sealed {
                bytes: graphshell_bytes,
                marker: graphshell_marker,
            },
    } = graphshell
        .call(CustodyCall::Payload(request.clone()))
        .await
        .expect("Graphshell has its own retained-content custody scope")
    else {
        panic!("Graphshell sealed response expected")
    };
    let graphshell_read = PayloadRequest {
        operation: PayloadOperation::Unseal {
            bytes: graphshell_bytes,
            marker: graphshell_marker,
        },
        ..request.clone()
    };
    assert!(matches!(
        graphshell.call(CustodyCall::Payload(graphshell_read.clone())).await.unwrap(),
        CustodyAnswer::Payload { result: PayloadResult::Clear { bytes } } if bytes.0 == clear
    ));
    assert!(
        client
            .call(CustodyCall::Payload(graphshell_read))
            .await
            .is_err(),
        "Turnstone cannot unseal Graphshell's retained bytes"
    );
    let turnstone_read = PayloadRequest {
        operation: PayloadOperation::Unseal {
            bytes: bytes.clone(),
            marker: marker.clone(),
        },
        ..request.clone()
    };
    assert!(
        graphshell
            .call(CustodyCall::Payload(turnstone_read))
            .await
            .is_err(),
        "Graphshell cannot unseal Turnstone's retained bytes"
    );
    let ordinary_wallet_sealer =
        castellan::custody::wallet::epoch_sealer_for_persona(root.path(), persona)
            .unwrap()
            .unwrap();
    assert!(
        ordinary_wallet_sealer
            .unseal(&Hash::of(clear), &marker, &bytes.0)
            .is_err(),
        "retained-content ciphertext is bound to its app/profile lane"
    );
    // Compatibility input uses the pre-existing Turnstone AAD and the actual
    // wallet cipher independently of the broker's current scope selection.
    let legacy_scope = serde_json::to_vec(&(
        "turnstone.retained-clips/custody-v1",
        "family",
        &request.master,
    ))
    .unwrap();
    let (legacy_bytes, legacy_marker) = ordinary_wallet_sealer
        .with_scope(legacy_scope)
        .seal(&Hash::of(clear), clear)
        .unwrap();
    let legacy_read = PayloadRequest {
        operation: PayloadOperation::Unseal {
            bytes: PayloadBytes(legacy_bytes),
            marker: legacy_marker,
        },
        ..request.clone()
    };
    assert!(
        matches!(client.call(CustodyCall::Payload(legacy_read)).await.unwrap(),
        CustodyAnswer::Payload { result: PayloadResult::Clear { bytes } } if bytes.0 == clear),
        "existing Turnstone-scoped ciphertext remains readable"
    );
    let sealed_epoch = marker.epoch;
    let read = PayloadRequest {
        custody_epoch: None,
        operation: PayloadOperation::Unseal {
            bytes: bytes.clone(),
            marker: marker.clone(),
        },
        ..request.clone()
    };
    assert!(
        matches!(client.call(CustodyCall::Payload(read.clone())).await.unwrap(), CustodyAnswer::Payload { result: PayloadResult::Clear { bytes } } if bytes.0 == clear)
    );
    // Declaring the operation does not give an application a seal scope.
    let mut other = CustodyClient::open_declared_at(&endpoint, AppId::new("fixture-app"), payload_declaration())
        .await
        .unwrap();
    assert!(matches!(
        other.call(CustodyCall::Payload(read.clone())).await,
        Err(CustodyClientError::Refused(CustodyRefusal::NotServed))
    ));
    for bad in [
        PayloadRequest {
            custody_epoch: Some(castellan_client::custody::CustodyEpoch {
                instance: "a-different-custodian".into(),
                generation: 1,
            }),
            ..read.clone()
        },
        PayloadRequest {
            custody_epoch: None,
            profile: ProfileId("foreign".into()),
            ..read.clone()
        },
        PayloadRequest {
            custody_epoch: None,
            master: [3; 32],
            ..read.clone()
        },
        PayloadRequest {
            custody_epoch: None,
            content_hash: Hash::of(b"wrong"),
            ..read.clone()
        },
        PayloadRequest {
            custody_epoch: None,
            operation: PayloadOperation::Unseal {
                bytes: PayloadBytes(b"altered".to_vec()),
                marker: marker.clone(),
            },
            ..read.clone()
        },
        PayloadRequest {
            custody_epoch: None,
            operation: PayloadOperation::Seal {
                bytes: PayloadBytes(vec![0; MAX_PAYLOAD_BYTES + 1]),
            },
            ..request.clone()
        },
    ] {
        assert!(client.call(CustodyCall::Payload(bad)).await.is_err());
    }
    // Reconnect through the actual synchronous identity adapter on its actor.
    let identity_endpoint = endpoint.clone();
    let reader = tokio::task::spawn_blocking(move || {
        CustodyIdentity::connect_declared_at_timeout(&identity_endpoint, "turnstone", turnstone_declaration(), Duration::from_secs(10)).unwrap()
    })
    .await
    .unwrap();
    let mut wallet = sporran::wallet_store::load_persona_wallet(root.path(), persona)
        .unwrap()
        .unwrap();
    let previous_head = wallet.private_epoch_head;
    wallet.private_epoch_head = sporran::KeyEpochId::new();
    sporran::wallet_store::save_persona_wallet(root.path(), &wallet).unwrap();
    assert!(matches!(
        client.call(CustodyCall::Payload(request.clone())).await,
        Err(CustodyClientError::Refused(CustodyRefusal::Locked))
    ));
    assert!(
        matches!(client.call(CustodyCall::Payload(read.clone())).await.unwrap(), CustodyAnswer::Payload { result: PayloadResult::Clear { bytes } } if bytes.0 == clear),
        "historical reads do not require an available writing head"
    );
    wallet.private_epoch_head = previous_head;
    sporran::wallet_store::save_persona_wallet(root.path(), &wallet).unwrap();
    wallet.private_epoch_head = sporran::KeyEpochId::new();
    castellan::custody::wallet::stage_persona_private_epoch(
        root.path(),
        persona,
        wallet.private_epoch_head,
        b"rotated retained fixture epoch",
    )
    .unwrap();
    sporran::wallet_store::save_persona_wallet(root.path(), &wallet).unwrap();
    let (reader, new_marker) = tokio::task::spawn_blocking(move || {
        assert_eq!(
            reader.unseal(&Hash::of(clear), &marker, &bytes.0).unwrap(),
            clear
        );
        let (_, new_marker) = reader.seal(&Hash::of(clear), clear).unwrap();
        (reader, new_marker)
    })
    .await
    .unwrap();
    assert_ne!(new_marker.epoch, sealed_epoch);
    host.lock_vault().unwrap();
    // A fresh custody connection must not need projection admission or door
    // keys after the vault locks. It may read status, but cannot release data.
    let mut locked_client = CustodyClient::open_declared_at(&endpoint, AppId::new("turnstone"), turnstone_declaration())
        .await
        .expect("custody remains reachable while locked");
    assert_eq!(
        locked_client.status().await.unwrap().lock,
        VaultLockView::Locked
    );
    assert!(matches!(
        locked_client.call(CustodyCall::Payload(read.clone())).await,
        Err(CustodyClientError::Refused(CustodyRefusal::Locked))
    ));
    assert!(matches!(
        client.call(CustodyCall::Payload(read)).await,
        Err(CustodyClientError::Refused(CustodyRefusal::Locked))
    ));
    tokio::task::spawn_blocking(move || assert!(reader.seal(&Hash::of(clear), clear).is_err()))
        .await
        .unwrap();
    server.abort();
}

/// The retained fixture wallet's padlock passphrase: public, synthetic, test-only.
#[cfg(unix)]
const RETAINED_WALLET_TEST_PASSPHRASE: &str = "public synthetic retained wallet padlock (test only)";

/// Explicit process fixture only. The caller owns this marked disposable root.
#[cfg(unix)]
#[test]
#[ignore]
fn retained_custody_receipt_host() {
    use std::os::unix::fs::MetadataExt;
    use dramatis_resident::custodian::InstalledCustodian;
    use dramatis_resident::custody_host::{remote::RemoteHost, ResidentCustody};

    let root = std::path::PathBuf::from(std::env::var_os("EIDETIC_CUSTODY_FIXTURE_ROOT").expect("fixture root"));
    let endpoint = std::path::PathBuf::from(std::env::var_os("EIDETIC_CUSTODY_FIXTURE_ENDPOINT").expect("fixture endpoint"));
    let meta = std::fs::symlink_metadata(&root).expect("fixture root metadata");
    assert!(root.is_absolute() && root != std::path::Path::new("/") && root.canonicalize().unwrap() == root);
    assert!(meta.is_dir() && !meta.file_type().is_symlink() && meta.uid() == custody_wire::peer::effective_uid() && meta.mode() & 0o077 == 0, "private owned root required");
    assert_eq!(std::fs::read(root.join("fixture-marker")).unwrap(), b"eidetic-retention-20261019\n");
    assert_eq!(endpoint, root.join("app.sock"), "endpoint must be inside the fixture root");
    assert!(std::fs::symlink_metadata(&endpoint).is_err_and(|e| e.kind() == std::io::ErrorKind::NotFound), "endpoint already exists");
    fn reject_symlinks(path: &std::path::Path) {
        for entry in std::fs::read_dir(path).unwrap() {
            let entry = entry.unwrap();
            let ty = entry.file_type().unwrap();
            assert!(!ty.is_symlink(), "symlink in fixture root");
            if ty.is_dir() { reject_symlinks(&entry.path()); }
        }
    }
    reject_symlinks(&root);
    let state = root.join("custodian");
    let create = !state.exists();
    if create {
        for entry in std::fs::read_dir(&root).unwrap() {
            let name = entry.unwrap().file_name();
            assert!(name == "fixture-marker" || name == "fixture.lock", "unrecognized content in new fixture root");
        }
    } else {
        assert_eq!(std::fs::read(state.join("initialized")).unwrap(), b"receipt-fixture-v1\n", "incomplete fixture state");
    }
    let profiles = [("family", "Family", [0x51; 32])];
    let fixture = djinn_custodian::fixture::receipt(&root, djinn_custodian::fixture::Spec {
        passphrase: "public synthetic receipt fixture", profiles: &profiles,
        grants: serde_json::json!([
            {"operation":"status"}, {"operation":"lock"}, {"operation":"unlock"},
            {"operation":"snapshot"}, {"operation":"wallet", "consent":"none"},
            {"operation":"payload", "consent":"none"}
        ]), consent: "deny", mechanism: None, agent: false,
    }, create).unwrap();
    let owner = PersonaChainRoot(Ed25519Keypair::from_seed([0x51; 32]).public_key().to_bytes());
    let persona = owner.persona_id();
    // Each run is its own process, so the wallet's root sits under a
    // passphrase padlock, not an in-memory store (custody D5, D9).
    if create {
        castellan::custody::wallet::create_wallet_padlock_with_passphrase(&fixture.wallet, RETAINED_WALLET_TEST_PASSPHRASE).unwrap();
        castellan::custody::wallet::ensure_wallet_state(&fixture.wallet, owner, "Retained process fixture").unwrap();
        std::fs::write(state.join("initialized"), b"receipt-fixture-v1\n").unwrap();
    } else {
        use sporran::wallet_store as store;
        let data = &fixture.wallet;
        assert!(castellan::custody::wallet::unlock_wallet_with_passphrase(data, RETAINED_WALLET_TEST_PASSPHRASE).unwrap(), "missing wallet padlock");
        assert!(castellan::custody::wallet::load_identity_seed_read_only(data).unwrap().is_some(), "missing wallet seed");
        let identity = store::load_identity_wallet(data).unwrap().expect("missing identity wallet");
        assert_eq!(identity.personas.len(), 1);
        assert_eq!(identity.personas[0].persona_id, persona);
        assert!(store::load_device_roster(data).unwrap().is_some(), "missing roster");
        let wallet = store::load_persona_wallet(data, persona).unwrap().expect("missing persona wallet");
        assert_eq!(wallet.persona_id, persona);
        assert!(store::persona_epoch_bridge_path(data, persona).is_file(), "missing epoch bridge");
    }
    if !create {
        let direct = fixture.direct("public synthetic receipt fixture", "family").expect("existing fixture profile must open");
        assert_eq!(direct.master_public_key(), Ed25519Keypair::from_seed([0x51; 32]).public_key(), "existing fixture identity differs");
    }
    let installed = InstalledCustodian::from_path(&fixture.client_file, false).unwrap();
    let remote = RemoteHost::connect(installed).unwrap();
    remote.unlock_with_passphrase(b"public synthetic receipt fixture").unwrap();
    assert_eq!(remote.master_public_key(), Ed25519Keypair::from_seed([0x51; 32]).public_key());
    assert_eq!(remote.wallet_public(&fixture.wallet).unwrap().personas, vec![persona]);
    assert!(remote.custody_epoch().unwrap().is_some());
    let keeper = Arc::new(Keeper::new(remote));
    keeper.configure_payload_custody(ProfileId("family".into()), persona, fixture.wallet.clone()).unwrap();
    let grants = AppRouteGrants::new(AllowedAppRoutes::none());
    mere_resident::custody::grant(&grants).unwrap();
    mere_resident::applications::install(&grants, serde_json::from_str(include_str!("fixtures/owner_applications.json")).unwrap());
    tokio::runtime::Builder::new_multi_thread().worker_threads(2).enable_all().build().unwrap()
        .block_on(serve_app_broker(endpoint.to_str().unwrap(), keeper, grants, 60_000, None, AppEndpointCatalog::default())).unwrap();
}

#[cfg(unix)]
mod custody_receipt_tests;

/// Turnstone's custody declaration, as Turnstone sends it: payload sealing
/// keys its scope by the `turnstone` label, and that label is admitted by
/// declaration under Mere's default grants.
/// Status and retained-content payloads, and nothing else.
fn payload_declaration() -> ostiary::declaration::AppDeclaration {
    use ostiary::declaration::{AppDeclaration, CustodyOperation, NamePattern};
    let mut declaration = AppDeclaration {
        routes: vec![NamePattern::exact("custody")],
        ..AppDeclaration::default()
    };
    declaration.custody.operations = [CustodyOperation::Status, CustodyOperation::Payload].into();
    declaration
}

fn turnstone_declaration() -> ostiary::declaration::AppDeclaration {
    use ostiary::declaration::{AppDeclaration, CustodyOperation, NamePattern};
    let mut declaration = AppDeclaration {
        routes: vec![NamePattern::exact("custody")],
        ..AppDeclaration::default()
    };
    declaration.custody.operations = [
        CustodyOperation::Status,
        CustodyOperation::WatchLock,
        CustodyOperation::Release,
        CustodyOperation::Attest,
        CustodyOperation::Payload,
    ]
    .into();
    declaration
}
