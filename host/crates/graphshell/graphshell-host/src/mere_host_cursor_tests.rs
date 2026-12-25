use super::*;
use crate::mere_host::{
    FIXTURE_PERSONA_ADDRESS, MereHost, SelectedPersonaRef, SessionViewIntent, fixture_handlers,
};
use kernel::graph::CapturedDelta;
use muniment::MemoryBackend;
use crate::mere_host::FIXTURE_DEVICE_TWO_ADDRESS;
use incipit_session::access::AccessContext;
use pandect::ViewKey;

fn persona() -> SelectedPersonaRef {
    SelectedPersonaRef {
        persona: FIXTURE_PERSONA_ADDRESS.to_string(),
        profile: "profile:graphshell-a3".to_string(),
    }
}

fn node(n: u128) -> CapturedDelta {
    CapturedDelta::ReplayAddNodeWithIdIfMissing {
        id: uuid::Uuid::from_u128(n).to_string(),
        url: format!("https://cursor.test/{n}"),
        position: [0.0, 0.0],
    }
}

fn intent(strategy: &str, hidden: &[&str]) -> SessionViewIntent {
    SessionViewIntent {
        strategy: Some(strategy.to_string()),
        hidden_assertions: hidden.iter().map(|id| id.to_string()).collect(),
        ..SessionViewIntent::default()
    }
}

fn snapshot_json(graph: &Graph) -> Value {
    serde_json::to_value(graph.to_snapshot_at(0)).expect("a graph snapshot serializes")
}

#[test]
fn a_view_is_rebuilt_from_its_cursor_after_later_edits_and_a_reopen() {
    pollster::block_on(async {
        let backend = MemoryBackend::new();
        let context = AccessContext {
            persona: FIXTURE_PERSONA_ADDRESS.to_string(),
            device: FIXTURE_DEVICE_TWO_ADDRESS.to_string(),
            at_ms: 3_000,
        };
        let mut host = MereHost::empty(backend.clone(), persona(), fixture_handlers(), context.clone());
        let key = ViewKey::new("turnstone", "main").unwrap();

        host.through("turnstone".into(), |host| host.apply_edits(vec![node(1), node(2)]))
            .unwrap();
        let at_n = intent("phyllotaxis.default", &["assertion-a"]);
        host.set_view("turnstone", "main", at_n.clone()).await.unwrap();
        let cursor = host.graph_session().journal().live_cursor();
        let graph_at_n = snapshot_json(host.graph());
        host.persist(1_800_000_000).await.unwrap();

        host.through("turnstone".into(), |host| host.apply_edits(vec![node(3), node(4)]))
            .unwrap();
        let later = intent("spectral", &["assertion-a", "assertion-b"]);
        host.set_view("turnstone", "main", later.clone()).await.unwrap();
        host.persist(1_800_000_001).await.unwrap();
        let id = host.graph_session().id();
        assert!(host.graph_session().journal().live_cursor() > cursor);
        drop(host);

        let reopened =
            MereHost::open_session(backend, id, persona(), fixture_handlers(), context)
                .await
                .unwrap();
        assert_eq!(reopened.view("turnstone", "main"), Some(later.clone()));
        assert_ne!(graph_at_n, snapshot_json(reopened.graph()), "the graph moved on");

        let session = reopened.graph_session();
        let rebuilt_graph = session.graph_at(cursor).expect("the cursor is within the journal");
        let rebuilt_view: SessionViewIntent = session
            .view_at(&key, cursor)
            .expect("the view had state at the cursor")
            .decode(VIEW_INTENT_SCHEMA)
            .expect("the view decodes as a view intent");
        assert_eq!(snapshot_json(&rebuilt_graph), graph_at_n);
        assert_eq!(rebuilt_view, at_n);
        assert_ne!(rebuilt_view, later);
    });
}

#[test]
fn an_early_checkpoint_rests_between_its_pieces_and_a_reopen_starts_from_it() {
    pollster::block_on(async {
        let backend = MemoryBackend::new();
        let context = AccessContext {
            persona: FIXTURE_PERSONA_ADDRESS.to_string(),
            device: FIXTURE_DEVICE_TWO_ADDRESS.to_string(),
            at_ms: 3_000,
        };
        let mut host =
            MereHost::empty(backend.clone(), persona(), fixture_handlers(), context.clone());
        let edits = (1..=400).map(node).collect();
        host.through("turnstone".into(), |host| host.apply_edits(edits))
            .unwrap();
        let unstored = host.checkpoint_ahead(async || {}).await.unwrap();
        assert!(!unstored, "the edits are not stored yet");
        host.persist(1_800_000_000).await.unwrap();

        let entries = host.graph_session().journal().len() as u64;
        assert!((500..pandect::DEFAULT_CHECKPOINT_INTERVAL).contains(&entries));

        let rests = std::cell::Cell::new(0);
        let rest = async || rests.set(rests.get() + 1);
        assert!(host.checkpoint_ahead(rest).await.unwrap());
        assert!(rests.get() > 5, "{} rests", rests.get());
        assert!(!host.checkpoint_ahead(async || {}).await.unwrap());

        let id = host.graph_session().id();
        let reopened = MereHost::open_session(backend, id, persona(), fixture_handlers(), context)
            .await
            .unwrap();
        assert_eq!(snapshot_json(reopened.graph()), snapshot_json(host.graph()));
    });
}
