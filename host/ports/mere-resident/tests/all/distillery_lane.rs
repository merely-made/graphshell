#[path = "../common/mod.rs"]
mod common;

use std::collections::BTreeSet;
use std::sync::Arc;
use std::time::Duration;

use common::{
    lane, lending, now_ms, open_vault, owner, profile, refusal_from, write_device_settings,
};
use distillery::ResidentReceipt;
use mere_resident::resident::DjinnResident;
use mesh::spec::{DeterminismClass, JobSpec};
use mesh::{DevicePolicy, NetworkClass, ResourceId};
use distillery::mesh_host::Step;
use tokio::sync::Notify;

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn the_works_run_a_real_mesh_job_to_completion_and_close_clean() {
    let directory = tempfile::tempdir().expect("temporary resident root");
    let data_root = directory.path().join("data");
    let (_, identity) = open_vault(directory.path());
    write_device_settings(&data_root, Some(lending()));

    let mut resident = DjinnResident::open(
        &identity,
        &data_root,
        &profile(),
        owner(Some(lane())),
        mere_resident::resident::MeshAuthor::Resident,
        transport::BindIps::LOOPBACK,
    )
    .await
    .expect("compose the Djinn resident with its Distillery lane");
    assert!(resident.distillery_enabled());

    let mut works = resident
        .take_distillery()
        .expect("the lane was composed and can be driven");

    let installed = works.authority().host().policy().clone();
    assert_eq!(
        installed,
        DevicePolicy {
            min_idle_ms: 1,
            min_battery_pct: 0,
            max_thermal_c: 0,
            min_network: NetworkClass::Offline,
            max_bandwidth_in_use_kbps: 0,
            quiet_hours: None,
            max_concurrent_jobs: 1,
            allowed_resources: BTreeSet::from([ResourceId::parse("mesh.blake3/v1").unwrap()]),
            accepted_checkpoints: BTreeSet::from([mesh::CheckpointClass::Restart]),
            reclaim_grace_ms: 0,
            supervises_leases: true,
        },
        "the installed policy must be exactly the device's stated posture"
    );
    assert_ne!(
        installed,
        DevicePolicy::permissive(),
        "a lane that fell back to permissive() would lend on nobody's authority"
    );
    assert_eq!(
        installed.allowed_resources,
        BTreeSet::from([ResourceId::parse("mesh.blake3/v1").unwrap()]),
        "the stated allowed_resources must reach the installed policy, not just parse"
    );
    assert_eq!(
        works.authority().host().me(),
        works.author(),
        "the works speak as the profile's derived mesh author"
    );
    assert!(
        works.model_library().is_none(),
        "a lane that stated no trainer must not have opened a model library"
    );

    let input = works
        .space()
        .put(b"djinn distillery mash")
        .await
        .expect("stage the job input");
    works
        .post_job(
            JobSpec::simple(
                ResourceId::parse("mesh.blake3/v1").unwrap(),
                "payload",
                input.clone(),
                "result",
                32,
                DeterminismClass::Exact,
            ),
            1,
            now_ms(),
        )
        .await
        .expect("post the job as this device");

    let stop = Arc::new(Notify::new());
    let signal = Arc::clone(&stop);
    let mut observed: Vec<Step> = Vec::new();
    let mut receipts: Vec<ResidentReceipt> = Vec::new();
    let mut completed = false;
    works
        .run_until(
            async move {
                tokio::select! {
                    _ = signal.notified() => {}
                    _ = tokio::time::sleep(Duration::from_secs(60)) => {}
                }
            },
            |receipt| {
                if let ResidentReceipt::Tick { steps } = &receipt {
                    for step in steps {
                        if !matches!(step, Step::Idle) {
                            observed.push(step.clone());
                        }
                    }
                    if steps
                        .iter()
                        .any(|step| matches!(step, Step::Completed { .. }))
                    {
                        completed = true;
                        stop.notify_one();
                    }
                }
                receipts.push(receipt);
            },
        )
        .await
        .expect("the works ran to the stop request");

    println!("observed step sequence: {observed:?}");
    assert!(
        completed,
        "the works never completed the job; steps were {observed:?}"
    );
    assert!(
        observed
            .iter()
            .any(|step| matches!(step, Step::Claimed { .. })),
        "a completion with no claim would mean the board was not really driven: {observed:?}"
    );
    assert!(matches!(
        receipts.last(),
        Some(ResidentReceipt::StopRequested)
    ));

    resident.restore_distillery(Some(works));
    resident
        .shutdown()
        .await
        .expect("clean ordered resident shutdown");
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_thermal_limit_with_no_stated_temperature_refuses_composition() {
    let directory = tempfile::tempdir().expect("temporary resident root");
    let data_root = directory.path().join("data");
    let (_, identity) = open_vault(directory.path());

    let mut hot = lending();
    hot.max_thermal_c = 85;
    assert_eq!(hot.stated.thermal_c, None);
    write_device_settings(&data_root, Some(hot));

    let refusal = refusal_from(
        DjinnResident::open(
            &identity,
            &data_root,
            &profile(),
            owner(Some(lane())),
            mere_resident::resident::MeshAuthor::Resident,
            transport::BindIps::LOOPBACK,
        )
        .await,
        "a thermal limit on a device with no thermometer is not a policy",
    )
    .await;

    assert!(refusal.contains("thermal"), "{refusal}");
    assert!(refusal.contains("max_thermal_c"), "{refusal}");
    assert!(
        !refusal.contains("close blob custody"),
        "the refusal must unwind cleanly, not report a second failure: {refusal}"
    );
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn an_enabled_lane_with_no_stated_lending_posture_refuses_composition() {
    let directory = tempfile::tempdir().expect("temporary resident root");
    let data_root = directory.path().join("data");
    let (_, identity) = open_vault(directory.path());
    write_device_settings(&data_root, None);

    let refusal = refusal_from(
        DjinnResident::open(
            &identity,
            &data_root,
            &profile(),
            owner(Some(lane())),
            mere_resident::resident::MeshAuthor::Resident,
            transport::BindIps::LOOPBACK,
        )
        .await,
        "a works lane with no lending posture must refuse rather than assume one",
    )
    .await;

    assert!(refusal.contains("mesh_lending"), "{refusal}");
    assert!(
        refusal.contains("must refuse rather than assume"),
        "the refusal should say why, not just that: {refusal}"
    );
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_profile_with_no_lane_composes_no_works_at_all() {
    let directory = tempfile::tempdir().expect("temporary resident root");
    let data_root = directory.path().join("data");
    let (_, identity) = open_vault(directory.path());

    let resident = DjinnResident::open(
        &identity,
        &data_root,
        &profile(),
        owner(None),
        mere_resident::resident::MeshAuthor::Resident,
        transport::BindIps::LOOPBACK,
    )
    .await
    .expect("a resident with no works lane still opens");
    assert!(!resident.distillery_enabled());
    assert!(resident.distillery().is_none());
    resident.shutdown().await.expect("clean shutdown");
}

#[cfg(not(feature = "trainer"))]
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_build_with_no_trainer_refuses_a_lane_that_states_one() {
    use mere_resident::settings::TrainerLaneSettings;

    let directory = tempfile::tempdir().expect("temporary resident root");
    let data_root = directory.path().join("data");
    let (_, identity) = open_vault(directory.path());
    write_device_settings(&data_root, Some(lending()));

    let mut asks_for_a_trainer = lane();
    asks_for_a_trainer.trainer = Some(TrainerLaneSettings {
        device: "cpu".into(),
        library_root: None,
    });
    assert_eq!(asks_for_a_trainer.validate(), Ok(()));

    let refusal = refusal_from(
        DjinnResident::open(
            &identity,
            &data_root,
            &profile(),
            owner(Some(asks_for_a_trainer)),
            mere_resident::resident::MeshAuthor::Resident,
            transport::BindIps::LOOPBACK,
        )
        .await,
        "a build with no trainer must refuse a lane that states one rather than \
         composing a works that cannot do what its settings claim",
    )
    .await;

    assert!(refusal.contains("distillery.trainer"), "{refusal}");
    assert!(refusal.contains("carries no trainer"), "{refusal}");
    assert!(
        refusal.contains("`trainer` feature"),
        "the refusal must name the way out: {refusal}"
    );
    assert!(
        refusal.contains("null"),
        "the refusal must name the other way out: {refusal}"
    );
}
