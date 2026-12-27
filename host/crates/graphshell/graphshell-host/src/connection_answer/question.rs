use incipit::navigation::routes::{RouteQuery, route_text};
use kernel::graph::Graph;
use uuid::Uuid;

use super::{ConnectionAnswer, ConnectionCard, ConnectionCommand, RouteCard, title};

pub(super) const PICKER_PAGE_SIZE: usize = 8;

/// What a host holds from the question until **Done**.
#[derive(Clone, Debug, PartialEq)]
pub enum Connection<G> {
    /// The first page is known and the second is being picked.
    Choosing {
        graph: G,
        from: Uuid,
        start: usize,
    },
    Answered(ConnectionAnswer<G>),
}

#[derive(Clone, Debug, PartialEq)]
pub struct ConnectionPicker {
    pub from: String,
    /// The pages on this page of the list, by title.
    pub pages: Vec<(Uuid, String)>,
    pub start: usize,
    pub total: usize,
}

#[derive(Clone, Debug, PartialEq)]
pub enum ConnectionPanel {
    Choosing(ConnectionPicker),
    Answered(ConnectionCard),
}

impl ConnectionPanel {
    /// What a host's scenarios read of the panel.
    pub fn fields(self) -> Vec<(&'static str, String)> {
        let card = match self {
            Self::Choosing(picker) => {
                return vec![
                    ("connection-state", "choosing".into()),
                    ("connection-from", picker.from),
                ];
            },
            Self::Answered(card) => card,
        };
        let names: Vec<_> = card.routes.iter().map(|route| &*route.name).collect();
        let chosen = card.routes.get(card.chosen);
        let named = |text: fn(&RouteCard) -> String| chosen.map(text).unwrap_or_default();
        let [(_, from), (_, to)] = card.ends;
        vec![
            ("connection-state", "answered".into()),
            ("connection-from", from),
            ("connection-to", to),
            ("connection-routes", names.join(" | ")),
            ("connection-chosen", named(|route| route.name.clone())),
            (
                "connection-sentence",
                named(|route| route_text(&route.sentence)),
            ),
            ("connection-status", card.status.unwrap_or_default()),
        ]
    }
}

impl<G: Copy> Connection<G> {
    pub fn choose(graph: G, from: Uuid) -> Self {
        Self::Choosing {
            graph,
            from,
            start: 0,
        }
    }

    pub fn ask(held: &Graph, graph: G, from: Uuid, to: Uuid) -> Self {
        Self::Answered(ConnectionAnswer::ask(
            held,
            RouteQuery::new(graph, from, to),
        ))
    }

    pub fn graph(&self) -> G {
        match self {
            Self::Choosing { graph, .. } => *graph,
            Self::Answered(answer) => answer.query().graph,
        }
    }

    /// The pages the Map should light.
    pub fn members(&self) -> Vec<Uuid> {
        match self {
            Self::Choosing { .. } => Vec::new(),
            Self::Answered(answer) => answer.members(),
        }
    }

    pub fn refresh(&mut self, held: &Graph) -> bool {
        match self {
            Self::Choosing { .. } => false,
            Self::Answered(answer) => answer.refresh(held),
        }
    }

    /// `Peek`, `Fit` and `Done` are the host's to carry out.
    pub fn command(&mut self, held: &Graph, command: ConnectionCommand) {
        match (self, command) {
            (this @ Self::Choosing { .. }, ConnectionCommand::Ask(to)) => {
                if let Self::Choosing { graph, from, .. } = *this {
                    *this = Self::ask(held, graph, from, to);
                }
            },
            (Self::Choosing { start, .. }, ConnectionCommand::Pages(at)) => *start = at,
            (Self::Answered(answer), command) => match command {
                ConnectionCommand::Choose(route) => answer.choose(route),
                ConnectionCommand::OpenStep(step) => answer.open_step(step),
                ConnectionCommand::Swap => answer.swap(held),
                ConnectionCommand::Visits(on) => answer.set_visits(held, on),
                _ => {},
            },
            _ => {},
        }
    }

    pub fn panel(&self, held: &Graph, off_map: &[Uuid]) -> ConnectionPanel {
        let (from, start) = match self {
            Self::Choosing { from, start, .. } => (*from, *start),
            Self::Answered(answer) => return ConnectionPanel::Answered(answer.card(held, off_map)),
        };
        let mut pages: Vec<_> = held
            .nodes()
            .filter(|(_, node)| node.id != from)
            .map(|(key, node)| (node.id, held.node_display_label(key)))
            .collect();
        pages.sort_by(|a, b| (&a.1, a.0).cmp(&(&b.1, b.0)));
        let total = pages.len();
        let window = cambium::PagedWindow::new(start, PICKER_PAGE_SIZE, total);
        ConnectionPanel::Choosing(ConnectionPicker {
            from: title(held, from).unwrap_or_else(|| "This page".into()),
            pages: pages[window.start..window.end].to_vec(),
            start: window.start,
            total,
        })
    }
}
