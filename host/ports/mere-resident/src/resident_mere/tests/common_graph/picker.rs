use super::*;
use crate::resident_reservoir::client::Client;

pub(super) async fn verify(f: &Fixture, endpoint: &str, home: HomeId) {
    let mut declaration = mere_client();
    declaration.routes = vec![ostiary::declaration::NamePattern::exact("reservoir")];
    let connect = || Client::connect(endpoint, AppId::new("turnstone"), declaration.clone());
    let mut reader = connect().await.unwrap();
    assert!(reader.read(home).await.unwrap().reading.facts.is_empty());
    assert!(
        reader.request_read(home).await.is_err(),
        "no trusted window is installed yet"
    );
    f.reservoir.install_picker(Arc::new(|_| Ok(())));
    reader.request_read(home).await.unwrap();
    assert!(reader.temporary_read().await.unwrap().is_none());
    let pick = f.reservoir.pending_pick(&f.routes).await.unwrap();
    let item = pick
        .alternatives
        .iter()
        .find(|c| c.item.is_some())
        .unwrap()
        .clone();
    assert!(pick.alternatives.iter().any(|a| a.item.is_none()));
    let mut changed = item.clone();
    changed.label.push_str(" different");
    assert!(
        f.reservoir
            .decide_pick(&f.routes, pick.id, Some(changed))
            .await
            .is_err()
    );
    assert!(reader.temporary_read().await.unwrap().is_none());
    f.reservoir
        .decide_pick(&f.routes, pick.id, Some(item.clone()))
        .await
        .unwrap();
    assert!(
        f.reservoir
            .decide_pick(&f.routes, pick.id, Some(item.clone()))
            .await
            .is_err()
    );
    let granted = reader.temporary_read().await.unwrap().unwrap();
    assert_eq!(granted.facts.len(), 1);
    assert_eq!(granted.facts[0].label, item.label);
    let selected = granted.facts[0].reference;
    reader.inspect(home, selected, true).await.unwrap();
    assert!(reader.inspect(home, selected, false).await.is_err());
    assert!(matches!(
        granted.edges.as_slice(),
        [Edge::Restricted { .. }]
    ));
    assert!(
        reader.read(home).await.unwrap().reading.facts.is_empty(),
        "never widen the ordinary graph"
    );
    let mut another = connect().await.unwrap();
    assert!(another.read(home).await.unwrap().reading.facts.is_empty());
    assert!(another.inspect(home, selected, true).await.is_err());
    assert!(
        another.temporary_read().await.is_err(),
        "same app, different connection"
    );
    another.request_read(home).await.unwrap();
    let pick = f.reservoir.pending_pick(&f.routes).await.unwrap();
    let domain = pick
        .alternatives
        .into_iter()
        .find(|c| c.item.is_none())
        .unwrap();
    f.reservoir
        .decide_pick(&f.routes, pick.id, Some(domain))
        .await
        .unwrap();
    assert!(another.temporary_read().await.unwrap().is_some());
    f.routes
        .set_access(
            &f.reservoir,
            item.store,
            AppId::new("turnstone"),
            true,
            false,
            AppId::new("graphshell"),
        )
        .await
        .unwrap();
    assert!(another.temporary_read().await.is_err());
    assert!(reader.temporary_read().await.is_err());
    assert!(reader.inspect(home, selected, true).await.is_err());
    reader.close().await.unwrap();
    another.close().await.unwrap();
}
