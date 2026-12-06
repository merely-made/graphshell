// Copyright 2026 Mark Alan Boykin
// SPDX-License-Identifier: MPL-2.0

use super::{State, View, graph::Browser};
use cambium::scope_navigation::{
    ScopeCommand, ScopeControls, ScopeDirection, ScopeNavigation, ScopeVisit, scope_controls,
};
use cambium::{Key, KeyEvent, NamedKey, TextFieldMode, TextInput, button, el, on_key};
use mere_overmap::owner_window::{Focus, Page, Request, SearchHit};
use mere_view::MereViewEvent;

type Visit = ScopeVisit<(Focus, Option<String>), ()>;

#[derive(Default)]
pub(super) struct Navigation {
    pub input: TextInput,
    pub all: bool,
    pub results: Option<Result<Vec<SearchHit>, String>>,
    history: ScopeNavigation<(Focus, Option<String>), ()>,
    pending: Option<(Visit, Option<bool>)>,
    menu: bool,
    pub(super) sessions: bool,
}

impl Browser {
    fn visit(&self) -> Visit {
        ScopeVisit {
            place: (self.focus.clone(), self.selected_key().cloned()),
            camera: self.view.camera_bookmark(),
            anchor: None,
        }
    }
    fn inspect(
        &mut self,
        record: Option<&String>,
        restore: Option<cambium::scope_navigation::ScopeCamera>,
    ) -> bool {
        if record.is_some_and(|k| !self.records.iter().any(|n| &n.key == k)) {
            return false;
        }
        self.shared().swatch();
        self.selected_record = record.cloned();
        self.view.focused = record.cloned();
        if let Some(key) = record {
            self.view.apply(MereViewEvent::Inspect {
                key: key.clone(),
                reveal: restore.is_none(),
            });
        }
        if let Some(camera) = restore {
            self.view.restore_camera(camera);
        }
        true
    }
}

impl State {
    pub(super) fn arrived(&mut self) {
        let Some(graph) = &mut self.graph else { return };
        if let Some((visit, direction)) = self.nav.pending.take() {
            if graph.focus != visit.place.0 {
                self.nav.pending = Some((visit, direction));
                return;
            }
            if !graph.inspect(visit.place.1.as_ref(), visit.camera) {
                self.notice = Some("The requested record is no longer available.".into());
                return;
            }
            if let Some(forward) = direction {
                self.nav.history.step(forward);
            }
            self.nav.history.visit(graph.visit());
        } else if self
            .nav
            .history
            .current()
            .is_none_or(|v| v.place.0 != graph.focus)
        {
            self.nav.history.visit(graph.visit());
        }
    }

    fn navigate(&mut self, visit: Visit, step: Option<bool>) {
        let Some(graph) = &self.graph else { return };
        let here = graph.visit();
        let local = here.place.0 == visit.place.0;
        if let Some(mut previous) = self.nav.history.current().cloned() {
            previous.camera = here.camera;
            self.nav.history.capture(previous);
        }
        self.clear_search();
        self.nav.menu = false;
        self.nav.sessions = false;
        let focus = visit.place.0.clone();
        self.nav.pending = Some((visit, step));
        if local {
            self.arrived();
        } else {
            self.request(Request::Read(Page::Graph(focus)));
        }
    }

    pub(super) fn open_session(&mut self, focus: Focus) {
        self.navigate(
            ScopeVisit {
                place: (focus, None),
                camera: None,
                anchor: None,
            },
            None,
        );
    }

    pub fn open_hit(&mut self, key: String) {
        if let Some(graph) = &self.graph {
            self.navigate(
                ScopeVisit {
                    place: (graph.focus.clone(), Some(key)),
                    camera: None,
                    anchor: None,
                },
                None,
            );
        }
    }

    fn clear_search(&mut self) {
        if self.nav.all
            && let Some(g) = &self.graph
        {
            self.request(Request::Search {
                focus: g.focus.clone(),
                query: String::new(),
            });
        }
        self.nav.input = Default::default();
        self.nav.results = None;
        self.nav.all = false;
    }

    fn query(&mut self) {
        if let Some(g) = &self.graph {
            self.request(Request::Search {
                focus: g.focus.clone(),
                query: self.nav.input.text().trim().into(),
            });
        }
    }

    fn hits(&self, graph: &Browser) -> Vec<SearchHit> {
        if self.nav.all {
            return self
                .nav
                .results
                .as_ref()
                .and_then(|v| v.as_ref().ok())
                .cloned()
                .unwrap_or_default();
        }
        let query = self.nav.input.text().trim().to_lowercase();
        let session = graph
            .model
            .sessions
            .iter()
            .find(|s| s.attached)
            .map(|s| s.name.as_str())
            .unwrap_or("");
        graph
            .records
            .iter()
            .filter(|n| n.matches_query(&query))
            .map(|n| SearchHit {
                focus: graph.focus.clone(),
                record: n.key.clone(),
                title: n.title.clone(),
                session: session.into(),
            })
            .collect()
    }

    fn choose(&mut self, hit: SearchHit) {
        self.navigate(
            ScopeVisit {
                place: (hit.focus, Some(hit.record)),
                camera: None,
                anchor: None,
            },
            None,
        );
    }

    fn type_query(&mut self, event: KeyEvent) {
        if matches!(event.key, Key::Named(NamedKey::Tab)) {
            return;
        }
        event.prevent_default();
        event.stop_propagation();
        match event.key {
            Key::Named(NamedKey::Escape) => self.clear_search(),
            Key::Named(NamedKey::Enter) => {
                if self.nav.all && self.nav.results.is_none() {
                    self.query();
                } else if let Some(hit) = self
                    .graph
                    .as_ref()
                    .and_then(|g| self.hits(g).into_iter().next())
                {
                    self.choose(hit);
                }
            },
            _ => {
                let before = self.nav.input.text().to_owned();
                self.nav.input.apply_key(&event, TextFieldMode::SingleLine);
                if before != self.nav.input.text() {
                    self.nav.menu = false;
                    self.nav.sessions = false;
                    self.nav.results = None;
                    if self.nav.all {
                        self.query();
                    }
                }
            },
        }
    }

    pub(super) fn navigation_bar(&self, graph: &Browser) -> View {
        let name = |v: &Visit| {
            v.place
                .0
                .domain
                .as_ref()
                .map(ToString::to_string)
                .unwrap_or_default()
        };
        let controls = ScopeControls {
            back: self.nav.history.destination(false).map(name),
            forward: self.nav.history.destination(true).map(name),
            up: (!self.nav.sessions).then(|| "Sessions".into()),
            down: self.nav.sessions.then(|| "Current session".into()),
            hint: None,
        };
        let compass = scope_controls(controls, |s: &mut State, cmd: ScopeCommand<()>| {
            if let ScopeCommand::Navigate(direction) = cmd {
                match direction {
                    ScopeDirection::Back | ScopeDirection::Forward => {
                        let f = direction == ScopeDirection::Forward;
                        if let Some(v) = s.nav.history.destination(f).cloned() {
                            s.navigate(v, Some(f));
                        }
                    },
                    ScopeDirection::Up => {
                        s.nav.sessions = true;
                        s.nav.menu = false;
                    },
                    ScopeDirection::Down => s.nav.sessions = false,
                }
            }
        });
        let session = graph
            .model
            .sessions
            .iter()
            .find(|s| s.attached)
            .map(|s| s.name.as_str())
            .unwrap_or("");
        let location = format!("{} / {session}", graph.model.title);
        let display = if self.nav.input.text().is_empty() {
            location
        } else {
            self.nav.input.display()
        };
        let field = on_key(
            el("div", display)
                .attr("role", "textbox")
                .attr("aria-label", "Search graph or choose a source")
                .attr("data-cambium-text-value", self.nav.input.text().to_owned())
                .attr("class", "graph-location"),
            |s: &mut State, e| s.type_query(e),
        );
        let bar: View = Box::new(
            el(
                "div",
                (
                    compass,
                    field,
                    button("☰", |s: &mut State, _| {
                        s.nav.menu = !s.nav.menu;
                        s.nav.sessions = false;
                    })
                    .attr("aria-label", "Graph menu")
                    .attr("aria-expanded", self.nav.menu.to_string()),
                ),
            )
            .attr("class", "graph-nav-row"),
        );
        let mut rows: Vec<View> = Vec::new();
        if self.nav.menu {
            let mut items: Vec<View> = vec![
                Box::new(button("Fit graph", |s: &mut State, _| {
                    if let Some(g) = &mut s.graph {
                        g.view.apply(MereViewEvent::Fit);
                    }
                    s.nav.menu = false;
                })),
                Box::new(button("Browse meres", |s: &mut State, _| {
                    s.request(Request::Read(Page::Browse))
                })),
                Box::new(button("Access", |s: &mut State, _| {
                    if let Some(g) = &s.graph {
                        s.request(Request::Read(Page::Focus(g.focus.clone())));
                    }
                })),
                Box::new(button("Open in Turnstone", |s: &mut State, _| {
                    if let Some(g) = &s.graph {
                        let focus = g.focus.clone();
                        let req = match g.selected_key() {
                            None => Request::OpenTurnstone(focus),
                            Some(k) => match k.parse() {
                                Ok(record) => Request::OpenRecord { focus, record },
                                Err(_) => {
                                    s.notice = Some("This record has no stable identity.".into());
                                    return;
                                },
                            },
                        };
                        s.nav.menu = false;
                        s.request(req);
                    }
                })),
            ];
            for (id, label) in &graph.model.layouts {
                let id = id.clone();
                items.push(Box::new(button(label.clone(), move |s: &mut State, _| {
                    if let Some(g) = &mut s.graph {
                        g.model.layout = id.clone();
                        g.relayout();
                    }
                    s.nav.menu = false;
                })));
            }
            rows.push(Box::new(
                el("div", items)
                    .attr("class", "graph-options")
                    .attr("aria-label", "Graph actions"),
            ));
        }
        if !self.nav.input.text().trim().is_empty() {
            rows.push(Box::new(button(
                if self.nav.all {
                    "Search this graph"
                } else {
                    "All accessible sources"
                },
                |s: &mut State, _| {
                    s.nav.all = !s.nav.all;
                    s.nav.results = None;
                    if s.nav.all {
                        s.query();
                    } else if let Some(g) = &s.graph {
                        s.request(Request::Search {
                            focus: g.focus.clone(),
                            query: String::new(),
                        });
                    }
                },
            )));
            let hits = self.hits(graph);
            if hits.is_empty() {
                let status = match (&self.nav.results, self.nav.all) {
                    (None, true) => "Searching…",
                    (Some(Err(e)), true) => e,
                    _ => "No matches",
                };
                rows.push(Box::new(el("p", status.to_owned()).attr("role", "status")));
            }
            for hit in hits {
                let title = if self.nav.all {
                    format!(
                        "{} · {} / {}",
                        hit.title,
                        hit.focus
                            .domain
                            .as_ref()
                            .map(ToString::to_string)
                            .unwrap_or_default(),
                        hit.session
                    )
                } else {
                    hit.title.clone()
                };
                rows.push(Box::new(button(title, move |s: &mut State, _| {
                    s.choose(hit.clone())
                })));
            }
        }
        Box::new(
            el(
                "nav",
                (bar, el("div", rows).attr("class", "graph-dropdown")),
            )
            .attr("aria-label", "Graph navigation")
            .attr("class", "graph-navigation"),
        )
    }
}
