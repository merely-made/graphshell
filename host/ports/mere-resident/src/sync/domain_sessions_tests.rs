use super::*;
use kernel::graph::difference::difference;
use std::sync::Arc;

fn large(names: &str, count: usize, bytes: usize) -> Kept {
    let mut held = Kept::new();
    for n in 0..count {
        held.insert(format!("{names}{n}"), "x".repeat(bytes));
    }
    held
}

fn whole(_: Option<&Graph>, graph: &Graph) -> Result<(), String> {
    let held = Held::of(graph).resources;
    let empty = held.iter().any(|held| held.properties.is_empty());
    (!empty)
        .then_some(())
        .ok_or_else(|| "a record is empty".into())
}

fn steps(line: &Line, wanted: &Kept) -> Result<Vec<kernel::graph::CapturedDelta>, String> {
    let held = &line.heads[0].graph;
    let mut next = held.clone();
    write(&mut next, wanted)?;
    Ok(difference(held, &next).edits)
}

async fn edit(client: &mut Client, id: SessionId, wanted: &Kept) -> Result<(), String> {
    let line = client.line(id).await?.ok_or("no such session")?;
    let edits = steps(&line, wanted)?;
    client.save(&line, edits).await.map(drop)
}

pub(super) async fn exercise(here: Client, there: Client) -> [Client; 2] {
    let mut here = here.checked_by(Arc::new(whole));
    let mut there = there.checked_by(Arc::new(whole));
    let first = kept(&[("name", "first")]);
    let second = kept(&[("name", "second")]);
    let known = here.listed().await.unwrap().len();
    let (one, ()) = here
        .begin("One", |graph| write(graph, &first))
        .await
        .unwrap();
    let mut graph = Graph::new();
    write(&mut graph, &second).unwrap();
    let edits = difference(&Graph::new(), &graph).edits;
    let (two, graph) = here.start("Two", edits).await.unwrap();
    assert_eq!(read(&graph).unwrap(), second);
    assert_ne!(one, two);
    let listed = here.listed().await.unwrap();
    assert_eq!(listed.len(), known + 2);
    assert!(listed.iter().all(|session| !session.fork));

    let changed = kept(&[("name", "changed")]);
    edit(&mut here, one, &changed).await.unwrap();
    for (id, wanted) in [(one, &changed), (two, &second)] {
        let line = here.line(id).await.unwrap().unwrap();
        assert_eq!(line.id, id);
        assert_eq!(read(&line.heads[0].graph).unwrap(), *wanted);
    }

    let trashed = |listed: Vec<crate::domain_client::Session>| {
        let mut held = listed.into_iter().filter(|session| session.trashed);
        held.any(|session| session.id == two)
    };
    here.trash(two).await.unwrap();
    assert!(trashed(here.listed().await.unwrap()));
    assert!(here.line(two).await.unwrap().is_none());
    here.restore(two).await.unwrap();
    assert!(!trashed(here.listed().await.unwrap()));
    let line = here.line(two).await.unwrap().unwrap();
    assert_eq!(read(&line.heads[0].graph).unwrap(), second);
    assert!(here.trash(SessionId::new()).await.is_err());

    let mut forked = None;
    for attempt in 0..30 {
        let attempt = attempt.to_string();
        let line = here.line(one).await.unwrap().unwrap();
        let line_there = there.line(one).await.unwrap();
        let Some(line_there) = line_there.filter(|there| {
            let (a, b) = (&there.heads[0].graph, &line.heads[0].graph);
            there.heads.len() == 1 && read(a).unwrap() == read(b).unwrap()
        }) else {
            tokio::time::sleep(Duration::from_millis(200)).await;
            continue;
        };
        let ours = steps(&line, &kept(&[("ours", attempt.as_str())])).unwrap();
        let theirs = steps(&line_there, &kept(&[("theirs", attempt.as_str())])).unwrap();
        let mine = tokio::spawn(async move {
            let saved = here.save(&line, ours).await;
            (here, saved.is_ok())
        });
        let other = tokio::spawn(async move {
            let saved = there.save(&line_there, theirs).await;
            (there, saved.is_ok())
        });
        let (a, b);
        (here, a) = mine.await.unwrap();
        (there, b) = other.await.unwrap();
        if a && b {
            tokio::time::sleep(Duration::from_millis(500)).await;
            let line = here.line(one).await.unwrap().unwrap();
            if line.heads.len() == 2 {
                forked = Some(line);
                break;
            }
        }
    }
    let forked = [forked.expect("both devices edit one session at once")];
    let mut wanted = together(&forked).unwrap().unwrap();
    wanted.extend(large("settled", 12, 100_000));
    here.settle("One", &forked, |graph| write(graph, &wanted))
        .await
        .unwrap();
    for client in [&mut here, &mut there] {
        let mut arrived = false;
        let mut seen: Vec<Vec<String>> = Vec::new();
        for _ in 0..300 {
            let line = client.line(one).await.unwrap().unwrap();
            seen = line
                .heads
                .iter()
                .map(|head| {
                    read(&head.graph)
                        .unwrap()
                        .keys()
                        .cloned()
                        .collect::<Vec<_>>()
                })
                .collect();
            arrived = line.heads.len() == 1 && read(&line.heads[0].graph).unwrap() == wanted;
            if arrived {
                break;
            }
            tokio::time::sleep(Duration::from_millis(100)).await;
        }
        assert!(
            arrived,
            "a large settled session reaches each device: {seen:?}"
        );
    }
    let mut wanted = second.clone();
    wanted.extend(large("part", 16, 100_000));
    wanted.extend(large("single", 1, 512 * 1024));
    edit(&mut here, two, &wanted).await.unwrap();
    for device in [&mut here, &mut there] {
        let mut arrived = false;
        for _ in 0..400 {
            let line = device.line(two).await.unwrap();
            arrived = line.is_some_and(|line| {
                line.heads.iter().any(|head| read(&head.graph).unwrap() == wanted)
            });
            if arrived {
                break;
            }
            tokio::time::sleep(Duration::from_millis(100)).await;
        }
        assert!(arrived, "a record of 512 KB reaches each device");
    }

    [here, there]
}
