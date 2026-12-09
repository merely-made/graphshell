// Copyright 2026 Mark Alan Boykin
// SPDX-License-Identifier: MPL-2.0

use super::*;

#[test]
fn encrypted_first_device_serves_causal_history_and_declared_custody_on_open() {
    let root = tempfile::tempdir().unwrap();
    let status = Command::new(std::env::current_exe().unwrap())
        .args([
            "--exact",
            "first_device::cold_encrypted_owner_child",
            "--ignored",
            "--nocapture",
        ])
        .env(ROOT, root.path())
        .env(ENDPOINT, endpoint())
        .env("XDG_DATA_HOME", root.path().join("app-data"))
        .env("LOCALAPPDATA", root.path().join("app-data"))
        .status()
        .unwrap();
    assert!(status.success());
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
#[ignore = "spawned by the first-device regression in a temporary owner directory"]
async fn cold_encrypted_owner_child() {
    use castellan_client::custody_client::CustodyClient;
    use mere_resident::settings::{OwnerSettings, SyncSettings, default_app_dir, settings_path};
    use ostiary::declaration::{CustodyOperation, NamePattern};

    let root = PathBuf::from(std::env::var_os(ROOT).unwrap());
    let address = std::env::var(ENDPOINT).unwrap();
    let mut config = options(&root, &address);
    let profile = ProfileId("v35-fixture".into());
    castellan::custody::os_kek::install_memory_os_kek(&root);
    castellan::custody::wallet::ensure_wallet_state(&root, owner(), "first device").unwrap();
    let app_dir = default_app_dir();
    assert!(app_dir.starts_with(&root));
    // The first device names itself, or it holds no device key (D97).
    let owner = OwnerSettings {
        device_label: Some("first device".into()),
        sync: Some(SyncSettings {
            graph: "encrypted-first-device".into(),
            encrypted: true,
            ..Default::default()
        }),
        ..Default::default()
    };
    owner.save(&settings_path(&app_dir, &profile)).unwrap();
    config
        .declaration
        .routes
        .push(NamePattern::exact("custody"));
    config
        .declaration
        .custody
        .operations
        .insert(CustodyOperation::Status);
    let mut attached = ReservoirAttachment::open_with(
        config.clone(),
        || async { Ok(identity()) },
        |routes| async {
            use mere_resident::domain_registry::{Authority, DomainRegistration, DomainRegistry};
            let registration = DomainRegistration::new(
                DOMAIN,
                config.application.clone(),
                "v1",
                Authority::graph(validator(Arc::new(AtomicUsize::new(0)))),
            )
            .with_causal_history();
            let registry = DomainRegistry::new()
                .register(registration)
                .map_err(|e| e.to_string())?;
            routes.with_registry(&registry).map_err(|e| e.to_string())
        },
    )
    .await
    .unwrap();
    assert!(attached.is_embedded());
    let opened = attached.client_mut().open_session().await.unwrap();
    let graph = opened
        .descriptor
        .projections
        .iter()
        .find(|p| p.request.session.0 == mere_overmap::wire::MERE_GRAPH)
        .unwrap();
    assert!(
        !attached
            .client_mut()
            .snapshot(graph.request.clone())
            .await
            .unwrap()
            .presentation
            .bindings
            .is_empty()
    );
    let mut custody =
        CustodyClient::open_declared_at(&address, config.application, config.declaration)
            .await
            .unwrap();
    assert_eq!(custody.status().await.unwrap().profile, Some(profile));
    drop(custody);
    attached.close().await.unwrap();
}
