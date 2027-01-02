//! Rebuild the engine-split E3 ring through MereHost. Do not substitute a
//! repeated byte vector for the projection's real scene and manifest.
use chirograph::{ContentHash, ProjectionSession, ProjectionSnapshot, envelope};
use chirograph::{ProtocolVersion, SessionOpened, SessionStatus};
use graphshell_endpoint::{ProjectionCatalog, ProjectionSource};
use graphshell_host::mere_host::{
    FIXTURE_DEVICE_TWO_ADDRESS, FIXTURE_PERSONA_ADDRESS, MereHost, SelectedPersonaRef,
    fixture_handlers,
};
use incipit_session::access::AccessContext;
use kernel::graph::{Graph, fixtures::GraphFixtures};
use mere::model::SemanticStatementSpec;
use muniment::MemoryBackend;
use std::io::Write;
use std::time::Instant;

fn snapshot(n: usize) -> ProjectionSnapshot {
    let mut graph = Graph::new();
    let keys: Vec<_> = (0..n)
        .map(|i| graph.add_node(format!("https://n.test/{i}"), Default::default()))
        .collect();
    for (i, from) in keys.iter().enumerate() {
        graph.assert_semantic_statement(
            *from,
            keys[(i + 1) % n],
            SemanticStatementSpec {
                predicate: "https://example.test/vocab#next".into(),
                ..Default::default()
            },
        );
    }
    let mut host = MereHost::empty(
        MemoryBackend::new(),
        SelectedPersonaRef {
            persona: FIXTURE_PERSONA_ADDRESS.into(),
            profile: "profile:graphshell-a3".into(),
        },
        fixture_handlers(),
        AccessContext {
            persona: FIXTURE_PERSONA_ADDRESS.into(),
            device: FIXTURE_DEVICE_TWO_ADDRESS.into(),
            at_ms: 3_000,
        },
    );
    host.begin_profiled_session(graph, None).unwrap();
    let mut host = host.with_projection_session(ProjectionSession("p6:public".into()));
    let mut opened = SessionOpened {
        version: ProtocolVersion::V1_4,
        descriptor: host.describe(),
        status: SessionStatus::Live,
        expires_at_ms: None,
    };
    opened.negotiate(ProtocolVersion::V1_4).unwrap();
    opened.check_version(ProtocolVersion::V1_4).unwrap();
    let frame = host
        .snapshot(opened.descriptor.projections.remove(0).request)
        .unwrap();
    assert_eq!(frame.version, ProtocolVersion::V1_4);
    frame
}

fn check(value: &ProjectionSnapshot, n: usize) {
    let tables = &value.scene.tables;
    assert_eq!(tables.items.len(), n);
    assert_eq!(tables.relations.len(), n);
    assert_eq!(tables.sources.len(), n);
    assert_eq!(value.presentation.bindings.len(), n);
    assert_eq!(value.presentation.offers.len(), n);
    let actions = &value.presentation.offers.values().next().unwrap()[0]
        .semantics
        .actions;
    assert_eq!(actions.len(), 2);
    // The fixture's second handler names a wider set of applications.
    // It does not implement the browser-only declaration with a similar ID.
    assert_eq!(
        actions.reference(0).unwrap().id,
        "graphshell:inspect-address"
    );
    assert!(actions.reference(1).is_none());
    assert!(
        value
            .presentation
            .offers
            .values()
            .all(|v| v[0].semantics.actions.shares_with(actions))
    );
}

#[path = "../../guest-runtime-p7/shared/allocations.rs"]
mod allocations;

fn measured<T>(name: &str, f: impl FnOnce() -> T) -> T {
    let baseline = allocations::reset();
    let start = Instant::now();
    let result = f();
    let ms = start.elapsed().as_secs_f64() * 1000.;
    let peak = allocations::peak();
    let live = allocations::live();
    println!(
        "{name} ms={ms:.3} base={baseline} peak={peak} live={live} growth={}",
        allocations::grows()
    );
    result
}

fn main() {
    use chirograph::{CapabilityProfile, PresentationCapability};
    let mut args = std::env::args_os().skip(1);
    let n: usize = args.next().unwrap().to_str().unwrap().parse().unwrap();
    let path = args.next().expect("temporary output path");
    assert!(n > 0 && args.next().is_none());
    let mut value = measured("construct", || snapshot(n));
    check(&value, n);
    let count = measured("size", || envelope::sealed_size(&value).unwrap());
    let bytes = measured("seal", || envelope::seal(&value).unwrap());
    assert_eq!(count, bytes.len());
    let session = value.session.clone();
    let identity = (value.scene.epoch, value.scene.revision);
    // Count the original representation for this exact scene, before
    // releasing it. Its actions predate optional semantic links.
    value.version = ProtocolVersion::V1;
    let actions = chirograph::SharedActions::from(
        value.presentation.offers.values().next().unwrap()[0]
            .semantics
            .actions
            .to_vec(),
    );
    for offers in value.presentation.offers.values_mut() {
        assert_eq!(offers.len(), 1);
        offers[0].semantics.actions = actions.share();
    }
    let legacy = measured("legacy-size", || envelope::sealed_size(&value).unwrap());
    if n <= 1000 {
        assert_eq!(legacy, envelope::seal(&value).unwrap().len());
    }
    assert!(count < legacy);
    println!("legacy_bytes={legacy} actions={}", n * 2);
    drop(value);
    let reopened: ProjectionSnapshot = measured("open", || envelope::open(&bytes).unwrap());
    check(&reopened, n);
    assert_eq!(reopened.session, session);
    assert_eq!((reopened.scene.epoch, reopened.scene.revision), identity);
    println!(
        "E3 nodes={n} edges={n} bytes={} blake3={}",
        bytes.len(),
        ContentHash::of(&bytes)
    );
    std::fs::File::create_new(path)
        .unwrap()
        .write_all(&bytes)
        .unwrap();
    drop(bytes);
    let mut client = graphshell_client::ClientState::default();
    measured("mount", || client.apply_snapshot(reopened).unwrap());
    let profile = CapabilityProfile::new([PresentationCapability::PortableCard]);
    let tree = measured("accessible", || {
        client.accessibility_tree(&session, &profile).unwrap()
    });
    assert_eq!(tree.children.len(), n);
    assert!(
        tree.children
            .iter()
            .all(|c| c.actions.shares_with(&tree.children[0].actions))
    );
    measured("release", || {
        drop(tree);
        client.forget_session(&session);
    });
}
