mod imports;
use super::*;
use crate::resident_reservoir::{
    EnsureInV1, RESERVOIR_ENSURE_IN_INTENT,
    common::{Change as Link, LINK_INTENT, LINK_SCHEMA, LinkV1, Reading},
};
use catchment::{DomainId, HomeAccess, HomeId, Replication};
use pandect::common_graph::Edge;

async fn door(f: &Fixture, app: &str) -> ResidentEndpointSession {
    f.catalog
        .update(|c| {
            c.open(
                RESIDENT_RESERVOIR_ROUTE,
                &context(app).with_declaration(mere_client()),
            )
        })
        .await
        .unwrap()
}

fn read(d: &mut ResidentEndpointSession, home: HomeId) -> (ProjectionSnapshot, Reading) {
    let request = d
        .describe()
        .projections
        .into_iter()
        .find(|p| p.request.session.0.ends_with(&home.0.to_string()))
        .unwrap()
        .request;
    let view = d.snapshot(request).unwrap();
    let card: PortableCardV1 =
        serde_json::from_slice(&d.resource(resource(&view)).unwrap().bytes).unwrap();
    let reading: Reading = serde_json::from_str(&card.values[1].value).unwrap();
    assert_eq!(home, reading.home);
    (view, reading)
}
fn resource(view: &ProjectionSnapshot) -> ResourceRequest {
    ResourceRequest {
        session: view.session.clone(),
        resource: view
            .presentation
            .offers
            .values()
            .flatten()
            .next()
            .unwrap()
            .resource,
    }
}
fn invoke(view: &ProjectionSnapshot, intent: &str, payload: Vec<u8>) -> IntentInvocation {
    IntentInvocation {
        session: view.session.clone(),
        target: InstanceId(0),
        observed_epoch: view.scene.epoch,
        observed_revision: view.scene.revision,
        intent: intent.into(),
        payload,
    }
}
fn link(view: &ProjectionSnapshot, reading: &Reading, change: Link) -> IntentInvocation {
    invoke(
        view,
        LINK_INTENT,
        chirograph::wire::encode(&LinkV1 {
            schema: LINK_SCHEMA.into(),
            observed: reading.stamp().unwrap(),
            change,
        })
        .unwrap(),
    )
}
fn put(writer: &mut ResidentEndpointSession, title: &str) {
    let snapshot = graph(writer);
    assert_eq!(
        writer
            .invoke(apply(&snapshot, vec![node(1), retitle(1, title)]))
            .unwrap(),
        IntentResult::Accepted
    );
}

#[tokio::test(flavor = "multi_thread")]
async fn selected_home_survives_restart_and_foreign_links_do_not_propagate_access() {
    let f = fixture(0x9501, "scratch").await;
    let home = HomeId::personal(f.reservoir.persona());
    let extra = f
        .reservoir
        .create_home("Private".into(), HomeAccess::default())
        .await
        .unwrap();
    assert_eq!(extra.replication, Replication::Local);
    let mut d = door(&f, "turnstone").await;
    let catalog = projection(&mut d, 0);
    let request = invoke(
        &catalog,
        RESERVOIR_ENSURE_IN_INTENT,
        chirograph::wire::encode(&EnsureInV1::new("scratch", extra.id.0.to_string())).unwrap(),
    );
    assert_eq!(d.invoke(request).unwrap(), IntentResult::Accepted);
    assert_eq!(projection(&mut d, 0).presentation.bindings.len(), 2);
    let records = f.reservoir.meres().await.unwrap();
    assert_eq!(records.len(), 2);
    let second = records
        .iter()
        .find(|m| m.route_key() != "scratch")
        .unwrap()
        .clone();
    let mut a = f.attach("turnstone").await;
    let route = mere_route_id(&second.route_key());
    let mut b = f
        .catalog
        .update(|c| c.open(&route, &context("turnstone")))
        .await
        .unwrap();
    put(&mut a, "Heron");
    put(&mut b, "Secret label");
    let (snapshot, local) = read(&mut d, home);
    let (_, private) = read(&mut d, extra.id);
    assert_eq!(local.facts.len(), 1);
    assert_eq!(private.facts.len(), 1);
    let source = local.facts[0].reference;
    let target = private.facts[0].reference;
    assert_ne!(source.store, target.store);
    assert_eq!(source.node, target.node);
    let predicate = Uuid::new_v4();
    let edit = Link::Assert {
        source,
        predicate,
        target,
    };
    let request = link(&snapshot, &local, edit.clone());
    assert_eq!(d.invoke(request).unwrap(), IntentResult::Accepted);
    let (before, visible) = read(&mut d, home);
    assert_eq!(visible.facts.len(), 2);
    assert!(matches!(visible.edges.as_slice(), [Edge::Visible(_)]));
    assert!(read(&mut d, extra.id).1.edges.is_empty());
    let held = b.describe().projections[1].request.clone();
    let denied = HomeAccess {
        named: Some(["knot-editor".to_string()].into()),
        ..Default::default()
    };
    f.reservoir
        .configure_home(&extra, denied, Replication::Local)
        .await
        .unwrap();
    assert!(d.resource(resource(&before)).is_err());
    assert!(b.describe().projections.is_empty());
    assert!(b.snapshot(held).is_err());
    assert!(
        !d.describe()
            .projections
            .iter()
            .any(|p| p.label == "Private")
    );
    let (seen, redacted) = read(&mut d, home);
    assert_eq!(redacted.edges, [Edge::Restricted { source }]);
    assert!(redacted.incomplete);
    let json = serde_json::to_string(&redacted).unwrap();
    for private in [
        target.store.to_string(),
        target.session.as_uuid().to_string(),
        predicate.to_string(),
        "Secret label".into(),
    ] {
        assert!(!json.contains(&private), "{private}");
    }
    assert!(matches!(
        d.invoke(link(&seen, &redacted, edit)).unwrap(),
        IntentResult::Rejected { .. }
    ));
    drop((a, b, d));
    let Fixture {
        _root,
        reservoir,
        catalog,
        routes,
        ..
    } = f;
    drop((catalog, routes, reservoir));
    let f = fixture_inner(
        0x9501,
        "scratch",
        None,
        None,
        HandlerRegistry::default(),
        None,
        Some(_root),
    )
    .await;
    let mut d = door(&f, "knot-editor").await;
    let (_, not_loaded) = read(&mut d, home);
    assert_eq!(not_loaded.edges, [Edge::Restricted { source }]);
    assert!(not_loaded.incomplete);
    f.routes.serve(&second).await.unwrap();
    let (snapshot, restored) = read(&mut d, home);
    assert_eq!(visible, restored);
    let Edge::Visible(entry) = &restored.edges[0] else {
        panic!()
    };
    assert_eq!(
        d.invoke(link(
            &snapshot,
            &restored,
            Link::Withdraw {
                assertion: entry.id
            }
        ))
        .unwrap(),
        IntentResult::Accepted
    );
    assert_eq!(read(&mut d, home).1.facts.len(), 1);
    assert_eq!(read(&mut d, extra.id).1.facts.len(), 1);
    assert!(
        read(&mut door(&f, "turnstone").await, home)
            .1
            .edges
            .is_empty()
    );
}

#[tokio::test(flavor = "multi_thread")]
async fn declarations_domain_denial_and_stale_facts_are_independent() {
    let f = fixture(0x9502, "scratch").await;
    let home = HomeId::personal(f.reservoir.persona());
    let second = f
        .reservoir
        .ensure_in(
            &f.routes,
            &AppId::new("turnstone"),
            home,
            DomainId::new("extra").unwrap(),
        )
        .await
        .unwrap();
    let mut writer = f.attach("turnstone").await;
    put(&mut writer, "Heron");
    let mut b = f
        .catalog
        .update(|c| c.open("mere/extra", &context("turnstone")))
        .await
        .unwrap();
    put(&mut b, "Private");
    let mut d = door(&f, "turnstone").await;
    let (view, all) = read(&mut d, home);
    assert_eq!(all.facts.len(), 2);
    let source = all
        .facts
        .iter()
        .find(|f| f.domain == "scratch")
        .unwrap()
        .reference;
    let target = all
        .facts
        .iter()
        .find(|f| f.domain == "extra")
        .unwrap()
        .reference;
    let change = Link::Assert {
        source,
        target,
        predicate: Uuid::new_v4(),
    };
    let prev = graph(&mut writer);
    assert_eq!(
        writer
            .invoke(apply(&prev, vec![retitle(1, "A bird")]))
            .unwrap(),
        IntentResult::Accepted
    );
    assert!(matches!(
        d.invoke(link(&view, &all, change.clone())).unwrap(),
        IntentResult::Stale { .. }
    ));
    let (current, fresh) = read(&mut d, home);
    assert!(fresh.edges.is_empty());
    assert_eq!(
        d.invoke(link(&current, &fresh, change)).unwrap(),
        IntentResult::Accepted
    );
    let mut declaration = mere_client();
    declaration.routes = vec![
        ostiary::declaration::NamePattern::exact("mere/extra"),
        ostiary::declaration::NamePattern::exact("reservoir"),
    ];
    let mut limited = f
        .catalog
        .update(|c| {
            c.open(
                "reservoir",
                &context("turnstone").with_declaration(declaration),
            )
        })
        .await
        .unwrap();
    let (_, scope) = read(&mut limited, home);
    assert!(scope.incomplete && scope.edges.is_empty());
    assert_eq!(scope.facts.len(), 1);
    f.routes
        .set_access(
            &f.reservoir,
            second.id,
            AppId::new("turnstone"),
            true,
            false,
            AppId::new("graphshell"),
        )
        .await
        .unwrap();
    assert_eq!(read(&mut d, home).1.edges, [Edge::Restricted { source }]);
    assert!(matches!(
        read(&mut door(&f, "knot-editor").await, home)
            .1
            .edges
            .as_slice(),
        [Edge::Visible(_)]
    ));
}

#[tokio::test(flavor = "multi_thread")]
async fn admitted_app_creates_local_only_and_sees_only_declared_owner_coverage() {
    use crate::resident_reservoir::{
        common::History,
        creation::{CREATE_INTENT, CREATE_SCHEMA, CreateHomeV1},
    };
    let f = fixture(0x9503, "scratch").await;
    f.grants
        .update(|table| table.serve(ResidentReservoir::route()));
    let mut app = door(&f, "turnstone").await;
    let request = Uuid::new_v4();
    let data = CreateHomeV1 {
        schema: CREATE_SCHEMA.into(),
        request,
        name: "Other".into(),
    };
    let snapshot = projection(&mut app, 0);
    let create = invoke(
        &snapshot,
        CREATE_INTENT,
        chirograph::wire::encode(&data).unwrap(),
    );
    let mut stray = door(&f, "stray").await;
    assert!(matches!(
        stray.invoke(create.clone()).unwrap(),
        IntentResult::Rejected { .. }
    ));
    let tampered = serde_json::json!({"schema":CREATE_SCHEMA,"request":request,"name":"Other","replication":"Personal"});
    assert!(matches!(
        app.invoke(invoke(
            &snapshot,
            CREATE_INTENT,
            chirograph::wire::encode(&tampered).unwrap()
        ))
        .unwrap(),
        IntentResult::Rejected { .. }
    ));
    assert_eq!(app.invoke(create.clone()).unwrap(), IntentResult::Accepted);
    assert!(matches!(
        app.invoke(create).unwrap(),
        IntentResult::Stale { .. }
    ));
    let homes = f.reservoir.homes().await.unwrap();
    assert_eq!(homes.len(), 2);
    let extra = &homes[1];
    assert_eq!(extra.replication, Replication::Local);
    assert_eq!(extra.access, HomeAccess::default());
    let confirmed = projection(&mut app, 0);
    let summary = confirmed
        .presentation
        .offers
        .get(&PresentationKey("reservoir".into()))
        .unwrap();
    let response = app
        .resource(ResourceRequest {
            session: confirmed.session,
            resource: summary[0].resource,
        })
        .unwrap();
    let card: PortableCardV1 = serde_json::from_slice(&response.bytes).unwrap();
    assert!(
        card.values
            .iter()
            .any(|v| v.label == format!("Created Mere {request}")
                && v.value == extra.id.0.to_string())
    );
    assert_eq!(
        read(&mut app, homes[0].id).1.owners[0].history,
        History::Local
    );
    let request = invoke(
        &projection(&mut app, 0),
        RESERVOIR_ENSURE_IN_INTENT,
        chirograph::wire::encode(&EnsureInV1::new("music", extra.id.0.to_string())).unwrap(),
    );
    assert!(matches!(
        app.invoke(request).unwrap(),
        IntentResult::Rejected { .. }
    ));
    let missing = read(&mut app, extra.id).1;
    assert!(missing.incomplete);
    assert_eq!(missing.owners[0].history, History::Unavailable);
    assert_eq!(missing.owners[0].domain, "music");
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn named_home_and_links_round_trip_over_the_application_door() {
    use crate::domain_client::DomainClient;
    use crate::resident_reservoir::{client::Client, mere_client_declaration};
    let f = fixture(0x9504, "scratch").await;
    f.grants
        .update(|table| table.serve(ResidentReservoir::route()));
    let grant = mere_client_declaration();
    let app = AppId::new("turnstone");
    let persona = f.reservoir.persona();
    let personal = HomeId::personal(persona);
    let mut writer = f.attach("turnstone").await;
    put(&mut writer, "Original");
    #[cfg(windows)]
    let endpoint = format!(r"\\.\pipe\common-{}", Uuid::new_v4());
    #[cfg(not(windows))]
    let endpoint = f.root().join("app.sock").to_string_lossy().into_owned();
    let service = tokio::spawn({
        let (endpoint, catalog, grants) = (endpoint.clone(), f.catalog.clone(), f.grants.clone());
        let host = f.retained_host.clone().unwrap();
        async move {
            crate::door::app_broker::serve_app_broker(
                &endpoint,
                Arc::new(dramatis_resident::keeper::Keeper::new(host)),
                grants,
                60_000,
                None,
                catalog,
            )
            .await
        }
    });
    let mut door = tokio::time::timeout(Duration::from_secs(8), async {
        loop {
            if let Ok(client) = Client::connect(&endpoint, app.clone(), grant.clone()).await {
                break client;
            }
            tokio::time::sleep(Duration::from_millis(20)).await;
        }
    })
    .await
    .unwrap();
    assert_eq!(door.choices().await.unwrap().len(), 1);
    assert_eq!(door.locations().await.unwrap().persona, persona);
    let selected = door.create_local("Other".into()).await.unwrap();
    assert_ne!(personal, selected);
    assert!(
        door.choices()
            .await
            .unwrap()
            .iter()
            .any(|(id, _)| *id == selected)
    );
    let mut chosen = DomainClient::open_in(
        &endpoint,
        app.clone(),
        grant.clone(),
        "scratch",
        persona,
        selected,
    )
    .await
    .unwrap();
    chosen.listed().await.unwrap();
    chosen.close().await.unwrap();
    let other = f
        .reservoir
        .meres()
        .await
        .unwrap()
        .into_iter()
        .find(|r| r.route_key() != "scratch")
        .unwrap();
    let mut dest = f
        .catalog
        .update(|c| c.open(&mere_route_id(&other.route_key()), &context("turnstone")))
        .await
        .unwrap();
    put(&mut dest, "Related");
    let from = door.read(personal).await.unwrap();
    let to = door.read(selected).await.unwrap();
    let change = Link::Assert {
        source: from.reading.facts[0].reference,
        target: to.reading.facts[0].reference,
        predicate: Uuid::new_v4(),
    };
    assert_eq!(
        door.submit(from, change).await.unwrap(),
        IntentResult::Accepted
    );
    door.close().await.unwrap();
    let mut again = Client::connect(&endpoint, app, grant).await.unwrap();
    let view = again.read(personal).await.unwrap().reading;
    assert!(matches!(view.edges.as_slice(), [Edge::Visible(_)]));
    again.close().await.unwrap();
    local_live_round_trip(&endpoint).await;
    picker::verify(&f,&endpoint,personal).await;
    service.abort();
    let _ = service.await;
}

mod picker;

async fn local_live_round_trip(endpoint: &str) {
    use crate::resident_reservoir::live::{
        Command, Decision, Edits, Material, Owner, Session, TextEdit,
    };
    use crate::resident_reservoir::mere_client_declaration;
    let grant = mere_client_declaration();
    let owner = Owner::share(
        endpoint.to_owned(),
        "turnstone",
        grant.clone(),
        "Selection".into(),
        Material::Text(vec!["draft ".to_owned()]),
        Arc::new(|| {}),
    )
    .unwrap();
    let mut controller = Session::connect(endpoint, "turnstone", grant, "typed tool".into())
        .await
        .unwrap();
    let id = tokio::time::timeout(Duration::from_secs(12), async {
        loop {
            if let Some(listing) = controller.offers().await.unwrap().first() {
                break listing.id;
            }
            if let Some(request) = owner.poll() {
                panic!("{:?}", request.command)
            }
            tokio::time::sleep(Duration::from_millis(60)).await;
        }
    })
    .await
    .unwrap();
    let receiver = tokio::task::spawn_blocking(move || {
        let deadline = std::time::Instant::now() + Duration::from_secs(25);
        let mut count = 0;
        while std::time::Instant::now() < deadline {
            let Some(request) = owner.poll() else {
                std::thread::sleep(Duration::from_millis(10));
                continue;
            };
            assert!(request.is_live());
            assert_eq!(request.caller, "turnstone");
            assert_eq!(request.tool, "typed tool");
            count += 1;
            match (count, &request.command) {
                (1, Command::Read) | (2, Command::Review(Edits::Text(_))) | (3, Command::Check) => {
                    request.reply(Decision::Yes)
                },
                (4, Command::Apply) => {
                    request.reply(Decision::Applied);
                    return;
                },
                _ => panic!("Unexpected request {:?}", request.command),
            }
        }
        panic!("timed out waiting for receiving editor")
    });
    let value = controller.read(id).await.unwrap();
    assert_eq!(value, Material::Text(vec!["draft ".to_owned()]));
    assert!(controller.ready(id).await);
    assert!(controller.offers().await.unwrap().is_empty());
    let review = Command::Review(Edits::Text(vec![TextEdit::Replace {
        window: 0,
        start: 5,
        end: 6,
        value: String::new(),
    }]));
    assert_eq!(controller.ask(id, review).await.unwrap(), Decision::Yes);
    assert_eq!(
        controller.ask(id, Command::Check).await.unwrap(),
        Decision::Yes
    );
    assert_eq!(
        controller.ask(id, Command::Apply).await.unwrap(),
        Decision::Applied
    );
    receiver.await.unwrap();
    assert!(controller.ask(id, Command::Apply).await.is_err());
}
