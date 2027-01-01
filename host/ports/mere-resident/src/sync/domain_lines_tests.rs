use super::*;
use crate::domain_client::{DomainClient, Line, MOVED, combine};
use crate::resident_blobs::ResidentBlobCustody;
use graphshell_host::endpoint_catalog::ResidentEndpointSession;
use kernel::graph::Graph;
use mere::model::{Author, GraphScope, NodeProperty, ResourceNode};
use mere::session::SessionGraph;
use mere_records::{Held, put_record, record_of};
use std::collections::BTreeMap;

const DOMAIN: &str = "practice-lines";
const PREFIX: &str = "mere://lines/";
const VALUE: &str = "mere://lines-vocabulary/value";
const CLASS: &str = "mere://lines-vocabulary/Record";

#[path = "domain_sessions_tests.rs"]
mod sessions;

#[path = "domain_arrivals_tests.rs"]
mod arrivals;

#[path = "domain_size_tests.rs"]
mod size;

#[path = "domain_carry_tests.rs"]
pub(crate) mod carry;

#[path = "domain_home_tests.rs"]
mod home;

type Client = DomainClient<ResidentEndpointSession>;
type Kept = BTreeMap<String, String>;

async fn session(catalog: &AppEndpointCatalog) -> ResidentEndpointSession {
    let context = crate::resident_mere::fixture::context("woodshed");
    let route = format!("mere/{DOMAIN}");
    let opened = catalog.update(|catalog| catalog.open(&route, &context));
    opened.await.unwrap()
}

async fn door(catalog: &AppEndpointCatalog) -> Client {
    DomainClient::over(session(catalog).await, DOMAIN, "woodshed".into())
}

fn kept(pairs: &[(&str, &str)]) -> Kept {
    let pairs = pairs.iter();
    pairs.map(|(k, v)| (k.to_string(), v.to_string())).collect()
}

fn read(graph: &Graph) -> Result<Kept, String> {
    Ok(Held::of(graph)
        .resources
        .iter()
        .filter_map(|held| {
            let key = held.iri.strip_prefix(PREFIX)?;
            Some((key.into(), held.properties.first()?.value.clone()))
        })
        .collect())
}

fn write(graph: &mut Graph, wanted: &Kept) -> Result<(), String> {
    let held = read(graph)?;
    for (key, value) in wanted.iter().filter(|(k, v)| held.get(*k) != Some(v)) {
        let iri = format!("{PREFIX}{key}");
        let property = NodeProperty {
            statement_id: format!("{iri}#value"),
            predicate: VALUE.into(),
            value: value.clone(),
            datatype: None,
            lang: None,
            graph_scope: GraphScope::Default,
            provenance_iri: None,
            asserted_at_ms: None,
        };
        let id = ResourceNode::for_term(&iri).id();
        SessionGraph::write_resource_record(graph, &Author::user(), id, None)?;
        put_record(graph, record_of(&iri, CLASS, &[property])?)?;
    }
    Ok(())
}

fn merge(shared: &[Kept], ours: &Kept, theirs: &Kept) -> Result<Kept, String> {
    let mut merged = ours.clone();
    for (key, there) in theirs {
        let was =
            |side: Option<&String>| !shared.is_empty() && shared.iter().all(|b| b.get(key) == side);
        match ours.get(key) {
            Some(here) if here == there || was(Some(there)) => {},
            None if was(Some(there)) => {},
            Some(here) if !was(Some(here)) => return Err(format!("both changed {key}")),
            _ => drop(merged.insert(key.clone(), there.clone())),
        }
    }
    Ok(merged)
}

fn together(lines: &[Line]) -> Result<Option<Kept>, String> {
    let lines = lines.iter().map(|line| line.versions(read));
    combine(&lines.collect::<Result<Vec<_>, _>>()?, merge)
}

async fn change(client: &mut Client, pairs: &[(&str, &str)]) {
    loop {
        let lines = client.lines().await.unwrap();
        let mut wanted = together(&lines).unwrap().unwrap_or_default();
        wanted.extend(kept(pairs));
        match client
            .settle("Lines", &lines, |graph| write(graph, &wanted))
            .await
        {
            Err(reason) if reason == MOVED => {},
            saved => return saved.unwrap(),
        }
    }
}

async fn until(client: &mut Client, what: &str, ready: impl Fn(&[Line]) -> bool) -> Vec<Line> {
    for _ in 0..300 {
        match client.lines().await {
            Ok(lines) if ready(&lines) => return lines,
            Err(reason) if reason != MOVED => panic!("{what}: {reason}"),
            _ => {},
        }
        tokio::time::sleep(Duration::from_millis(100)).await;
    }
    panic!("{what}")
}

fn shape(lines: &[Line]) -> Vec<(usize, usize, bool)> {
    let shape = lines.iter();
    shape
        .map(|l| (l.heads.len(), l.shared.len(), l.retired))
        .collect()
}

async fn served(
    root: &Path,
    host: Arc<PersonalSyncHost>,
    seed: u8,
    blobs: ResidentBlobCustody,
) -> (MereRoutes, ResidentReservoir, AppEndpointCatalog) {
    let (resident, record, catalog, grants) = opened(root, DOMAIN, None).await;
    let person = crate::resident_mere::fixture::retained_persona();
    let owned = DomainRegistration::new(
        DOMAIN,
        AppId::new("woodshed"),
        "v1",
        Authority::graph(Arc::new(|_, _| Ok(()))),
    );
    let routes = MereRoutes::new(root.to_path_buf(), person, catalog.clone(), grants)
        .with_registry(&DomainRegistry::new().register(owned).unwrap())
        .unwrap()
        .with_causal_domains([DOMAIN.to_string()].into())
        .with_domain_transport(Some(host), signer(seed))
        .with_domain_blobs(blobs);
    routes.load_access(&resident).await.unwrap();
    routes.serve(&record).await.unwrap();
    (routes, resident, catalog)
}

pub(crate) async fn exercise_lines(
    dir: &Path,
    hosts: [Arc<PersonalSyncHost>; 2],
    blobs: [ResidentBlobCustody; 2],
) {
    let mut devices = Vec::new();
    for (n, (host, blobs)) in hosts.into_iter().zip(blobs).enumerate() {
        let root = dir.join(format!("lines-reservoir-{n}"));
        devices.push(served(&root, host, [0xc2, 0xc3][n], blobs).await);
    }
    let mut here = door(&devices[0].2).await;
    let mut there = door(&devices[1].2).await;

    tokio::join!(
        change(&mut here, &[("same", "1"), ("left", "1")]),
        change(&mut there, &[("same", "1"), ("right", "1")]),
    );
    let all = kept(&[("left", "1"), ("right", "1"), ("same", "1")]);
    let both = until(&mut here, "both devices' own lines arrive", |lines| {
        together(lines).unwrap() == Some(all.clone())
    })
    .await;
    if both.len() == 2 {
        assert_eq!(shape(&both), [(1, 0, false), (1, 0, false)]);
        change(&mut here, &[("joined", "1")]).await;
    } else {
        change(&mut there, &[("joined", "1")]).await;
    }
    for client in [&mut here, &mut there] {
        let one = until(client, "one line is left", |lines| {
            shape(lines) == [(1, 0, false)] && together(lines).unwrap().unwrap().len() == 4
        })
        .await;
        let held = read(&one[0].heads[0].graph).unwrap();
        assert_eq!(held.len(), 4, "{held:?}");
    }

    let (left, right) = (here.lines().await.unwrap(), there.lines().await.unwrap());
    let edited = |lines: &[Line], pair| {
        let mut wanted = together(lines).unwrap().unwrap();
        wanted.extend(kept(&[pair]));
        wanted
    };
    let ours = edited(&left, ("left", "2"));
    let theirs = edited(&right, ("right", "2"));
    let (a, b) = tokio::join!(
        here.settle("Lines", &left, |graph| write(graph, &ours)),
        there.settle("Lines", &right, |graph| write(graph, &theirs)),
    );
    if a.is_err() {
        change(&mut here, &[("left", "2")]).await;
    }
    if b.is_err() {
        change(&mut there, &[("right", "2")]).await;
    }
    let wanted = kept(&[
        ("joined", "1"),
        ("left", "2"),
        ("right", "2"),
        ("same", "1"),
    ]);
    for client in [&mut here, &mut there] {
        until(client, "neither edit undoes the other", |lines| {
            together(lines).unwrap() == Some(wanted.clone())
        })
        .await;
    }
    let lines = here.lines().await.unwrap();
    if lines[0].heads.len() == 2 {
        assert_eq!(lines[0].shared.len(), 1);
        let kept = kept(&[("same", "2")]);
        here.edit_head(&lines[0].heads[1], |graph| write(graph, &kept))
            .await
            .unwrap();
        let lines = here.lines().await.unwrap();
        assert_eq!(
            shape(&lines),
            [(2, 1, false)],
            "the other head stays as it was"
        );
    }
    change(&mut here, &[("after", "1")]).await;
    let settled = until(&mut there, "the settled line arrives", |lines| {
        shape(lines) == [(1, 0, false)] && read(&lines[0].heads[0].graph).unwrap().len() == 5
    })
    .await;
    assert_eq!(settled[0].heads.len(), 1);
    assert!(
        !there.moved(there.seen()).await.unwrap(),
        "nothing new is waiting"
    );
    change(&mut here, &[("later", "1")]).await;
    for attempt in 0.. {
        if there.moved(there.seen()).await.unwrap() {
            break;
        }
        assert!(attempt < 300, "a later edit is noticed");
        tokio::time::sleep(Duration::from_millis(100)).await;
    }
    let [here, there] = sessions::exercise(here, there).await;
    drop((here, there));
    for (routes, ..) in devices {
        routes.close_domains().await.unwrap();
    }
}
