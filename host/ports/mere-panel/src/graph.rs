// Copyright 2026 Mark Alan Boykin
// SPDX-License-Identifier: MPL-2.0

use super::{Logic, State, View};
use cambium::{button, el};
use mere_overmap::owner_window::{Focus, Page, Request, SavedGraph, SavedNode};
use mere_view::{
    DEFAULT_LAYOUT, GraphModel, MereView, MereViewModel, MereViewRequest, MereViewState, NodeEntry,
    NodeState, Provenance, RelationEntry, SessionEntry, SessionStep, StatusNote, ViewStatus,
};

const GRAPH_LEAF: u64 = 1;

pub(super) struct Browser {
    focus: Focus,
    model: MereViewModel,
    view: MereViewState,
    records: Vec<SavedNode>,
    selected_record: Option<String>,
    size: (u32, u32),
}

impl Browser {
    pub fn receive(current: &mut Option<Self>, focus: Focus, reading: Result<SavedGraph, String>) {
        let mut model = MereViewModel {
            title: focus
                .domain
                .as_ref()
                .map(ToString::to_string)
                .unwrap_or_default(),
            mere_id: focus.mere_id.map(|id| id.0),
            layout: DEFAULT_LAYOUT.into(),
            ..Default::default()
        };
        let mut records = Vec::new();
        let selected = match reading {
            Ok(saved) => {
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
                records = saved.nodes;
                model.graph = GraphModel {
                    nodes: records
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
        let (mut view, selected_record) = old
            .filter(|b| {
                b.focus.mere_id == focus.mere_id
                    && b.focus.domain == focus.domain
                    && b.model.sessions.iter().find(|s| s.attached).map(|s| s.id) == selected
            })
            .map(|b| (b.view, b.selected_record))
            .unwrap_or_default();
        let selected_record = selected_record.filter(|key| records.iter().any(|n| n.key == *key));
        if !records
            .iter()
            .any(|n| Some(&n.key) == view.focused.as_ref())
        {
            view.focused = None;
        }
        view.lay_out(&model, size.0, size.1);
        *current = Some(Self {
            focus,
            model,
            view,
            records,
            selected_record,
            size,
        });
    }

    fn shared(&self) -> MereView<'_> {
        MereView {
            model: &self.model,
            state: &self.view,
            leaf_key: GRAPH_LEAF,
            width: self.size.0,
            height: self.size.1,
        }
    }

    pub fn render(&self) -> View {
        let access = self.focus.clone();
        let launch = self.focus.clone();
        let mut children: Vec<View> = vec![
            Box::new(el(
                "nav",
                (
                    button("Browse meres", |s: &mut State, _| {
                        s.request(Request::Read(Page::Browse))
                    }),
                    button("Access", move |s: &mut State, _| {
                        s.request(Request::Read(Page::Focus(access.clone())))
                    }),
                    button("Open in Turnstone", move |s: &mut State, _| {
                        s.request(Request::OpenTurnstone(launch.clone()))
                    }),
                ),
            )),
            mere_view::mere_view(
                self.shared(),
                |s: &mut State, event| {
                    if let Some(b) = &mut s.graph {
                        b.view
                            .apply_and_lay_out(event, &b.model, b.size.0, b.size.1);
                    }
                },
                |s: &mut State, request| {
                    let Some(b) = &mut s.graph else { return };
                    match request {
                        MereViewRequest::Session(id, SessionStep::Switch) => {
                            let mut focus = b.focus.clone();
                            focus.graph = Some(id);
                            s.request(Request::Read(Page::Graph(focus)));
                        },
                        MereViewRequest::Activate(key) => b.selected_record = Some(key),
                        _ => {},
                    }
                },
            ),
        ];
        if let Some(node) = self
            .records
            .iter()
            .find(|n| Some(&n.key) == self.view.focused.as_ref().or(self.selected_record.as_ref()))
        {
            let mut details: Vec<View> = vec![Box::new(el("h3", node.title.clone()))];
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
        Box::new(el("div", children))
    }
}

pub(super) fn sync(ctx: &mut cambium_genet_winit_host::AppCtx<'_, State, Logic, View>) {
    let size = (
        (ctx.logical_size.0 as u32).saturating_sub(44).max(1),
        (ctx.logical_size.1 as u32).saturating_sub(190).max(180),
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
                b.view.lay_out(&b.model, size.0, size.1);
            }
        });
    }
    if let Some(b) = &ctx.runner.state().graph {
        ctx.leaves.insert(
            GRAPH_LEAF,
            Box::new(b.shared().paint_leaf(|_| sprigging::ColorF {
                r: 0.12,
                g: 0.38,
                b: 0.29,
                a: 1.0,
            })),
        );
    } else {
        ctx.leaves.remove(&GRAPH_LEAF);
    }
}
