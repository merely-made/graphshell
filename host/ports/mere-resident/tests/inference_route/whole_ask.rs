// SPDX-License-Identifier: MPL-2.0

use super::*;
use distillery::inference::InferenceObservation;
use eidetic::models::inference::InferenceRunStatus;
use mere_resident::{
    settings::{SyncSettings, hex32},
    sync::personal_sync_host::{PersonalSyncHost, PersonalSyncHostConfig},
    whole_ask::{ALPN, Reply, Request, exchange},
};
use pandect::personal_sync::{SyncRoster, SyncSelection};
use personae::{IdentityProvider, InMemoryProvider};
use transport::{Alpn, P2pandaTransport, Transport};

async fn start_executor(
    root: &std::path::Path,
    keys: Vec<String>,
    relay_urls: Vec<transport::p2panda_transport::RelayUrl>,
) -> (DjinnResident, Arc<PersonalSyncHost>) {
    let data = root.join("data");
    let (_, identity) = open_vault(root);
    write_device_settings(&data, Some(lending()));
    let row = save_library(&data).await;
    let graph = [71; 32];
    let settings = OwnerSettings {
        inference: Some(InferenceLaneSettings {
            agent_endpoints: keys,
            embedding: None,
            recall: Default::default(),
            model: InferenceModelSettings::Library {
                row: row.to_string(),
                device: mere_resident::settings::InferenceDeviceSettings::Cpu,
                weight_cache: None,
                max_tokens: 8,
            },
        }),
        sync: Some(SyncSettings {
            graph: "whole-ask-test".into(),
            ..Default::default()
        }),
        ..owner(Some(lane()))
    };
    let mut executor = DjinnResident::open_deferred_inference(
        &identity,
        &data,
        &profile(),
        settings,
        mere_resident::resident::MeshAuthor::Resident,
    )
    .await
    .unwrap();
    let custody = executor.blobs();
    custody
        .bind_scope(transport::BlobScope::new(graph))
        .await
        .unwrap();
    let host = Arc::new(
        PersonalSyncHost::open_with_blob_custody(
            &identity,
            PersonalSyncHostConfig {
                graph,
                store_path: root.join("personal.redb"),
                roster: SyncRoster::new([identity.master_public_key().to_bytes()]),
                selection: SyncSelection::default(),
                peer_tickets: vec![],
                peer_hints: vec![],
                paired_nodes: vec![],
                relay_urls,
            },
            custody.blobs(),
            custody.authorizer(),
        )
        .await
        .unwrap(),
    );
    drop(custody);
    if !host.key_group_exists().await.unwrap() {
        host.enable_encryption().await.unwrap();
    }
    executor
        .start_inference(&identity, Some(host.clone()))
        .await
        .unwrap();
    (executor, host)
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn lost_ack_retries_once_and_a_second_agent_reads_the_finished_ask() {
    let tmp = tempfile::tempdir().unwrap();
    let key_a = InMemoryProvider::from_seed([31; 32])
        .derived_keypair(b"agent")
        .unwrap();
    let key_b = InMemoryProvider::from_seed([32; 32])
        .derived_keypair(b"agent")
        .unwrap();
    let a = P2pandaTransport::builder_for(&key_a).bind().await.unwrap();
    let b = P2pandaTransport::builder_for(&key_b).bind().await.unwrap();
    let keys = [&key_a, &key_b].map(|k| hex32(&k.public_key().to_bytes()));
    let (executor, host) = start_executor(tmp.path(), keys.to_vec(), vec![]).await;
    let model = executor.inference().unwrap().lane();
    let mut observations = model
        .enable_observations(
            "whole-ask".into(),
            apparatus_core::RetentionLimits {
                max_records: 64,
                max_bytes: 65536,
                max_age: Duration::from_secs(90),
            },
        )
        .unwrap();
    let ticket = host.ticket().await.unwrap();
    let target = a.add_peer_ticket(&ticket).await.unwrap();
    assert_eq!(b.add_peer_ticket(&ticket).await.unwrap(), target);
    tokio::time::timeout(Duration::from_secs(20), async {
        while model.runs().session.is_none() {
            tokio::time::sleep(Duration::from_millis(10)).await;
        }
    })
    .await
    .unwrap();
    let id = uuid::Uuid::from_u128(123);
    let ask = Request::Submit {
        request_id: id,
        question: "t4".into(),
    };
    let mut lost = a.connect(target, Alpn::new(ALPN)).await.unwrap();
    notochord::write_frame(&mut lost, &serde_json::to_vec(&ask).unwrap(), 1 << 17)
        .await
        .unwrap();
    // Observe acceptance at the worker, then discard the connection without reading its ack.
    tokio::time::timeout(Duration::from_secs(20), async {
        while model.runs().runs.is_empty() {
            tokio::time::sleep(Duration::from_millis(10)).await;
        }
    })
    .await
    .unwrap();
    drop(lost);
    let (first, second) = tokio::join!(exchange(&a, target, &ask), exchange(&a, target, &ask));
    let receipt = first.unwrap();
    assert_eq!(receipt, second.unwrap());
    let Reply::Accepted {
        run,
        executor: device,
    } = receipt
    else {
        panic!("expected durable acceptance")
    };
    assert_eq!(device, hex32(&host.node_id()));
    let changed = Request::Submit {
        request_id: id,
        question: "different".into(),
    };
    assert!(matches!(
        exchange(&a, target, &changed).await.unwrap(),
        Reply::Refused { .. }
    ));
    a.close().await.unwrap();
    let result = wait_run(model, &run, |r| r.state.is_terminal(), false).await;
    assert_eq!(result.state, RunStateV1::Finished);
    assert!(!result.text.is_empty());
    let get = Request::Get {
        run: run.clone(),
        offset: 0,
    };
    assert_eq!(
        exchange(&b, target, &get).await.unwrap(),
        Reply::Result {
            run,
            state: InferenceRunStatus::Finished,
            text: result.text,
            next_offset: None,
            error: None,
        }
    );
    let events = model.read_observations(&mut observations, 64).unwrap();
    for phase in [
        InferenceObservation::Queued,
        InferenceObservation::WorkerStarted,
        InferenceObservation::RunFinished,
    ] {
        assert_eq!(
            events.records.iter().filter(|e| e.payload == phase).count(),
            1,
            "{phase:?}"
        );
    }
    let unknown_key = InMemoryProvider::from_seed([33; 32])
        .derived_keypair(b"agent")
        .unwrap();
    let unknown = P2pandaTransport::builder_for(&unknown_key)
        .bind()
        .await
        .unwrap();
    unknown.add_peer_ticket(&ticket).await.unwrap();
    assert!(exchange(&unknown, target, &get).await.is_err());
    unknown.close().await.unwrap();
    b.close().await.unwrap();
    drop(host);
    executor.shutdown().await.unwrap();

    // A fresh resident has no live request cache. The original sender can
    // recover precisely the same receipt from the on-disk committed run.
    let (reopened, host) = start_executor(tmp.path(), keys.to_vec(), vec![]).await;
    let client = P2pandaTransport::builder_for(&key_a).bind().await.unwrap();
    let reopened_id = client
        .add_peer_ticket(&host.ticket().await.unwrap())
        .await
        .unwrap();
    assert_eq!(reopened_id, target);
    let lane = reopened.inference().unwrap().lane();
    let mut reader = lane
        .enable_observations(
            "reopened".into(),
            apparatus_core::RetentionLimits {
                max_records: 16,
                max_bytes: 8192,
                max_age: Duration::from_secs(60),
            },
        )
        .unwrap();
    let replay = exchange(&client, reopened_id, &ask).await.unwrap();
    let Request::Get { run, .. } = get else {
        unreachable!()
    };
    assert_eq!(
        replay,
        Reply::Accepted {
            run,
            executor: device
        }
    );
    assert!(
        lane.read_observations(&mut reader, 16)
            .unwrap()
            .records
            .is_empty()
    );
    client.close().await.unwrap();
    drop(host);
    reopened.shutdown().await.unwrap();
}

/// Temporary fixture for a physical executor. The operator supplies only public
/// agent keys. The test-owned profile, model and listener die with the fixture.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
#[ignore = "requires two external whole-ask clients"]
async fn serve_whole_ask_on_a_physical_executor() {
    let keys: Vec<String> = std::env::var("WHOLE_ASK_PUBLIC_KEYS")
        .unwrap()
        .split(',')
        .map(String::from)
        .collect();
    assert_eq!(keys.len(), 2);
    let receipt_dir = std::path::PathBuf::from(std::env::var_os("WHOLE_ASK_RECEIPT_DIR").unwrap());
    let tmp = tempfile::tempdir().unwrap();
    let relay_urls = std::env::var("WHOLE_ASK_TEST_RELAY")
        .ok()
        .map(|url| url.parse().unwrap())
        .into_iter()
        .collect();
    let (executor, host) = start_executor(tmp.path(), keys, relay_urls).await;
    let lane = executor.inference().unwrap().lane();
    let mut cursor = lane
        .enable_observations(
            "physical".into(),
            apparatus_core::RetentionLimits {
                max_records: 64,
                max_bytes: 65536,
                max_age: Duration::from_secs(300),
            },
        )
        .unwrap();
    let endpoint = host.sync_parts().unwrap().0;
    let wire_protocol =
        p2panda_core::Hash::digest([ALPN.as_bytes(), &endpoint.network_id()].concat());
    std::fs::write(receipt_dir.join("alpn"), hex32(wire_protocol.as_bytes())).unwrap();
    std::fs::write(receipt_dir.join("executor-id"), hex32(&host.node_id())).unwrap();
    if std::env::var_os("WHOLE_ASK_TEST_RELAY").is_some() {
        tokio::time::timeout(
            Duration::from_secs(90),
            endpoint.endpoint().await.unwrap().online(),
        )
        .await
        .expect("executor failed to join its selected relay");
    }
    drop(endpoint);
    let staged = receipt_dir.join("ticket.pending");
    std::fs::write(&staged, host.ticket().await.unwrap()).unwrap();
    std::fs::rename(staged, receipt_dir.join("ticket")).unwrap();
    tokio::time::timeout(Duration::from_secs(300), async {
        while !receipt_dir.join("picked-up").exists() {
            tokio::time::sleep(Duration::from_millis(100)).await;
        }
    })
    .await
    .expect("external client did not finish pickup");
    let events = lane.read_observations(&mut cursor, 64).unwrap();
    let starts = events
        .records
        .iter()
        .filter(|e| e.payload == InferenceObservation::WorkerStarted)
        .count();
    assert_eq!(starts, 1);
    let runs = lane.runs().runs;
    assert_eq!(runs.len(), 1);
    assert_eq!(runs[0].state, RunStateV1::Finished);
    std::fs::write(
        receipt_dir.join("executor.json"),
        serde_json::to_vec_pretty(&serde_json::json!({
            "worker_starts": starts, "run": runs[0].run, "text": runs[0].text, "fixture_model": true
        }))
        .unwrap(),
    )
    .unwrap();
    drop(host);
    executor.shutdown().await.unwrap();
}
