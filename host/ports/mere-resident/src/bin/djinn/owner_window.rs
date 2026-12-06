// Copyright 2026 Mark Alan Boykin
// SPDX-License-Identifier: MPL-2.0

use mere_overmap::owner_window::{CatalogEntry, Focus, Frame, Page, Request, SearchHit};
use mere_resident::resident_mere::MereRoutes;
use mere_resident::resident_reservoir::ResidentReservoir;
use mere_resident::resident_status::PanelOpener;
use std::process::Stdio;
use std::sync::{Arc, Mutex};
use tokio::io::{AsyncBufReadExt, AsyncWriteExt, BufReader};
use tokio::sync::watch;

pub(super) fn opener(
    routes: Option<MereRoutes>,
    reader: impl Fn() -> Option<ResidentReservoir> + Send + Sync + 'static,
    launch: super::PinnedLaunch,
) -> PanelOpener {
    let reader = Arc::new(reader);
    let current = Mutex::new(None::<watch::Sender<Focus>>);
    let runtime = tokio::runtime::Handle::current();
    Arc::new(move |focus| {
        let mut current = current.lock().map_err(|_| "Mere window unavailable")?;
        if current
            .as_ref()
            .is_some_and(|tx| tx.send(focus.clone()).is_ok())
        {
            return Ok(());
        }
        let exe = std::env::current_exe()
            .map_err(|_| "Mere window unavailable")?
            .with_file_name(format!("mere-panel{}", std::env::consts::EXE_SUFFIX));
        let mut command = tokio::process::Command::new(exe);
        command
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::null())
            .kill_on_drop(true);
        #[cfg(windows)]
        command.creation_flags(0x08000000);
        let mut child = command
            .spawn()
            .map_err(|_| "The Mere window is not installed.")?;
        let mut output = child.stdin.take().ok_or("Mere window unavailable")?;
        let mut requests =
            BufReader::new(child.stdout.take().ok_or("Mere window unavailable")?).lines();
        let (tx, mut focus_rx) = watch::channel(focus.clone());
        *current = Some(tx);
        let (routes, reader, launch) = (routes.clone(), reader.clone(), launch.clone());
        runtime.spawn(async move {
            let mut page = Page::Focus(focus);
            let mut search = None;
            let mut last_matches = None;
            let mut cache = Default::default();
            let mut refresh = tokio::time::interval(std::time::Duration::from_secs(1));
            refresh.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Skip);
            let mut previous = None;
            loop {
                let mut notice = None;
                tokio::select! {
                    result = focus_rx.changed() => {
                        if result.is_err() { break; }
                        page = Page::Focus(focus_rx.borrow_and_update().clone());
                        previous = None;
                        search = None;
                        last_matches = None;
                        if !send(&mut output, &Frame::Reveal).await { break; }
                    }
                    line = requests.next_line() => {
                        let Ok(Some(line)) = line else { break; };
                        match serde_json::from_str::<Request>(&line) {
                            Ok(Request::Read(next)) => { page = next; search = None; last_matches = None; }
                            Ok(Request::Search {focus, query}) => {
                                search = match &page {
                                    Page::Graph(active) if active == &focus && !query.trim().is_empty() => Some((focus, query)),
                                    _ => None,
                                };
                                last_matches = None;
                            }
                            Ok(Request::OpenTurnstone(selection)) => {
                                notice = open_turnstone(&page, &selection, None, reader(), routes.as_ref(), &launch)
                                    .await.err().map(Frame::Notice);
                            }
                            Ok(Request::OpenRecord { focus, record }) => {
                                notice = open_turnstone(&page, &focus, Some(record), reader(), routes.as_ref(), &launch)
                                    .await.err().map(Frame::Notice);
                            }
                            Err(_) => break,
                        }
                    }
                    _ = refresh.tick() => {}
                }
                let frame = snapshot(&page, reader(), routes.as_ref()).await;
                if let Frame::Graph { focus, reading: Ok(_) } = &frame {
                    page = Page::Graph(focus.clone());
                }
                if !matches!(frame, Frame::Graph {reading: Ok(_), ..}) { search = None; last_matches = None; }
                if search.is_none() { cache = Default::default(); }
                if previous.as_ref() != Some(&frame) {
                    if !send(&mut output, &frame).await { break; }
                    previous = Some(frame);
                }
                if let Some((focus, query)) = &search {
                    let hits = search_readable(reader(), routes.as_ref(), query, &mut cache).await;
                    let matches = Frame::Matches {focus: focus.clone(), query: query.clone(), hits};
                    if last_matches.as_ref() != Some(&matches) {
                        if !send(&mut output, &matches).await { break; }
                        last_matches = Some(matches);
                    }
                }
                if let Some(notice) = notice && !send(&mut output, &notice).await { break; }
            }
            drop(output);
            let _ = child.kill().await;
        });
        Ok(())
    })
}

/// Only read sessions already served under the current persona or its admitted
/// replicas. A catalog row by itself never authorizes reading a saved record.
async fn search_readable(
    reservoir: Option<ResidentReservoir>,
    routes: Option<&MereRoutes>,
    query: &str,
    cache: &mut mere_resident::resident_mere::owner_graph::OwnerSearch,
) -> Result<Vec<SearchHit>, String> {
    let reservoir = reservoir.ok_or("Reservoir unavailable.")?;
    let routes = routes.ok_or("Mere unavailable.")?;
    Ok(routes
        .search_owner_records(reservoir.meres().await?, query, cache)
        .await)
}

fn matches_focus(focus: &Focus, record: &pandect::MereRecord) -> bool {
    focus.matches(&record.domain, record.id)
}

async fn open_turnstone(
    page: &Page,
    selection: &Focus,
    node: Option<uuid::Uuid>,
    reservoir: Option<ResidentReservoir>,
    routes: Option<&MereRoutes>,
    launch: &super::PinnedLaunch,
) -> Result<(), String> {
    let (Page::Focus(focus) | Page::Graph(focus)) = page else {
        return Err("Select a mere first.".into());
    };
    if focus != selection {
        return Err("The focused mere changed.".into());
    }
    let record = reservoir
        .ok_or("Reservoir unavailable.")?
        .meres()
        .await?
        .into_iter()
        .find(|r| matches_focus(focus, r))
        .ok_or("The selected mere is unavailable.")?;
    let address = routes
        .ok_or("Mere unavailable.")?
        .turnstone_destination(&record, selection.graph, node)
        .await?;
    launch("turnstone", Some(&address))
}

async fn send(pipe: &mut tokio::process::ChildStdin, frame: &Frame) -> bool {
    let Ok(mut bytes) = serde_json::to_vec(frame) else {
        return false;
    };
    bytes.push(b'\n');
    pipe.write_all(&bytes).await.is_ok()
}

async fn snapshot(
    page: &Page,
    reservoir: Option<ResidentReservoir>,
    routes: Option<&MereRoutes>,
) -> Frame {
    let records = match reservoir {
        Some(reservoir) => reservoir.meres().await.ok(),
        None => None,
    };
    if let Page::Graph(focus) = page {
        let record = records
            .as_ref()
            .and_then(|rows| rows.iter().find(|r| matches_focus(focus, r)));
        let reading = match (record, routes) {
            (Some(record), Some(routes)) => routes.owner_saved_graph(record, focus.graph).await,
            _ => Err("This mere is locked or unavailable.".into()),
        };
        let mut focus = focus.clone();
        if let Ok(saved) = &reading {
            focus.graph = saved.selected;
        }
        return Frame::Graph { focus, reading };
    }
    let Page::Focus(focus) = page else {
        return Frame::Browse(records.map(|rows| {
            rows.into_iter()
                .map(|m| CatalogEntry {
                    domain: m.domain,
                    id: m.id,
                })
                .collect()
        }));
    };
    let mut apps = None;
    let mut people = focus.graph.map(|_| ("this graph".into(), None));
    let mut available = false;
    if let (Some(mere), Some(routes)) = (
        records
            .as_ref()
            .and_then(|rows| rows.iter().find(|m| matches_focus(focus, m))),
        routes,
    ) {
        apps = routes.owner_panel_apps(mere).await.ok().map(|rows| {
            rows.into_iter()
                .map(|r| {
                    format!(
                        "{} ({})",
                        r.application,
                        match (r.explicit, r.ambient) {
                            (true, true) => "direct and ambient",
                            (false, true) => "ambient",
                            _ => "direct",
                        }
                    )
                })
                .collect()
        });
        available = apps.is_some();
        if let Some(id) = focus.graph
            && let Ok(graph) = routes.owner_panel_graph(mere, id).await
        {
            people = Some((
                graph.name,
                Some(
                    graph
                        .guest
                        .into_iter()
                        .map(|(who, edit)| {
                            format!("{who} ({})", if edit { "can edit" } else { "can read" })
                        })
                        .collect(),
                ),
            ));
        }
    }
    Frame::Focus {
        focus: focus.clone(),
        apps,
        people,
        available,
    }
}
