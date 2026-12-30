//! Rebuild the engine-split E3 ring through MereHost. Do not substitute a
//! repeated byte vector for the projection's real scene and manifest.
use chirograph::{ContentHash, ProjectionSession, ProjectionSnapshot, envelope};
use graphshell_endpoint::ProjectionSource;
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
    host.snapshot(host.local_request()).unwrap()
}

fn check(value: &ProjectionSnapshot, n: usize) {
    let tables = &value.scene.tables;
    assert_eq!(tables.items.len(), n);
    assert_eq!(tables.relations.len(), n);
    assert_eq!(tables.sources.len(), n);
    assert_eq!(value.presentation.bindings.len(), n);
    assert_eq!(value.presentation.offers.len(), n);
}

fn main() {
    let mut args = std::env::args_os().skip(1);
    let n: usize = args.next().unwrap().to_str().unwrap().parse().unwrap();
    let path = args.next().expect("temporary output path");
    assert!(n > 0 && args.next().is_none());
    let start = Instant::now();
    let value = snapshot(n);
    check(&value, n);
    let built = start.elapsed();
    let bytes = envelope::seal(&value).unwrap();
    let sealed = start.elapsed();
    let session = value.session.clone();
    let identity = (value.scene.epoch, value.scene.revision);
    drop(value);
    let reopened: ProjectionSnapshot = envelope::open(&bytes).unwrap();
    check(&reopened, n);
    assert_eq!(reopened.session, session);
    assert_eq!((reopened.scene.epoch, reopened.scene.revision), identity);
    println!(
        "E3 nodes={n} edges={n} bytes={} blake3={} build={built:?} seal={:?} open={:?}",
        bytes.len(),
        ContentHash::of(&bytes),
        sealed - built,
        start.elapsed() - sealed
    );
    std::fs::File::create_new(path)
        .unwrap()
        .write_all(&bytes)
        .unwrap();
}
