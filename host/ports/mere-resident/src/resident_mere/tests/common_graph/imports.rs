use super::*;
use crate::resident_reservoir::copies::Desk;
#[tokio::test(flavor = "multi_thread")]
async fn map_import_checks_audience_reuses_confirmation_and_leaves_source_alone() {
    let f = fixture(0x9525, "scratch").await;
    let from = HomeId::personal(f.reservoir.persona());
    let extra = f
        .reservoir
        .create_home("Studio".into(), HomeAccess::default())
        .await
        .unwrap();
    f.reservoir
        .ensure_in(
            &f.routes,
            &AppId::new("turnstone"),
            extra.id,
            DomainId::new("scratch").unwrap(),
        )
        .await
        .unwrap();
    let mut writer = f.attach("turnstone").await;
    put(&mut writer, "Heron");
    let mut d = door(&f, "turnstone").await;
    let (view, source) = read(&mut d, from);
    let first = source.facts[0].reference;
    let now = graph(&mut writer);
    assert_eq!(
        writer
            .invoke(apply(&now, vec![node(2), retitle(2, "Gull")]))
            .unwrap(),
        IntentResult::Accepted
    );
    let (snapshot, all) = read(&mut d, from);
    let second = all
        .facts
        .iter()
        .find(|f| f.reference != first)
        .unwrap()
        .reference;
    let action = Link::Assert {
        source: first,
        target: second,
        predicate: Uuid::new_v4(),
    };
    assert_eq!(
        d.invoke(link(&snapshot, &all, action)).unwrap(),
        IntentResult::Accepted
    );
    drop(view);
    let mut desk = Desk::default();
    macro_rules! ask {
        ($arg:expr) => {
            desk.respond(&f.reservoir, &f.routes, $arg).await
        };
    }
    macro_rules! advance {
        ($m:expr,$n:expr) => {
            ask!(Some(($m.token, $n))).unwrap()
        };
    }
    let start = ask!(None).unwrap();
    let index = start
        .actions
        .iter()
        .position(|s| s.contains("→ Studio"))
        .expect("destination");
    let review = advance!(start, index);
    assert!(review.text.contains("Replication") && review.text.contains("Current routes"));
    let review = advance!(review, 0);
    let review = advance!(review, 1);
    let review = advance!(review, 2);
    assert!(ask!(Some((review.token, 4))).is_err());
    assert!(read(&mut d, extra.id).1.facts.is_empty());
    let start = ask!(None).unwrap();
    let review = advance!(start, index);
    let review = advance!(review, 0);
    let review = advance!(review, 1);
    let review = advance!(review, 2);
    let review = advance!(review, 3);
    let done = advance!(review, 4);
    assert!(done.text.contains("Confirmed 1 links"), "{}", done.text);
    assert!(ask!(Some((review.token, 4))).is_err());
    let before = read(&mut d, from).1;
    let copied = read(&mut d, extra.id).1;
    assert_eq!(before.facts.len(), 2);
    assert_eq!(copied.facts.len(), 2);
    assert_eq!(
        copied.facts[0].reference.session,
        copied.facts[1].reference.session
    );
    assert!(
        copied
            .facts
            .iter()
            .all(|f| f.reference.session != first.session
                && f.reference.node != first.node
                && f.reference.node != second.node)
    );
    let Edge::Visible(edge) = &copied.edges[0] else {
        panic!()
    };
    for end in [edge.source, edge.target] {
        assert!(copied.facts.iter().any(|f| f.reference == end))
    }
    let start = ask!(None).unwrap();
    let index = start
        .actions
        .iter()
        .position(|s| s.contains("→ Studio"))
        .unwrap();
    let review = advance!(start, index);
    assert!(
        review.actions[0..2]
            .iter()
            .all(|s| s.starts_with("Already copied"))
    );
    let now = graph(&mut writer);
    assert_eq!(
        writer
            .invoke(apply(&now, vec![retitle(1, "Egret")]))
            .unwrap(),
        IntentResult::Accepted
    );
    let start = ask!(None).unwrap();
    let review = advance!(start, index);
    assert_eq!(
        review
            .actions
            .iter()
            .filter(|s| s.starts_with("New copy"))
            .count(),
        1
    );
    let changed = review
        .actions
        .iter()
        .position(|s| s.starts_with("New copy"))
        .unwrap();
    let review = advance!(review, changed);
    let review = advance!(review, 3);
    f.reservoir
        .configure_home(&extra, HomeAccess::default(), Replication::Personal)
        .await
        .unwrap();
    assert!(ask!(Some((review.token, 4))).is_err());
    assert_eq!(read(&mut d, extra.id).1.facts, copied.facts);
}
