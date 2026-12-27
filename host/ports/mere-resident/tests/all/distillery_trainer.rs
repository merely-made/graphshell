#![cfg(feature = "trainer")]

#[path = "../common/mod.rs"]
mod common;

use std::collections::BTreeSet;
use std::sync::Arc;
use std::time::Duration;

use common::{
    EVAL_PREFIXES, PostedJob, author_fixture, autodiff_settings, finite_difference_settings, lane,
    lending, now_ms, open_vault, owner, profile, run_trainer_job, write_device_settings,
};
use distillery::{
    TRAINER_AUTODIFF, TRAINER_FINITE_DIFFERENCE, TRAINER_RESOURCE, TrainReceipt, TrainRequest,
};
use mere_resident::resident::DjinnResident;
use mere_resident::settings::TrainerLaneSettings;
use eidetic::models::{EvalMetric, EvalReport, OpaqueBlob};
use eidetic::typed::load_typed;
use eidetic::{ModelAdapterManifest, NoFetcher};
use mesh::ResourceId;
use distillery::mesh_host::Step;

const FAILURE_BOUND: Duration = Duration::from_secs(300);

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn the_composed_trainer_trains_a_real_adapter_into_the_personas_model_library() {
    let directory = tempfile::tempdir().expect("temporary resident root");
    let data_root = directory.path().join("data");
    let (_, identity) = open_vault(directory.path());

    let mut posture = lending();
    posture.allowed_resources = vec![TRAINER_RESOURCE.into()];
    posture.accepted_checkpoints = vec!["restart".into()];
    assert_eq!(
        posture.max_thermal_c, 0,
        "the thermal rule stays disabled: this build has no thermometer"
    );
    assert_eq!(posture.min_idle_ms, 1);
    assert_eq!(
        posture.stated.idle_ms,
        Some(600_000),
        "a machine driving a test run is rarely idle, so the owner's stated \
         fallback is what the idle rule actually rests on here"
    );
    write_device_settings(&data_root, Some(posture));

    let mut trains = lane();
    trains.trainer = Some(TrainerLaneSettings {
        device: "cpu".into(),
        library_root: None,
    });

    let mut resident = DjinnResident::open(
        &identity,
        &data_root,
        &profile(),
        owner(Some(trains)),
        mere_resident::resident::MeshAuthor::Resident,
        transport::BindIps::LOOPBACK,
    )
    .await
    .expect("compose the Djinn resident with a trainer-carrying Distillery lane");
    assert!(resident.distillery_enabled());
    let mut works = resident
        .take_distillery()
        .expect("the lane was composed and can be driven");

    let installed = works.authority().host().policy().clone();
    assert_eq!(
        installed.allowed_resources,
        BTreeSet::from([ResourceId::parse(TRAINER_RESOURCE).unwrap()]),
        "the trainer runs because the device's stated posture permits it by \
         name, not because the allowed set was empty"
    );
    assert_ne!(
        installed,
        mesh::DevicePolicy::permissive(),
        "a lane that fell back to permissive() would lend on nobody's authority"
    );

    let library = works
        .model_library()
        .expect("a lane that stated a trainer composed a model library");

    let (base_model_ref, tokenizer_ref, corpus_ref) = {
        let mut store = library.lock().await;
        author_fixture(&mut store, "djinn-trainer-receipt").await
    };

    let request = |adapter_name: &str, settings: distillery::TrainerSettings| TrainRequest {
        base_model_ref,
        tokenizer_ref,
        corpus_ref,
        adapter_name: adapter_name.into(),
        prompt_template: "{{ prompt }}".into(),
        metric: EvalMetric::RankingAt { limit: 3 },
        settings,
        created_at: now_ms(),
    };
    let mut observed: Vec<Step> = Vec::new();

    let v0 = run_trainer_job(
        &mut works,
        &request("djinn-trainer-receipt", finite_difference_settings()),
        1,
        FAILURE_BOUND,
        &mut observed,
    )
    .await;
    let PostedJob::Committed { receipt, elapsed } = v0 else {
        panic!("the v0 arm must commit on every build that carries the trainer at all");
    };
    assert!(
        observed
            .iter()
            .any(|step| matches!(step, Step::Claimed { .. })),
        "a completion with no claim would mean the board was not really driven: {observed:?}"
    );
    let published = assert_published_adapter(
        &library,
        &receipt,
        corpus_ref,
        "peft-esp-trainer-v0",
        TRAINER_FINITE_DIFFERENCE,
    )
    .await;
    assert_eq!(published, vec!["v_proj".to_string()]);
    println!(
        "djinn trainer receipt ({TRAINER_FINITE_DIFFERENCE}): baseline {}/{} vs adapter {}/{} \
         at RankingAt{{3}}, trained in {:.1}s",
        receipt.baseline.passed,
        receipt.baseline.total,
        receipt.adapter.passed,
        receipt.adapter.total,
        elapsed.as_secs_f64(),
    );

    #[cfg(feature = "trainer-autodiff")]
    {
        let posted = run_trainer_job(
            &mut works,
            &request("djinn-trainer-receipt-autodiff", autodiff_settings()),
            2,
            FAILURE_BOUND,
            &mut observed,
        )
        .await;
        let PostedJob::Committed { receipt, elapsed } = posted else {
            panic!("a build carrying `trainer-autodiff` must run the autodiff arm, not release it");
        };
        let published = assert_published_adapter(
            &library,
            &receipt,
            corpus_ref,
            distillery::TRAINED_ADAPTER_FORMAT_VERSION_AUTODIFF,
            TRAINER_AUTODIFF,
        )
        .await;
        assert_eq!(published, vec!["v_proj".to_string()]);
        println!(
            "djinn trainer receipt ({TRAINER_AUTODIFF}): baseline {}/{} vs adapter {}/{} \
             at RankingAt{{3}}, trained in {:.1}s",
            receipt.baseline.passed,
            receipt.baseline.total,
            receipt.adapter.passed,
            receipt.adapter.total,
            elapsed.as_secs_f64(),
        );
    }
    #[cfg(not(feature = "trainer-autodiff"))]
    {
        let asked = request("djinn-trainer-receipt-autodiff", autodiff_settings());
        let refusal = asked
            .settings
            .availability()
            .expect_err("a build without `trainer-autodiff` must refuse the autodiff arm");
        assert!(
            refusal.contains("trainer-autodiff"),
            "the refusal must name the feature that is missing: {refusal}"
        );
        assert!(
            refusal.contains(TRAINER_AUTODIFF),
            "the refusal must name the arm it refuses: {refusal}"
        );

        let before = committed_jobs(&works).await;
        let posted = run_trainer_job(&mut works, &asked, 2, FAILURE_BOUND, &mut observed).await;
        assert!(
            matches!(posted, PostedJob::Released),
            "a build without `trainer-autodiff` must release the job rather than \
             committing an adapter trained with the arm nobody asked for"
        );
        assert_eq!(
            committed_jobs(&works).await,
            before,
            "a refused run must publish nothing: quietly training the v0 arm and stamping \
             it v0 would look exactly like success to an owner who asked for v1"
        );
        println!("djinn trainer receipt: the lane refused {TRAINER_AUTODIFF} — {refusal}");
    }

    let derived = data_root.join("models").join("works").join("library.redb");
    assert!(
        derived.is_file(),
        "the model library must exist at {}",
        derived.display()
    );
    assert!(
        !derived.starts_with(works.mesh_root()),
        "a trained adapter must outlive any one mesh: {} is under {}",
        derived.display(),
        works.mesh_root().display()
    );

    resident.restore_distillery(Some(works));
    resident
        .shutdown()
        .await
        .expect("clean ordered resident shutdown");
}

async fn assert_published_adapter(
    library: &Arc<tokio::sync::Mutex<muniment::RedbBackend>>,
    receipt: &TrainReceipt,
    corpus_ref: eidetic::ManifestId,
    adapter_format_version: &str,
    trainer: &str,
) -> Vec<String> {
    assert!(
        receipt.adapter.passed > receipt.baseline.passed,
        "the receipt must show a strict held-out improvement: {receipt:?}"
    );
    assert_eq!(
        receipt.baseline.total,
        EVAL_PREFIXES.len() as u64,
        "the tally must be over the held-out partition, whole"
    );

    let mut store = library.lock().await;
    let manifest = load_typed::<ModelAdapterManifest>(
        &mut *store,
        &mut NoFetcher,
        receipt.adapter_manifest_ref,
    )
    .await
    .expect("load the adapter manifest")
    .expect("adapter manifest present");
    assert_eq!(
        manifest.training_corpus_root,
        Some(corpus_ref),
        "the published adapter must name the corpus it was actually trained on"
    );
    assert_eq!(manifest.adapter_blob, receipt.adapter_blob);
    assert_eq!(manifest.adapter_config_blob, receipt.adapter_config_blob);
    assert_eq!(
        manifest.adapter_format_version, adapter_format_version,
        "the published adapter must carry the arm's own version stamp"
    );
    assert_eq!(
        manifest.training_method["trainer"],
        serde_json::json!(trainer),
        "the receipt must record which trainer actually ran"
    );
    for blob in [receipt.adapter_blob, receipt.adapter_config_blob] {
        assert!(
            load_typed::<OpaqueBlob>(&mut *store, &mut NoFetcher, blob)
                .await
                .expect("load the adapter blob")
                .is_some(),
            "adapter blob {blob} must be stored"
        );
    }
    let report = load_typed::<EvalReport>(&mut *store, &mut NoFetcher, receipt.eval_report_ref)
        .await
        .expect("load the evaluation report")
        .expect("evaluation report present");
    assert_eq!(report.baseline, receipt.baseline);
    assert_eq!(report.adapter, receipt.adapter);
    assert!(
        report.adapter_beats_baseline().expect("comparable report"),
        "the stored report must show the strict improvement"
    );
    report
        .validate_for_adapter(receipt.adapter_manifest_ref, &manifest)
        .expect("report provenance links match the adapter manifest");
    manifest.target_modules
}

#[cfg(not(feature = "trainer-autodiff"))]
async fn committed_jobs(works: &mere_resident::resident_distillery::ResidentDistillery) -> usize {
    works
        .authority()
        .host()
        .synced()
        .board()
        .await
        .expect("fold the board")
        .jobs()
        .filter(|job| matches!(job.state, mesh::JobState::Committed { .. }))
        .count()
}

#[cfg(not(feature = "trainer-gpu"))]
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_build_with_no_gpu_trainer_refuses_a_lane_that_states_one() {
    let directory = tempfile::tempdir().expect("temporary resident root");
    let data_root = directory.path().join("data");
    let (_, identity) = open_vault(directory.path());
    write_device_settings(&data_root, Some(lending()));

    let mut asks_for_a_gpu = lane();
    asks_for_a_gpu.trainer = Some(TrainerLaneSettings {
        device: "gpu".into(),
        library_root: None,
    });
    assert_eq!(asks_for_a_gpu.validate(), Ok(()));

    let refusal = common::refusal_from(
        DjinnResident::open(
            &identity,
            &data_root,
            &profile(),
            owner(Some(asks_for_a_gpu)),
            mere_resident::resident::MeshAuthor::Resident,
            transport::BindIps::LOOPBACK,
        )
        .await,
        "a build with no GPU trainer must refuse a lane that states one rather than \
         composing a CPU trainer the owner did not ask for",
    )
    .await;

    assert!(refusal.contains("distillery.trainer.device"), "{refusal}");
    assert!(
        refusal.contains("\"gpu\""),
        "the refusal must name the value it refused: {refusal}"
    );
    assert!(
        refusal.contains("`trainer-gpu` feature"),
        "the refusal must name the way out: {refusal}"
    );
}
