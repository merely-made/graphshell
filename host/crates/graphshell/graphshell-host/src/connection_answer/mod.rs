//! "How is this connected to…": the question, the answer it holds, and the
//! card every host draws it with.

use incipit::navigation::routes::{
    NOT_CONNECTED, RouteEnd, RoutePart, RouteQuery, Routes, find_routes, route_names,
    route_sentence,
};
use kernel::graph::Graph;
use uuid::Uuid;

mod question;
mod view;

pub use question::{Connection, ConnectionPanel, ConnectionPicker};
pub use view::{ConnectionCommand, connection_card, connection_panel};

#[derive(Clone, Debug, PartialEq)]
pub struct ConnectionAnswer<G> {
    found: Routes<G>,
    titles: [String; 2],
    chosen: usize,
    opened: Option<usize>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct RouteCard {
    pub name: String,
    pub links: String,
    pub sentence: Vec<RoutePart>,
    /// The step whose relations are listed, with each one's label.
    pub opened: Option<(usize, Vec<String>)>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct ConnectionCard {
    pub ends: [(Uuid, String); 2],
    pub routes: Vec<RouteCard>,
    pub chosen: usize,
    pub status: Option<String>,
    pub visits: bool,
    /// Pages of the chosen route the Map leaves out, by title.
    pub off_map: Vec<String>,
}

fn title(graph: &Graph, member: Uuid) -> Option<String> {
    let (key, _) = graph.get_node_by_id(member)?;
    Some(graph.node_display_label(key))
}

impl<G: Copy> ConnectionAnswer<G> {
    pub fn ask(graph: &Graph, query: RouteQuery<G>) -> Self {
        let mut answer = Self {
            found: find_routes(graph, &query),
            titles: Default::default(),
            chosen: 0,
            opened: None,
        };
        answer.read_titles(graph);
        answer
    }

    pub fn query(&self) -> &RouteQuery<G> {
        &self.found.query
    }

    pub fn chosen(&self) -> usize {
        self.chosen
    }

    pub fn routes(&self) -> &Routes<G> {
        &self.found
    }

    fn read_titles(&mut self, graph: &Graph) {
        let ends = [self.found.query.from, self.found.query.to];
        for (held, member) in self.titles.iter_mut().zip(ends) {
            if let Some(now) = title(graph, member) {
                *held = now;
            }
        }
    }

    fn ask_again(&mut self, graph: &Graph, query: RouteQuery<G>) {
        let mut held = self.members();
        if query.from != self.found.query.from {
            held.reverse();
        }
        self.found = find_routes(graph, &query);
        self.read_titles(graph);
        self.chosen = self
            .found
            .routes
            .iter()
            .position(|route| route.members().eq(held.iter().copied()))
            .unwrap_or(0);
        self.opened = None;
    }

    /// Answers again when the graph has moved. The chosen route stays chosen
    /// while it still exists.
    pub fn refresh(&mut self, graph: &Graph) -> bool {
        if self.found.is_current(graph) {
            return false;
        }
        self.ask_again(graph, self.found.query);
        true
    }

    pub fn swap(&mut self, graph: &Graph) {
        let mut query = self.found.query;
        std::mem::swap(&mut query.from, &mut query.to);
        self.titles.swap(0, 1);
        self.ask_again(graph, query);
    }

    pub fn set_visits(&mut self, graph: &Graph, visits: bool) {
        let mut query = self.found.query;
        query.visits = visits;
        self.ask_again(graph, query);
    }

    pub fn choose(&mut self, route: usize) {
        if route < self.found.routes.len() && route != self.chosen {
            self.chosen = route;
            self.opened = None;
        }
    }

    pub fn open_step(&mut self, step: usize) {
        self.opened = (self.opened != Some(step)).then_some(step);
    }

    /// The chosen route's pages in reading order, for the Map to light.
    pub fn members(&self) -> Vec<Uuid> {
        self.found
            .routes
            .get(self.chosen)
            .map(|route| route.members().collect())
            .unwrap_or_default()
    }

    fn status(&self) -> Option<String> {
        let query = &self.found.query;
        let some = !self.found.routes.is_empty();
        Some(match self.found.end {
            RouteEnd::Complete => return None,
            RouteEnd::NotConnected if query.visits => format!("{NOT_CONNECTED}."),
            RouteEnd::NotConnected => format!("{NOT_CONNECTED} with visits left out."),
            RouteEnd::SearchLimit if some => {
                "The search stopped at its limit, so there may be other routes.".into()
            },
            RouteEnd::SearchLimit => {
                "The search stopped at its limit before it found a connection.".into()
            },
            RouteEnd::MissingPage(member) => {
                let gone = &self.titles[usize::from(member != query.from)];
                if gone.is_empty() {
                    "One of these pages is no longer here.".into()
                } else {
                    format!("{gone} is no longer here.")
                }
            },
            RouteEnd::SamePage => "Both ends are the same page.".into(),
        })
    }

    pub fn card(&self, graph: &Graph, off_map: &[Uuid]) -> ConnectionCard {
        let query = &self.found.query;
        let [from, to] = self.titles.clone();
        let names = route_names(graph, &self.found.routes);
        let routes = self
            .found
            .routes
            .iter()
            .zip(names)
            .enumerate()
            .map(|(index, (route, name))| RouteCard {
                name,
                links: match route.steps.len() {
                    1 => "1 link".into(),
                    count => format!("{count} links"),
                },
                sentence: route_sentence(graph, route),
                opened: self
                    .opened
                    .filter(|_| index == self.chosen)
                    .and_then(|step| {
                        let relations = &route.steps.get(step)?.relations;
                        let labels = relations.iter().map(|held| held.label.clone());
                        Some((step, labels.collect()))
                    }),
            })
            .collect();
        ConnectionCard {
            ends: [(query.from, from), (query.to, to)],
            routes,
            chosen: self.chosen,
            status: self.status(),
            visits: query.visits,
            off_map: off_map
                .iter()
                .filter_map(|member| title(graph, *member))
                .collect(),
        }
    }
}

#[cfg(test)]
mod tests;
