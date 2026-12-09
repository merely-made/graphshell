// Copyright 2026 Mark Alan Boykin
// SPDX-License-Identifier: MPL-2.0

use super::{Logic, State, View};
use cambium::el;
use mere_overmap::owner_window::{Focus, SavedGraph, SavedNode, graph_records};
use mere_overmap::route_session::MereRouteSession;
use mere_view::{
    DEFAULT_LAYOUT, GraphModel, GraphSource, MereView, MereViewModel, MereViewRequest,
    MereViewState, NodeEntry, NodeState, Provenance, RelationEntry, SessionEntry, SessionStep,
    StatusNote, ViewStatus,
};
use pandect::SessionId;

const GRAPH_LEAF: u64 = 1;

/// One reading of a mere's session, from the owner route's hydrated graph or
/// from an invited reservoir's saved graph.
pub(super) struct Reading {
    sessions: Vec<(SessionId, String)>,
    selected: Option<SessionId>,
    records: Vec<SavedNode>,
    graph: GraphModel,
    source: Option<GraphSource>,
    /// The arrangements offered and the one to open on.
    layouts: Option<(Vec<(String, String)>, String)>,
}

impl Reading {
    /// An invited reservoir's reading, which carries no graph.
    pub fn saved(saved: SavedGraph) -> Self {
        let graph = GraphModel {
            nodes: saved
                .nodes
                .iter()
                .map(|node| NodeEntry {
                    key: node.key.clone(),
                    label: node.title.clone(),
                    state: NodeState::Available,
                })
                .collect(),
            relations: saved
                .relations
                .into_iter()
                .enumerate()
                .map(|(i, (from, to, kind))| RelationEntry {
                    key: format!("{from}>{to}:{kind}:{i}"),
                    from,
                    to,
                    provenance: Provenance::Other(kind),
                })
                .collect(),
        };
        Self {
            sessions: saved.sessions,
            selected: saved.selected,
            records: saved.nodes,
            graph,
            source: None,
            layouts: None,
        }
    }

    /// The owner route's reading of `attached`, once its graph has arrived.
    pub fn route(session: &MereRouteSession, attached: Option<SessionId>) -> Option<Self> {
        let source = session.source()?.clone();
        let model = session.model();
        Some(Self {
            sessions: model
                .sessions
                .iter()
                .filter(|s| !s.trashed)
                .map(|s| (s.id, s.name.clone()))
                .collect(),
            selected: attached,
            records: graph_records(&source.graph),
            graph: source.graph_model(),
            layouts: Some((model.layouts.clone(), session.default_layout().into())),
            source: Some(source),
        })
    }
}

pub(super) struct Browser {
    pub(super) focus: Focus,
    pub(super) model: MereViewModel,
    pub(super) view: MereViewState,
    pub(super) records: Vec<SavedNode>,
    pub(super) selected_record: Option<String>,
    size: (u32, u32),
    overview: MereViewModel,
    overview_view: MereViewState,
}

impl Browser {
    pub fn receive(current: &mut Option<Self>, focus: Focus, reading: Result<Reading, String>) {
        let mut model = MereViewModel {
            title: focus
                .domain
                .as_ref()
                .map(ToString::to_string)
                .unwrap_or_default(),
            mere_id: focus.mere_id.map(|id| id.0),
            layout: DEFAULT_LAYOUT.into(),
            layouts: [
                ("spectral.default", "Spectral"),
                ("grid.default", "Grid"),
                ("phyllotaxis.default", "Spiral"),
            ]
            .map(|(id, name)| (id.into(), name.into()))
            .into(),
            ..Default::default()
        };
        let mut records = Vec::new();
        let selected = match reading {
            Ok(saved) => {
                if let Some((layouts, layout)) = saved.layouts {
                    model.layouts = layouts;
                    model.layout = layout;
                }
                model.sessions = saved
                    .sessions
                    .into_iter()
                    .map(|(id, name)| SessionEntry {
                        id,
                        name,
                        detail: None,
                        attached: saved.selected == Some(id),
                        trashed: false,
                        steps: if saved.selected == Some(id) {
                            vec![]
                        } else {
                            vec![SessionStep::Switch]
                        },
                    })
                    .collect();
                records = saved.records;
                model.graph = saved.graph;
                model.source = saved.source;
                if records.is_empty() {
                    model.status = ViewStatus::Empty(StatusNote {
                        message: if saved.selected.is_some() {
                            "This session has no saved records."
                        } else {
                            "This mere has no saved sessions."
                        }
                        .into(),
                        action: None,
                    });
                }
                saved.selected
            },
            Err(message) => {
                model.status = ViewStatus::Unavailable(StatusNote {
                    message,
                    action: None,
                });
                None
            },
        };
        let old = current.take();
        let size = old.as_ref().map_or((450, 260), |b| b.size);
        let (mut view, selected_record, mut overview_view) = old
            .filter(|b| {
                b.focus.mere_id == focus.mere_id
                    && b.focus.domain == focus.domain
                    && b.model.sessions.iter().find(|s| s.attached).map(|s| s.id) == selected
            })
            .map(|b| {
                if model.layouts.iter().any(|(id, _)| *id == b.model.layout) {
                    model.layout = b.model.layout;
                }
                (b.view, b.selected_record, b.overview_view)
            })
            .unwrap_or_default();
        let selected_record = selected_record.filter(|key| records.iter().any(|n| n.key == *key));
        if !records
            .iter()
            .any(|n| Some(&n.key) == view.focused.as_ref())
        {
            view.focused = None;
        }
        view.canvas_only = true;
        view.lay_out(&model, size.0, size.1);
        let overview = MereViewModel {
            title: format!("Sessions in {}", model.title),
            mere_id: model.mere_id,
            layout: model.layout.clone(),
            graph: GraphModel {
                nodes: model
                    .sessions
                    .iter()
                    .map(|session| NodeEntry {
                        key: session.id.as_uuid().to_string(),
                        label: session.name.clone(),
                        state: if session.attached {
                            NodeState::Open
                        } else {
                            NodeState::Available
                        },
                    })
                    .collect(),
                relations: Vec::new(),
            },
            ..Default::default()
        };
        overview_view.canvas_only = true;
        overview_view.lay_out(&overview, size.0, size.1);
        *current = Some(Self {
            overview,
            overview_view,
            focus,
            model,
            view,
            records,
            selected_record,
            size,
        });
    }

    pub(super) fn relayout(&mut self) {
        self.view.lay_out(&self.model, self.size.0, self.size.1);
        self.overview.layout = self.model.layout.clone();
        self.overview_view
            .lay_out(&self.overview, self.size.0, self.size.1);
    }

    pub(super) fn shared(&self) -> MereView<'_> {
        MereView {
            model: &self.model,
            state: &self.view,
            leaf_key: GRAPH_LEAF,
            width: self.size.0,
            height: self.size.1,
        }
    }

    fn display(&self, sessions: bool) -> MereView<'_> {
        if sessions {
            MereView {
                model: &self.overview,
                state: &self.overview_view,
                ..self.shared()
            }
        } else {
            self.shared()
        }
    }
    pub(super) fn selected_key(&self) -> Option<&String> {
        self.selected_record.as_ref().or(self.view.focused.as_ref())
    }

    pub fn render(&self, state: &State) -> View {
        let mut children: Vec<View> = vec![mere_view::mere_view(
            self.display(state.nav.sessions),
            |s: &mut State, event| {
                if let Some(b) = &mut s.graph {
                    if s.nav.sessions {
                        b.overview_view
                            .apply_and_lay_out(event, &b.overview, b.size.0, b.size.1);
                    } else {
                        b.view
                            .apply_and_lay_out(event, &b.model, b.size.0, b.size.1);
                    }
                }
            },
            |s: &mut State, request| {
                let Some(b) = &mut s.graph else { return };
                match request {
                    MereViewRequest::Session(id, SessionStep::Switch) => {
                        let mut focus = b.focus.clone();
                        focus.graph = Some(id);
                        s.open_session(focus);
                    },
                    MereViewRequest::Layout(layout) => {
                        b.model.layout = layout;
                        b.view.lay_out(&b.model, b.size.0, b.size.1);
                    },
                    MereViewRequest::Activate(key) if s.nav.sessions => {
                        if let Some(session) = b
                            .model
                            .sessions
                            .iter()
                            .find(|v| v.id.as_uuid().to_string() == key)
                        {
                            let mut focus = b.focus.clone();
                            focus.graph = Some(session.id);
                            s.open_session(focus);
                        }
                    },
                    MereViewRequest::Activate(key) => s.open_hit(key),
                    _ => {},
                }
            },
        )];
        if !state.nav.sessions
            && let Some(node) = self
                .records
                .iter()
                .find(|n| Some(&n.key) == self.selected_key())
        {
            let mut details: Vec<View> = vec![Box::new(el(
                "header",
                (
                    el("h3", node.title.clone()),
                    cambium::button("×", |s: &mut State, _| {
                        if let Some(g) = &mut s.graph {
                            g.selected_record = None;
                            g.view.focused = None;
                        }
                    })
                    .attr("aria-label", "Close record details"),
                ),
            ))];
            for (label, value) in &node.fields {
                details.push(Box::new(
                    el(
                        "div",
                        (
                            el("strong", format!("{label}: ")),
                            el("span", value.clone()),
                        ),
                    )
                    .attr("role", "group")
                    .attr("aria-label", format!("{label}: {value}")),
                ));
            }
            children.push(Box::new(
                el("section", details)
                    .attr("role", "region")
                    .attr("aria-label", format!("Saved record: {}", node.title))
                    .attr("class", "saved-record"),
            ));
        }
        Box::new(el(
            "div",
            (
                state.navigation_bar(self),
                el("div", children).attr("class", "graph-stage"),
            ),
        ))
    }
}

pub(super) fn sync(ctx: &mut cambium_genet_winit_host::AppCtx<'_, State, Logic, View>) {
    let size = (
        (ctx.logical_size.0 as u32).saturating_sub(44).max(1),
        (ctx.logical_size.1 as u32).saturating_sub(100).max(64),
    );
    if ctx
        .runner
        .state()
        .graph
        .as_ref()
        .is_some_and(|b| b.size != size)
    {
        ctx.runner.update(|s| {
            if let Some(b) = &mut s.graph {
                b.size = size;
                b.relayout();
            }
        });
    }
    if let Some(b) = &ctx.runner.state().graph {
        ctx.leaves.insert(
            GRAPH_LEAF,
            Box::new(b.display(ctx.runner.state().nav.sessions).paint_leaf(|_| {
                sprigging::ColorF {
                    r: 0.12,
                    g: 0.38,
                    b: 0.29,
                    a: 1.0,
                }
            })),
        );
    } else {
        ctx.leaves.remove(&GRAPH_LEAF);
    }
}
