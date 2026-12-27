use mere_overmap::owner_window::{CatalogEntry, Focus, Frame, Page, Request, SearchHit};
use mere_resident::resident_mere::MereRoutes;
use mere_resident::resident_mere::owner_route::OwnerRoute;
use mere_resident::resident_reservoir::ResidentReservoir;
use mere_resident::resident_status::PanelOpener;
use std::process::Stdio;
use std::sync::{Arc, Mutex};
use tokio::io::{AsyncBufReadExt, AsyncWriteExt, BufReader};
use tokio::sync::watch;
#[path = "owner_window/remote_reads.rs"]
mod remote_reads;
use mere_overmap::owner_window::FriendReadingControl;
use mere_resident::friend_reading::FriendReading;

pub(super) fn opener(
    routes: Option<MereRoutes>,
    reader: impl Fn() -> Option<ResidentReservoir> + Send + Sync + 'static,
    launch: super::PinnedLaunch,
    remote: Option<Arc<mere_resident::remote_search::RemoteSearch>>,
    friends: Arc<FriendReading>,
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
        let remote = remote.clone();
        let friends = friends.clone();
        runtime.spawn(async move {
            let mut page = Page::Focus(focus);
            let mut search = None;
            let mut last_matches = None;
            let mut cache = Default::default();
            let mut refresh = tokio::time::interval(std::time::Duration::from_secs(1));
            refresh.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Skip);
            let mut previous = None::<Frame>;
            let mut previous_status = None;
            let mut previous_friends = None;
            let mut last_remote_read = None::<tokio::time::Instant>;
            let mut lease = None::<remote_reads::Lease>;
            let mut lookup = remote_reads::Task::<remote_reads::Matches>::default();
            let mut graph_read = remote_reads::Task::<Frame>::default();
            let mut route = None::<OpenRoute>;
            let mut generation = 0u64;
            loop {
                let mut notice = None;
                let mut completed_graph = None;
                tokio::select! {
                    result = lookup.finish() => {
                        match result {
                            Ok((frame, current)) => {
                                notice = frame;
                                lease = current;
                            }
                            Err(error) => notice = Some(Frame::Notice(error)),
                        }
                    }
                    result = graph_read.finish() => {
                        completed_graph = result.ok();
                    }
                    result = focus_rx.changed() => {
                        route = None;
                        lease = None;
                        lookup.cancel();
                        graph_read.cancel();
                        last_remote_read = None;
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
                            Ok(Request::Read(next)) => {
                                route = None;
                                lease = None;
                                lookup.cancel();
                                graph_read.cancel();
                                previous = None;
                                last_remote_read = None;
                                page = next;
                                search = None;
                                last_matches = None;
                            }
                            Ok(Request::Search { focus, query }) => {
                                search = match &page {
                                    Page::Graph(active) | Page::RemoteGraph { focus: active, .. }
                                        if active == &focus && !query.trim().is_empty() => Some((focus, query)),
                                    _ => None,
                                };
                                last_matches = None;
                            }
                            Ok(Request::RemoteControl(op)) => {
                                match remote_command(remote.as_ref(), &page, op).await {
                                    Ok(frame) => notice = frame,
                                    Err(e) => notice = Some(Frame::Notice(e)),
                                }
                            }
                            Ok(Request::FriendReading(op)) => {
                                notice = Some(friend_command(&friends, op).await.unwrap_or_else(Frame::Notice));
                            }
                            Ok(Request::RemoteClear) => {
                                lease = None;
                                lookup.cancel();
                            }
                            Ok(Request::RemoteSearch { source, query }) => {
                                search = None;
                                lease = None;
                                lookup.start(remote_reads::search(remote.clone(), source, query));
                            }
                            Ok(Request::OpenTurnstone(selection)) => {
                                notice = open_turnstone(&page, &selection, None, reader(), routes.as_ref(), &launch)
                                    .await.err().map(Frame::Notice);
                            }
                            Ok(Request::OpenRecord { focus, record }) => {
                                notice = open_turnstone(&page, &focus, Some(record), reader(), routes.as_ref(), &launch)
                                    .await.err().map(Frame::Notice);
                            }
                            Ok(Request::Route { generation: asked, item }) => {
                                if let Some(open) = &mut route
                                    && open.generation == asked
                                {
                                    notice = Some(match open.owner.answer(&item) {
                                        Ok(item) => Frame::RouteItem { generation: asked, item },
                                        Err(error) => Frame::Notice(error),
                                    });
                                }
                            }
                            Err(_) => break,
                        }
                    }
                    _ = refresh.tick() => {}
                }
                let status = match remote.as_ref() {
                    Some(service) => service.status().await,
                    None => Default::default(),
                };
                if previous_status.as_ref() != Some(&status) {
                    if !send(&mut output, &Frame::RemoteStatus(status.clone())).await {
                        break;
                    }
                    previous_status = Some(status.clone());
                }
                let reading = friends.status().await;
                if previous_friends.as_ref() != Some(&reading) {
                    if !send(&mut output, &Frame::FriendReadingStatus(reading.clone())).await {
                        break;
                    }
                    previous_friends = Some(reading);
                }
                if !status.available {
                    if let Some(Frame::RemoteMatches { hits, .. }) = &mut notice {
                        *hits = Err("The reservoir is locked.".into());
                    }
                    lookup.cancel();
                    graph_read.cancel();
                }
                if let Some(check) = lease.take() {
                    if !status
                        .reservoirs
                        .iter()
                        .any(|(id, _)| id == &check.reservoir)
                    {
                        if !send(&mut output, &check.lost()).await {
                            break;
                        }
                    } else if check.due()
                        && let Some(r) = &remote
                    {
                        lookup.start(check.verify(r.clone()));
                    } else {
                        lease = Some(check);
                    }
                }
                let frame = if let Page::RemoteGraph { source, focus } = &page {
                    if !status.sources.iter().any(|(id, _)| id == source) {
                        graph_read.cancel();
                        Frame::RemoteGraph {
                            source: source.clone(),
                            focus: focus.clone(),
                            reading: Err("The invited reservoir is unavailable.".into()),
                        }
                    } else if let Some(frame) = completed_graph {
                        last_remote_read = Some(tokio::time::Instant::now());
                        frame
                    } else {
                        if !graph_read.busy()
                            && last_remote_read
                                .is_none_or(|at| at.elapsed() >= std::time::Duration::from_secs(5))
                            && let Some(r) = &remote
                        {
                            graph_read.start(remote_reads::graph(
                                r.clone(),
                                source.clone(),
                                focus.clone(),
                            ));
                        }
                        previous.clone().unwrap_or_else(|| Frame::RemoteLoading {
                            source: source.clone(),
                            focus: focus.clone(),
                        })
                    }
                } else if let Page::Graph(focus) = &page {
                    let mut items = Vec::new();
                    let frame = owner_route(
                        focus,
                        &mut route,
                        &mut generation,
                        &mut items,
                        reader(),
                        routes.as_ref(),
                    )
                    .await;
                    if previous.as_ref() != Some(&frame) {
                        if !send(&mut output, &frame).await {
                            break;
                        }
                        previous = Some(frame.clone());
                    }
                    let mut sent = true;
                    for item in items {
                        sent = sent && send(&mut output, &item).await;
                    }
                    if !sent {
                        break;
                    }
                    frame
                } else {
                    snapshot(&page, reader(), routes.as_ref()).await
                };
                if let Frame::Route {
                    focus,
                    descriptor: Ok(_),
                    ..
                } = &frame
                {
                    page = Page::Graph(focus.clone());
                } else if let Frame::RemoteGraph {
                    source,
                    focus,
                    reading: Ok(_),
                } = &frame
                {
                    page = Page::RemoteGraph {
                        source: source.clone(),
                        focus: focus.clone(),
                    };
                }
                if !matches!(
                    frame,
                    Frame::Route { descriptor: Ok(_), .. } | Frame::RemoteGraph { reading: Ok(_), .. }
                ) {
                    search = None;
                    last_matches = None;
                }
                if search.is_none() {
                    cache = Default::default();
                }
                if previous.as_ref() != Some(&frame) {
                    if !send(&mut output, &frame).await {
                        break;
                    }
                    previous = Some(frame);
                }
                if let Some((focus, query)) = &search {
                    let hits = search_readable(reader(), routes.as_ref(), query, &mut cache).await;
                    let matches = Frame::Matches {
                        focus: focus.clone(),
                        query: query.clone(),
                        hits,
                    };
                    if last_matches.as_ref() != Some(&matches) {
                        if !send(&mut output, &matches).await {
                            break;
                        }
                        last_matches = Some(matches);
                    }
                }
                if let Some(notice) = notice
                    && !send(&mut output, &notice).await
                {
                    break;
                }
            }
            drop(output);
            let _ = child.kill().await;
        });
        Ok(())
    })
}

async fn friend_command(service: &Arc<FriendReading>, op: FriendReadingControl) -> Result<Frame, String> {
    let message = match op {
        FriendReadingControl::Enable(true) => {
            service.enable(true).await?;
            "This computer now reads Gemini pages for friends you give a permission."
        },
        FriendReadingControl::Enable(false) => {
            service.enable(false).await?;
            "This computer no longer reads pages for friends."
        },
        FriendReadingControl::Permit(asking) => {
            return Ok(Frame::Export {
                name: "gemini-reading-permission.json".into(),
                bytes: service.issue(&asking).await?,
            });
        },
        FriendReadingControl::Withdraw(id) => {
            service.withdraw(&id)?;
            "Permission withdrawn."
        },
    };
    Ok(Frame::Notice(message.into()))
}

async fn remote_command(
    service: Option<&Arc<mere_resident::remote_search::RemoteSearch>>,
    page: &Page,
    op: mere_overmap::owner_window::RemoteControl,
) -> Result<Option<Frame>, String> {
    use mere_overmap::owner_window::RemoteControl::*;
    let r = service.ok_or("Remote search is unavailable.")?;
    let message = match op {
        Enable(on) => {
            r.enable(on).await?;
            if on {
                "Remote search enabled."
            } else {
                "Remote search disabled."
            }
        },
        ExportContact => {
            return Ok(Some(Frame::Export {
                name: "mere-search-contact.json".into(),
                bytes: r.contact()?,
            }));
        },
        Invite { focus, contact } => {
            if !matches!(page,Page::Focus(f)|Page::Graph(f) if f==&focus) {
                return Err("Select a local mere first.".into());
            }
            return Ok(Some(Frame::Export {
                name: "mere-search-invitation.json".into(),
                bytes: r.issue(&focus, &contact).await?,
            }));
        },
        Import(bytes) => {
            r.import(&bytes)?;
            "Invitation added."
        },
        Withdraw(key) => {
            r.withdraw(&key)?;
            "Invitation withdrawn."
        },
    };
    Ok(Some(Frame::Notice(message.into())))
}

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
    let (Page::Focus(focus) | Page::Graph(focus) | Page::RemoteGraph { focus, .. }) = page else {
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

struct OpenRoute {
    generation: u64,
    focus: Focus,
    descriptor: Vec<u8>,
    owner: OwnerRoute,
}

async fn owner_route(
    focus: &Focus,
    route: &mut Option<OpenRoute>,
    generation: &mut u64,
    items: &mut Vec<Frame>,
    reservoir: Option<ResidentReservoir>,
    routes: Option<&MereRoutes>,
) -> Frame {
    if let Some(open) = route
        && open.focus == *focus
    {
        match open.owner.notices() {
            Ok(notices) => {
                items.extend(notices.into_iter().map(|item| Frame::RouteItem {
                    generation: open.generation,
                    item,
                }));
                return Frame::Route {
                    focus: open.focus.clone(),
                    generation: open.generation,
                    descriptor: Ok(open.descriptor.clone()),
                };
            },
            Err(error) => {
                *route = None;
                return Frame::Route {
                    focus: focus.clone(),
                    generation: 0,
                    descriptor: Err(error),
                };
            },
        }
    }
    *route = None;
    let records = match reservoir {
        Some(reservoir) => reservoir.meres().await.ok(),
        None => None,
    };
    let record = records
        .as_ref()
        .and_then(|rows| rows.iter().find(|r| matches_focus(focus, r)));
    let opened = match (record, routes) {
        (Some(record), Some(routes)) => routes.owner_route(record, focus.graph).await,
        _ => Err("This mere is locked or unavailable.".into()),
    };
    let owner = match opened.and_then(|owner| owner.descriptor().map(|bytes| (owner, bytes))) {
        Ok(owner) => owner,
        Err(error) => {
            return Frame::Route {
                focus: focus.clone(),
                generation: 0,
                descriptor: Err(error),
            };
        },
    };
    let (owner, descriptor) = owner;
    *generation += 1;
    let shown = Focus {
        graph: Some(owner.attached()),
        ..focus.clone()
    };
    *route = Some(OpenRoute {
        generation: *generation,
        focus: shown.clone(),
        descriptor: descriptor.clone(),
        owner,
    });
    Frame::Route {
        focus: shown,
        generation: *generation,
        descriptor: Ok(descriptor),
    }
}
