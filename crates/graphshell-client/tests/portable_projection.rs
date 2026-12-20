use std::collections::HashMap;

use chirograph::{
    CaptureAuthorityV1, PROJECTION_CAPTURE_V2, PresentationManifest, ProjectionCaptureV2,
    SceneSnapshot, Sha256NamedInformation,
};
use graphshell_client::frozen::FrozenScene;
use sceno::{InstanceId, Score};
use scenotime::{SceneDiff, SceneTrace, TraceStep};
use serde::Deserialize;
use serde_json::Value;

#[derive(Deserialize)]
struct SiteArtifact {
    adapter: String,
    authority_schema: String,
    authority_sha256: String,
    score: Score,
    snapshot: SceneSnapshot,
    nodes: Vec<SiteNode>,
    default_trace: Vec<SiteStep>,
}

#[derive(Deserialize)]
struct SiteNode {
    id: String,
    name: String,
}

#[derive(Deserialize)]
struct SiteStep {
    label: String,
    selection: Option<Value>,
    diff: Option<SceneDiff>,
}

fn artifact() -> SiteArtifact {
    serde_json::from_str(include_str!(
        "../../scenotime/tests/fixtures/mer3ly_projection_scene.json"
    ))
    .expect("the site artifact parses")
}

fn capture(artifact: &SiteArtifact) -> ProjectionCaptureV2 {
    ProjectionCaptureV2 {
        version: PROJECTION_CAPTURE_V2,
        scene: artifact.snapshot.clone(),
        presentation: PresentationManifest::default(),
        score: Some(artifact.score.clone()),
        authority: Some(CaptureAuthorityV1 {
            adapter: artifact.adapter.clone(),
            schema: artifact.authority_schema.clone(),
            sha256: Sha256NamedInformation::from_hex(&artifact.authority_sha256)
                .expect("the site names its authority by lowercase hex"),
            generation: artifact.score.generation,
        }),
    }
}

fn names(scene: &SceneSnapshot, artifact: &SiteArtifact) -> HashMap<InstanceId, String> {
    let by_id = artifact
        .nodes
        .iter()
        .map(|node| (node.id.as_str(), node.name.clone()))
        .collect::<HashMap<_, _>>();
    scene
        .tables
        .items
        .iter()
        .enumerate()
        .filter_map(|(index, item)| {
            let source = scene.tables.sources[item.as_ref()?.source.0 as usize].as_ref()?;
            Some((
                InstanceId(index as u32),
                by_id.get(source.id.as_str())?.clone(),
            ))
        })
        .collect()
}

#[test]
fn the_site_artifact_decomposes_into_a_capture_and_a_sibling_trace() {
    let artifact = artifact();
    let bytes = capture(&artifact).encode().expect("the capture encodes");

    let capture = ProjectionCaptureV2::decode(&bytes).expect("the capture decodes");
    let authority = capture.authority.as_ref().expect("authority");
    assert_eq!(
        authority.sha256.to_string(),
        Sha256NamedInformation::from_hex(&artifact.authority_sha256)
            .expect("hex")
            .to_string()
    );
    assert_eq!(capture.scene.epoch.0, authority.generation);

    let wire: Value = serde_json::from_slice(&bytes).expect("json");
    assert!(
        wire.get("trace").is_none() && wire.get("default_trace").is_none(),
        "the trace travels beside the capture, not inside it"
    );

    let trace = SceneTrace::from_steps(
        capture.scene.clone(),
        artifact
            .default_trace
            .iter()
            .map(|step| TraceStep {
                label: step.label.clone(),
                diff: step.diff.clone(),
                annotation: step.selection.clone(),
            })
            .collect(),
    )
    .expect("the default trace chains from the captured scene");
    assert_eq!(trace.base(), &capture.scene);

    let frozen = FrozenScene::freeze_snapshot(
        &capture.scene,
        "Repository graph",
        &names(&capture.scene, &artifact),
    );
    assert_eq!(frozen.instances.len(), artifact.nodes.len());
    assert_eq!(
        frozen.unnamed, 0,
        "every node is named by the host's metadata"
    );
    assert!(
        frozen
            .to_html("capture")
            .contains("data-projection-instance")
    );

    let head = trace.head();
    let after = FrozenScene::freeze_snapshot(&head, "Repository graph", &names(&head, &artifact));
    assert_eq!(after.relations.len() + 1, frozen.relations.len());
}
