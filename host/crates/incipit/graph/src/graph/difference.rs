use std::collections::{BTreeMap, BTreeSet, HashMap};

use petgraph::visit::{EdgeRef, IntoEdgeReferences};
use serde_json::Value;
use uuid::Uuid;

use super::capture::{CapturedDelta, persisted_coupling_from_coupling, persisted_field_from_field};
use super::node_facets::{PRESENTATION_TAGS, VISIT_HISTORY, VisitHistoryFacet};
use super::revert::{
    self, NodeState, Part, Revert, Touched, part_edits, part_value, revert_touched,
};
use super::{Graph, NodeTrail, merge_trails, replay_captured_deltas_onto};
use crate::persistence::{PersistedResourceRecord, PersistedSurfaceEdge};
use crate::types::NodeTagPresentationState;

mod pairs;
#[cfg(test)]
mod tests;

const VISITS_PER_EDIT: usize = 4096;

#[derive(Clone, Debug, PartialEq)]
pub struct Ask {
    pub part: Part,
    pub shared: Option<Value>,
    pub ours: Option<Value>,
    pub theirs: Option<Value>,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Combined {
    pub edits: Vec<CapturedDelta>,
    pub asks: Vec<Ask>,
}

pub fn difference(held: &Graph, wanted: &Graph) -> Revert {
    let mut out = without_history(revert_touched(
        &touched_between(held, wanted),
        wanted,
        held,
        held,
    ));
    let mut reached = held.clone();
    apply(&mut reached, &out.edits);
    let now = reached.nav.trails();
    let trails = live_trails(wanted)
        .into_iter()
        .filter(|(id, trail)| match now.get(id) {
            Some(held) => held != trail,
            None => !trail.is_empty(),
        })
        .map(|(_, trail)| trail);
    out.edits.extend(trail_edits(trails));
    out
}

pub fn combine(shared: &Graph, ours: &Graph, theirs: &Graph) -> Combined {
    let back = brought_back(shared, ours, theirs);
    let mut edits = without_history(revert_touched(&back, shared, ours, ours)).edits;
    let mut live = ours.clone();
    apply(&mut live, &edits);

    let mut taken = without_history(revert_touched(
        &touched_between(shared, theirs),
        theirs,
        shared,
        &live,
    ));
    keep_ties_of_what_stays(&mut taken, theirs);
    apply(&mut live, &taken.edits);
    edits.extend(taken.edits);

    let mut asks = Vec::new();
    let mut open: Vec<(Part, bool)> = taken.kept.into_iter().map(|part| (part, true)).collect();
    while let Some((part, whole)) = open.pop() {
        let (was, mine, other) = (
            part_value(shared, &part),
            part_value(&live, &part),
            part_value(theirs, &part),
        );
        if mine == other {
            continue;
        }
        let made = match &part {
            Part::Node(id) if whole => {
                let mut both = Revert::default();
                if let (Some(state), Some(now)) = (
                    revert::node_state(theirs, *id),
                    revert::node_state(&live, *id),
                ) {
                    both.node_parts(*id, &state, &NodeState::default(), &now, false);
                }
                let both = without_history(both);
                open.extend(both.kept.into_iter().map(|part| (part, false)));
                Some(both.edits)
            },
            Part::Resource(id) if whole => {
                let mut both = Revert::default();
                if let (Some(record), Some(now)) =
                    (theirs.resource_record(*id), live.resource_record(*id))
                {
                    let blank = PersistedResourceRecord {
                        canonical_iri: now.canonical_iri.clone(),
                        facets: Vec::new(),
                    };
                    both.resource_parts(*id, &record, &blank, &now);
                }
                open.extend(both.kept.into_iter().map(|part| (part, false)));
                Some(both.edits)
            },
            Part::Edges(from, to) => {
                let of = |graph| revert::edges_between(graph, *from, *to);
                pairs::merge(&of(shared), &of(&live), &of(theirs)).map(|edges| {
                    vec![CapturedDelta::ReplaySetEdgesByIds {
                        from_id: from.to_string(),
                        to_id: to.to_string(),
                        edges,
                    }]
                })
            },
            Part::ResourceEdges(from, to) => {
                let of = |graph: &Graph| -> Vec<PersistedSurfaceEdge> {
                    graph
                        .persisted_resource_edges_between(*from, *to)
                        .into_iter()
                        .map(Into::into)
                        .collect()
                };
                pairs::merge(&of(shared), &of(&live), &of(theirs)).map(|edges| {
                    vec![CapturedDelta::ReplaySetResourceEdgesByIds {
                        from_resource_id: from.to_string(),
                        to_resource_id: to.to_string(),
                        edges: edges.into_iter().map(|edge| edge.edge).collect(),
                    }]
                })
            },
            Part::Facet(_, facet) if facet == VISIT_HISTORY => {
                later_visit(mine.as_ref(), other.as_ref())
                    .and_then(|value| part_edits(&live, &part, Some(&value)).ok())
            },
            Part::Facet(id, facet) if facet == PRESENTATION_TAGS => {
                tag_order(&live, *id, was.as_ref(), mine.as_ref(), other.as_ref())
                    .and_then(|value| part_edits(&live, &part, Some(&value)).ok())
            },
            Part::ImportRecords => {
                let records = rows(was.as_ref(), mine.as_ref(), other.as_ref());
                part_edits(&live, &part, Some(&records)).ok()
            },
            _ => None,
        };
        match made {
            Some(made) => {
                apply(&mut live, &made);
                edits.extend(made);
            },
            None => asks.push(Ask {
                part,
                shared: was,
                ours: mine,
                theirs: other,
            }),
        }
    }
    asks.sort_by(|a, b| a.part.cmp(&b.part));

    let (was, mine, other) = (shared.nav.trails(), ours.nav.trails(), theirs.nav.trails());
    let reached = live.nav.trails();
    let mut moved = Vec::new();
    let mut trails = Vec::new();
    for (_, node) in live.nodes() {
        let id = node.id.to_string();
        let blank = NodeTrail {
            node_id: id.clone(),
            ..Default::default()
        };
        let of = |trails: &BTreeMap<String, NodeTrail>| {
            trails.get(&id).cloned().unwrap_or_else(|| blank.clone())
        };
        let mine = if ours.get_node_by_id(node.id).is_some() {
            of(&mine)
        } else {
            of(&was)
        };
        let other = if theirs.get_node_by_id(node.id).is_some() {
            of(&other)
        } else {
            of(&was)
        };
        let merged = merge_trails(&of(&was), &mine, &other);
        if merged == of(&reached) {
            continue;
        }
        if let Some(at) = merged.current
            && merged != mine
            && merged != other
        {
            moved.push((node.id, merged.visits[at as usize].url.clone()));
        }
        trails.push(merged);
    }
    for (id, url) in moved {
        let asked = asks.len();
        asks.retain(|ask| ask.part != Part::Url(id));
        if asks.len() < asked {
            edits.push(CapturedDelta::ReplaySetNodeUrlById {
                node_id: id.to_string(),
                new_url: url,
            });
        }
    }
    edits.extend(trail_edits(trails));
    Combined { edits, asks }
}

pub fn touched_between(a: &Graph, b: &Graph) -> Touched {
    let mut touched = Touched::default();
    for (_, node) in a.nodes().chain(b.nodes()) {
        if !touched.nodes.contains(&node.id) && node_differs(a, b, node.id) {
            touched.nodes.insert(node.id);
        }
    }
    touched.edges = differing_pairs(surface_pairs(a), surface_pairs(b));

    let resource_ids: BTreeSet<Uuid> = [a, b]
        .into_iter()
        .flat_map(|graph| graph.resources.inner().node_weights().map(|node| node.id()))
        .collect();
    touched.resources = resource_ids
        .into_iter()
        .filter(|id| a.resource_record(*id) != b.resource_record(*id))
        .collect();
    touched.resource_edges = differing_pairs(resource_pairs(a), resource_pairs(b));

    touched.shown_surfaces = a
        .shown_resources
        .keys()
        .chain(b.shown_resources.keys())
        .filter(|id| a.shown_resources.get(*id) != b.shown_resources.get(*id))
        .copied()
        .collect();
    touched.import_records = a.import_records() != b.import_records();
    touched.fields = a
        .fields
        .keys()
        .chain(b.fields.keys())
        .filter(|id| {
            let of = |graph: &Graph| {
                graph
                    .fields
                    .get(*id)
                    .map(|field| persisted_field_from_field(field))
            };
            of(a) != of(b)
        })
        .copied()
        .collect();
    touched.couplings = a
        .couplings
        .keys()
        .chain(b.couplings.keys())
        .filter(|id| {
            let of = |graph: &Graph| {
                graph
                    .couplings
                    .get(*id)
                    .map(|coupling| persisted_coupling_from_coupling(coupling))
            };
            of(a) != of(b)
        })
        .copied()
        .collect();
    touched
}

fn node_differs(a: &Graph, b: &Graph, id: Uuid) -> bool {
    let (Some((_, x)), Some((_, y))) = (a.get_node_by_id(id), b.get_node_by_id(id)) else {
        return true;
    };
    let same = std::ptr::eq(x, y)
        || (x.title == y.title
            && x.primary_address().as_url_str() == y.primary_address().as_url_str()
            && x.tags == y.tags
            && x.body == y.body
            && x.content == y.content
            && x.media_type == y.media_type
            && x.nested == y.nested);
    let facets = |graph: &Graph| -> BTreeMap<String, Value> {
        graph
            .facets()
            .facets_of(&id)
            .map(|facets| {
                facets
                    .iter()
                    .map(|(facet, value)| (facet.as_str().to_string(), value.clone()))
                    .collect()
            })
            .unwrap_or_default()
    };
    !same || facets(a) != facets(b)
}

type Pairs<'a, E> = HashMap<(Uuid, Uuid), Vec<&'a E>>;

fn surface_pairs(graph: &Graph) -> Pairs<'_, super::SurfaceEdge> {
    let inner = graph.inner.inner();
    let mut pairs = Pairs::new();
    for edge in inner.edge_references() {
        pairs
            .entry((inner[edge.source()].id, inner[edge.target()].id))
            .or_default()
            .push(&**edge.weight());
    }
    pairs
}

fn resource_pairs(graph: &Graph) -> Pairs<'_, super::EdgePayload> {
    let inner = graph.resources.inner();
    let mut pairs = Pairs::new();
    for edge in inner.edge_references() {
        pairs
            .entry((inner[edge.source()].id(), inner[edge.target()].id()))
            .or_default()
            .push(&**edge.weight());
    }
    pairs
}

fn differing_pairs<E: PartialEq>(a: Pairs<E>, b: Pairs<E>) -> BTreeSet<(Uuid, Uuid)> {
    let same = |x: &[&E], y: &[&E]| {
        x.len() == y.len() && x.iter().zip(y).all(|(x, y)| std::ptr::eq(*x, *y) || x == y)
    };
    a.keys()
        .chain(b.keys())
        .filter(|pair| match (a.get(*pair), b.get(*pair)) {
            (Some(x), Some(y)) => !same(x, y),
            _ => true,
        })
        .copied()
        .collect()
}

fn brought_back(shared: &Graph, ours: &Graph, theirs: &Graph) -> Touched {
    let mut back = Touched::default();
    for (_, node) in shared.nodes() {
        let id = node.id;
        if ours.get_node_by_id(id).is_some() || theirs.get_node_by_id(id).is_none() {
            continue;
        }
        let linked = revert::incident_pairs(theirs, id)
            .into_iter()
            .any(|(from, to)| {
                revert::edges_between(theirs, from, to) != revert::edges_between(shared, from, to)
            });
        if linked
            || node_differs(shared, theirs, id)
            || revert::shown_resource(shared, id) != revert::shown_resource(theirs, id)
        {
            back.nodes.insert(id);
        }
    }
    for node in shared.resources.inner().node_weights() {
        let id = node.id();
        let (Some(now), None) = (theirs.resource_record(id), ours.resource_record(id)) else {
            continue;
        };
        let linked = revert::resource_incident_pairs(theirs, id)
            .into_iter()
            .any(|(from, to)| {
                theirs.persisted_resource_edges_between(from, to)
                    != shared.persisted_resource_edges_between(from, to)
            });
        let shown =
            theirs.surface_ids_showing_resource(id) != shared.surface_ids_showing_resource(id);
        if linked || shown || shared.resource_record(id).as_ref() != Some(&now) {
            back.resources.insert(id);
        }
    }
    let shown_with: Vec<Uuid> = back
        .nodes
        .iter()
        .filter_map(|id| revert::shown_resource(theirs, *id))
        .filter(|id| ours.resource_record(*id).is_none() && shared.resource_record(*id).is_some())
        .collect();
    back.resources.extend(shown_with);
    back
}

fn keep_ties_of_what_stays(taken: &mut Revert, theirs: &Graph) {
    let stays: BTreeSet<String> = taken
        .kept
        .iter()
        .filter_map(|part| match part {
            Part::Node(id) if theirs.get_node_by_id(*id).is_none() => Some(id.to_string()),
            Part::Resource(id) if theirs.resource_record(*id).is_none() => Some(id.to_string()),
            _ => None,
        })
        .collect();
    use CapturedDelta as D;
    taken.edits.retain(|edit| match edit {
        D::ReplaySetEdgesByIds { from_id, to_id, .. }
        | D::ReplaySetResourceEdgesByIds {
            from_resource_id: from_id,
            to_resource_id: to_id,
            ..
        } => !stays.contains(from_id) && !stays.contains(to_id),
        D::ReplaySetShownResourceById {
            surface_id,
            resource_id: None,
        } => !stays.contains(surface_id),
        _ => true,
    });
}

fn without_history(mut made: Revert) -> Revert {
    made.edits
        .retain(|edit| !matches!(edit, CapturedDelta::ReplayUpdateNodeHistoryById { .. }));
    made.kept.retain(|part| !matches!(part, Part::History(_)));
    made
}

fn apply(graph: &mut Graph, edits: &[CapturedDelta]) {
    graph.set_recorder(None);
    replay_captured_deltas_onto(graph, edits.iter().cloned());
}

fn live_trails(graph: &Graph) -> BTreeMap<String, NodeTrail> {
    let mut trails = graph.nav.trails();
    trails.retain(|id, _| Uuid::parse_str(id).is_ok_and(|id| graph.get_node_by_id(id).is_some()));
    trails
}

fn trail_edits(trails: impl IntoIterator<Item = NodeTrail>) -> Vec<CapturedDelta> {
    let mut edits = Vec::new();
    let mut batch = Vec::new();
    let mut visits = 0;
    for trail in trails {
        visits += trail.visits.len();
        batch.push(trail);
        if visits >= VISITS_PER_EDIT {
            edits.push(CapturedDelta::ReplaySetNodeTrails {
                trails: std::mem::take(&mut batch),
            });
            visits = 0;
        }
    }
    if !batch.is_empty() {
        edits.push(CapturedDelta::ReplaySetNodeTrails { trails: batch });
    }
    edits
}

fn later_visit(ours: Option<&Value>, theirs: Option<&Value>) -> Option<Value> {
    let read = |value: Option<&Value>| match value {
        Some(value) => serde_json::from_value::<VisitHistoryFacet>(value.clone()).ok(),
        None => Some(VisitHistoryFacet::default()),
    };
    let (ours, theirs) = (read(ours)?, read(theirs)?);
    serde_json::to_value(VisitHistoryFacet {
        last_visited_ms: ours.last_visited_ms.max(theirs.last_visited_ms),
        last_session_visited: ours.last_session_visited.max(theirs.last_session_visited),
    })
    .ok()
}

fn tag_order(
    live: &Graph,
    id: Uuid,
    shared: Option<&Value>,
    ours: Option<&Value>,
    theirs: Option<&Value>,
) -> Option<Value> {
    let read = |value: Option<&Value>| match value {
        Some(value) => serde_json::from_value::<NodeTagPresentationState>(value.clone()).ok(),
        None => Some(NodeTagPresentationState::default()),
    };
    let (was, mine, other) = (read(shared)?, read(ours)?, read(theirs)?);
    let tags = &live.get_node_by_id(id)?.1.tags;
    let mut icons = mine.icon_overrides.clone();
    for tag in was
        .icon_overrides
        .keys()
        .chain(mine.icon_overrides.keys())
        .chain(other.icon_overrides.keys())
    {
        let of = |state: &NodeTagPresentationState| state.icon_overrides.get(tag).cloned();
        let (before, here, there) = (of(&was), of(&mine), of(&other));
        if here == there || there == before {
            continue;
        }
        if here != before {
            return None;
        }
        match there {
            Some(icon) => icons.insert(tag.clone(), icon),
            None => icons.remove(tag),
        };
    }
    let base = if mine.ordered_tags == was.ordered_tags {
        &other.ordered_tags
    } else if other.ordered_tags == was.ordered_tags {
        &mine.ordered_tags
    } else {
        &was.ordered_tags
    };
    let mut ordered: Vec<String> = base
        .iter()
        .filter(|tag| tags.contains(*tag))
        .cloned()
        .collect();
    let added: BTreeSet<&String> = mine
        .ordered_tags
        .iter()
        .chain(&other.ordered_tags)
        .filter(|tag| tags.contains(*tag) && !ordered.contains(tag))
        .collect();
    let added: Vec<String> = added.into_iter().cloned().collect();
    ordered.extend(added);
    serde_json::to_value(NodeTagPresentationState {
        ordered_tags: ordered,
        icon_overrides: icons,
    })
    .ok()
}

fn rows(shared: Option<&Value>, ours: Option<&Value>, theirs: Option<&Value>) -> Value {
    let list = |value: Option<&Value>| value.and_then(Value::as_array).cloned().unwrap_or_default();
    let (shared, ours, theirs) = (list(shared), list(ours), list(theirs));
    let mut kept: Vec<Value> = ours
        .iter()
        .filter(|row| theirs.contains(row) || !shared.contains(row))
        .cloned()
        .collect();
    kept.extend(
        theirs
            .into_iter()
            .filter(|row| !ours.contains(row) && !shared.contains(row)),
    );
    Value::Array(kept)
}
