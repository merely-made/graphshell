use cambium::{TitleBarSlot, button, el};
use cambium_genet_winit_host::{
    HostHooks, HostOptions, Init, WindowCommands, desktop_window, inert_hooks,
};
use mere_overmap::owner_window::{Focus, Frame, Page, Request};
use mere_view::access_panel::{AccessList, FocusedMere, PanelAction, access_panel};
use std::io::{BufRead, Write};
use std::sync::mpsc;
mod friends;
mod graph;
mod navigation;
mod remote;
mod route;
mod source;

struct State {
    copies: Option<mere_overmap::owner_window::CopyMenu>,
    picker: Option<mere_overmap::owner_window::Pick>,
    frame: Option<Frame>,
    notice: Option<String>,
    commands: WindowCommands,
    graph: Option<graph::Browser>,
    nav: navigation::Navigation,
    remote: remote::Sources,
    friends: friends::Friends,
    route: Option<route::Route>,
}

type View = TitleBarSlot<State>;
type Logic = fn(&State) -> View;

impl State {
    fn request(&mut self, req: Request) {
        let mut stdout = std::io::stdout().lock();
        if writeln!(
            stdout,
            "{}",
            serde_json::to_string(&req).expect("window request")
        )
        .and_then(|_| stdout.flush())
        .is_err()
        {
            self.frame = None;
            self.graph = None;
            self.route = None;
            self.nav = Default::default();
            self.notice = Some("Djinn is unavailable.".into());
        } else {
            self.notice = None;
        }
    }
}

fn access(rows: &Option<Vec<String>>) -> AccessList {
    rows.clone()
        .map_or(AccessList::Unavailable, AccessList::Available)
}

fn view(state: &State) -> View {
    let body: View = if let Some(pick) = &state.picker {
        let id = pick.id;
        let mut rows: Vec<View> = vec![
            Box::new(el(
                "h2",
                format!("Let {} read from {}?", pick.app, pick.home),
            )),
            Box::new(el(
                "p",
                "Choose one item. Access ends when this view closes. Links do not grant access to their targets.",
            )),
            Box::new(button("Decline", move |s: &mut State, _| {
                s.request(Request::DecideRead { id, choice: None })
            })),
        ];
        for choice in pick.alternatives.iter().cloned() {
            let verb = if choice.item.is_some() {
                "Read item"
            } else {
                "Allow whole domain"
            };
            let label = format!("{verb} · {} · {}", choice.domain, choice.label);
            rows.push(Box::new(button(label, move |s: &mut State, _| {
                s.request(Request::DecideRead {
                    id,
                    choice: Some(choice.clone()),
                })
            })));
        }
        Box::new(el("section", rows).attr("class", "owner-catalog").attr(
            "style",
            "display:flex;flex-direction:column;gap:8px;overflow:auto;max-height:85vh",
        ))
    } else if let Some(menu) = &state.copies {
        let token = menu.token;
        let mut rows: Vec<View> = vec![
            Box::new(el("h2", "Import copies")),
            Box::new(el("p", menu.text.clone()).attr("style", "white-space:pre-wrap")),
        ];
        rows.push(Box::new(button("Close comparison", |s: &mut State, _| {
            s.copies = None
        })));
        for (index, label) in menu.actions.iter().cloned().enumerate() {
            rows.push(Box::new(button(label, move |s: &mut State, _| {
                if s.copies.as_ref().is_some_and(|m| m.token == token) {
                    s.copies = None;
                    s.request(Request::Copies(Some((token, index))));
                }
            })));
        }
        Box::new(el("section", rows).attr("class", "owner-catalog").attr(
            "style",
            "display:flex;flex-direction:column;gap:8px;overflow:auto;max-height:85vh",
        ))
    } else if let Some(browser) = &state.graph {
        browser.render(state)
    } else {
        match &state.frame {
            Some(Frame::Focus {
                focus,
                apps,
                people,
                available,
            }) => {
                let mere = focus.domain.as_ref().map(|domain| FocusedMere {
                    domain: domain.to_string(),
                    apps: access(apps),
                    graph: people
                        .as_ref()
                        .map(|(name, rows)| (name.clone(), access(rows))),
                    available: *available,
                });
                let focus = focus.clone();
                access_panel(mere.as_ref(), move |s: &mut State, action| match action {
                    PanelAction::Browse => s.request(Request::Read(Page::Browse)),
                    PanelAction::OpenFullView => {
                        s.request(Request::Read(Page::Graph(focus.clone())));
                    },
                    PanelAction::OpenTurnstone => s.request(Request::OpenTurnstone(focus.clone())),
                })
            },
            Some(Frame::Browse(rows)) => {
                let mut items: Vec<View> = vec![Box::new(el("h2", "Your meres"))];
                match rows {
                    Some(rows) if !rows.is_empty() => {
                        for row in rows {
                            let focus = Focus {
                                domain: Some(row.domain.clone()),
                                mere_id: Some(row.id),
                                graph: None,
                            };
                            items.push(Box::new(button(
                                format!(
                                    "{} · {}",
                                    row.home.as_deref().unwrap_or("Unknown Mere"),
                                    row.domain
                                ),
                                move |s: &mut State, _| {
                                    s.request(Request::Read(Page::Graph(focus.clone())));
                                },
                            )));
                        }
                    },
                    Some(_) => items.push(Box::new(el("p", "This reservoir has no meres."))),
                    None => items.push(Box::new(el("p", "Reservoir unavailable."))),
                }
                for (id, label) in &state.remote.status.sources {
                    if let Some(address) = state.remote.status.addresses.get(id) {
                        let source = id.clone();
                        let focus = address.clone();
                        items.push(Box::new(button(
                            format!("Open {label}"),
                            move |s: &mut State, _| {
                                s.request(Request::Read(Page::RemoteGraph {
                                    source: source.clone(),
                                    focus: focus.clone(),
                                }))
                            },
                        )));
                    }
                }
                items.push(Box::new(button("Import copies…", |s: &mut State, _| {
                    s.request(Request::Copies(None))
                })));
                items.extend(state.remote_actions(None));
                items.extend(state.friend_actions());
                Box::new(el("section", items).attr("class", "owner-catalog"))
            },
            Some(Frame::RemoteLoading { source, focus }) => {
                state.remote_wait(source, focus, "Opening invited graph…")
            },
            Some(Frame::RemoteGraph {
                source,
                focus,
                reading: Err(message),
            }) => state.remote_wait(source, focus, message),
            _ => Box::new(el("p", "Waiting for Djinn...")),
        }
    };
    let notice = state.notice.clone().unwrap_or_default();
    desktop_window(
        "M",
        "Mere",
        &state.commands,
        Box::new(el("main", (body, el("p", notice).attr("role", "status")))),
    )
}

fn panel_sheet() -> String {
    format!(
        "{}\n{}\n{}\n{}\n{}",
        cambium::SHELL_CSS,
        cambium::TITLE_BAR_CSS,
        cambium::GRAPH_CANVAS_SWATCH_CSS,
        mere_view::MERE_VIEW_CSS,
        include_str!(concat!(env!("OUT_DIR"), "/panel.css"))
    )
}

fn main() {
    if std::env::args_os().nth(1).as_deref() == Some(std::ffi::OsStr::new("--source")) {
        let mut args = std::env::args_os().skip(2);
        if let (Some(path), None) = (args.next(), args.next()) {
            match source::run(std::path::Path::new(&path)) {
                Ok(()) => return,
                Err(e) => eprintln!("Source: {e}"),
            }
        } else {
            eprintln!("usage: mere-panel --source <file>");
        }
        std::process::exit(1);
    }
    let (tx, rx) = mpsc::channel();
    let mut hooks: HostHooks<State, Logic, View> = inert_hooks();
    hooks.after_wake = Box::new(move |ctx| {
        while let Ok(frame) = rx.try_recv() {
            ctx.runner.update(|s| match frame {
                Some(Frame::Copies(menu)) => {
                    s.copies = Some(menu);
                    s.notice = None;
                },
                Some(Frame::ReadPicker(picker)) => s.picker = picker,
                Some(Frame::RemoteLoading { source, focus }) => {
                    s.route = None;
                    s.remote.origin = Some(source.clone());
                    s.graph = None;
                    s.notice = None;
                    s.frame = Some(Frame::RemoteLoading { source, focus });
                },
                Some(Frame::RemoteStatus(status)) => s.update_remote_status(status),
                Some(Frame::FriendReadingStatus(status)) => s.friends.status = status,
                Some(Frame::Export { name, bytes }) => s.notice = remote::save(&name, &bytes).err(),
                Some(Frame::RemoteMatches {
                    source,
                    query,
                    hits,
                }) => {
                    if s.remote.search.as_ref() == Some(&source)
                        && s.nav.input.text().trim() == query
                    {
                        s.remote.destinations.clear();
                        s.nav.results = Some(hits.and_then(|rows| {
                            let status = &s.remote.status;
                            if !status.reservoirs.iter().any(|(id, _)| id == &source)
                                || rows
                                    .iter()
                                    .any(|(key, _)| !status.sources.iter().any(|(id, _)| id == key))
                            {
                                return Err("Invitation unavailable.".into());
                            }
                            Ok(rows
                                .into_iter()
                                .map(|(key, row)| {
                                    if let Some(id) = row.focus.mere_id {
                                        s.remote.destinations.insert(id.to_string(), key);
                                    }
                                    row
                                })
                                .collect())
                        }));
                    }
                },
                Some(Frame::RemoteGraph {
                    source,
                    focus,
                    reading,
                }) => {
                    if s.remote.origin.as_ref() != Some(&source) {
                        s.graph = None;
                    }
                    s.remote.origin = Some(source.clone());
                    s.notice = None;
                    match reading {
                        Ok(saved) => {
                            s.route = None;
                            s.frame = None;
                            graph::Browser::receive(
                                &mut s.graph,
                                focus,
                                Ok(graph::Reading::saved(saved)),
                            );
                            s.arrived();
                        },
                        Err(message) => {
                            s.stop_remote_search();
                            s.nav.results = None;
                            s.graph = None;
                            s.frame = Some(Frame::RemoteGraph {
                                source,
                                focus,
                                reading: Err(message),
                            });
                        },
                    }
                },
                Some(Frame::Reveal) => {
                    s.route = None;
                    s.remote.reset();
                    s.frame = None;
                    s.graph = None;
                    s.notice = None;
                    s.nav = Default::default();
                    s.commands.show();
                },
                Some(Frame::Notice(text)) => s.notice = Some(text),
                Some(Frame::Route {
                    focus,
                    generation,
                    descriptor,
                }) => s.open_route(focus, generation, descriptor),
                Some(Frame::RouteItem { generation, item }) => s.route_item(generation, &item),
                Some(Frame::Matches { focus, query, hits }) => {
                    if s.graph.as_ref().is_some_and(|g| g.focus == focus)
                        && s.nav.all
                        && s.nav.input.text().trim() == query
                    {
                        s.nav.results = Some(hits);
                    }
                },
                Some(frame) => {
                    s.route = None;
                    s.remote.reset();
                    s.nav = Default::default();
                    s.graph = None;
                    s.frame = Some(frame);
                    s.notice = None;
                },
                None => {
                    s.route = None;
                    s.frame = None;
                    s.graph = None;
                    s.commands.close();
                },
            });
        }
    });
    hooks.frame = Box::new(|ctx| {
        graph::sync(ctx);
        false
    });
    let options = HostOptions {
        title: "Mere | Djinn".into(),
        initial_logical_size: (500., 408.),
        window_frame: cambium_genet_winit_host::platform_window_frame(),
        ..Default::default()
    };
    let result = cambium_genet_winit_host::run(
        options,
        move |_, commands, wake| {
            let wake = wake.clone();
            std::thread::spawn(move || {
                for line in std::io::stdin().lock().lines().map_while(Result::ok) {
                    let Ok(frame) = serde_json::from_str::<Frame>(&line) else {
                        break;
                    };
                    if tx.send(Some(frame)).is_err() {
                        return;
                    }
                    wake.wake();
                }
                let _ = tx.send(None);
                wake.wake();
            });
            Init {
                state: State {
                    copies: None,
                    picker: None,
                    frame: None,
                    notice: None,
                    commands: commands.clone(),
                    graph: None,
                    nav: Default::default(),
                    remote: Default::default(),
                    friends: Default::default(),
                    route: None,
                },
                logic: view as Logic,
                sheet: panel_sheet(),
                fonts: Vec::new(),
                images: Vec::new(),
            }
        },
        hooks,
    );
    if result.is_err() {
        std::process::exit(1);
    }
}
