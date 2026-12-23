use kernel::graph::{Graph, RelationTerm};
#[cfg(test)]
use kernel::workspace::ids as ws;
use uuid::Uuid;

use super::{Route, RouteStep, StepRelation};

pub const NOT_CONNECTED: &str = "No connection found among the pages here";

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum RoutePart {
    Text(String),
    Page {
        member: Uuid,
        title: String,
    },
    /// The rest of a step's relations, which the reader can open.
    More {
        step: usize,
        text: String,
    },
}

impl RoutePart {
    pub fn text(&self) -> &str {
        match self {
            Self::Text(text) | Self::More { text, .. } => text,
            Self::Page { title, .. } => title,
        }
    }
}

fn title(graph: &Graph, member: Uuid) -> String {
    graph
        .get_node_by_id(member)
        .map_or_else(String::new, |(key, _)| graph.node_display_label(key))
}

/// The relationship as a verb with the step's first page as its subject.
fn verb(kind: &RelationTerm, against: bool) -> String {
    let label = kernel::workspace::relation_label(kind.id(), against);
    let label = label.to_lowercase();
    if label.contains("relation") {
        let article = if label.starts_with(['a', 'e', 'i', 'o', 'u']) {
            "an"
        } else {
            "a"
        };
        return format!("has {article} {label}");
    }
    match label.as_str() {
        "example of" => return "is an example of".into(),
        "duplicate of" | "canonical mirror of" => return format!("is a {label}"),
        "has example" => return "has the example".into(),
        "has duplicate" | "has canonical mirror" => {
            return label.replacen("has", "has the", 1);
        },
        "same entity as" | "source for" => return format!("is the {label}"),
        _ => {},
    }
    let first = label.split(' ').next().unwrap_or_default();
    if first.ends_with('s') {
        label
    } else {
        format!("is {label}")
    }
}

fn clause(step: &RouteStep, first: bool) -> (&'static str, String) {
    match step.relations.first() {
        Some(StepRelation { kind, against, .. }) if kind.is_traversal() => match (first, against) {
            (true, false) => ("You left ", " for ".into()),
            (true, true) => ("You reached ", " from ".into()),
            (false, false) => ("", ", which you left for ".into()),
            (false, true) => ("", ", which you reached from ".into()),
        },
        Some(relation) => {
            let verb = verb(&relation.kind, relation.against);
            let which = if first { " " } else { ", which " };
            ("", format!("{which}{verb} "))
        },
        None => ("", " ".into()),
    }
}

pub fn route_sentence(graph: &Graph, route: &Route) -> Vec<RoutePart> {
    let page = |member| RoutePart::Page {
        member,
        title: title(graph, member),
    };
    let mut parts = Vec::new();
    for (index, step) in route.steps.iter().enumerate() {
        let (opening, joining) = clause(step, index == 0);
        if index == 0 {
            if !opening.is_empty() {
                parts.push(RoutePart::Text(opening.into()));
            }
            parts.push(page(step.from));
        }
        parts.push(RoutePart::Text(joining));
        parts.push(page(step.to));
        let more = step.relations.len().saturating_sub(1);
        if more > 0 {
            parts.push(RoutePart::More {
                step: index,
                text: format!(" (and {more} more)"),
            });
        }
    }
    if !parts.is_empty() {
        parts.push(RoutePart::Text(".".into()));
    }
    parts
}

pub fn route_text(parts: &[RoutePart]) -> String {
    parts.iter().map(RoutePart::text).collect()
}

/// A name for each route, told apart by the pages it goes through.
pub fn route_names(graph: &Graph, routes: &[Route]) -> Vec<String> {
    let between: Vec<Vec<Uuid>> = routes
        .iter()
        .map(|route| {
            let inner = route.steps.len().saturating_sub(1);
            route.steps.iter().take(inner).map(|step| step.to).collect()
        })
        .collect();
    between
        .iter()
        .enumerate()
        .map(|(index, pages)| {
            let Some(first) = pages.first() else {
                return "Directly".to_string();
            };
            let rivals: Vec<&Vec<Uuid>> = between
                .iter()
                .enumerate()
                .filter(|(other, rival)| *other != index && rival.first() == Some(first))
                .map(|(_, rival)| rival)
                .collect();
            let by = pages
                .iter()
                .enumerate()
                .find(|(at, page)| rivals.iter().all(|rival| rival.get(*at) != Some(*page)))
                .map_or(*first, |(_, page)| *page);
            format!("By way of {}", title(graph, by))
        })
        .collect()
}

#[cfg(test)]
pub(super) fn every_verb() -> Vec<(String, String)> {
    kernel::workspace::terms()
        .iter()
        .filter(|(id, entry)| entry.family_id.is_some() && *id != ws::REL_TRAVERSAL)
        .map(|(_, entry)| {
            let kind = RelationTerm::predicate(&entry.iri);
            (verb(&kind, false), verb(&kind, true))
        })
        .collect()
}
