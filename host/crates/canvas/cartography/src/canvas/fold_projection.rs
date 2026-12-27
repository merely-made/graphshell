use std::collections::{BTreeMap, BTreeSet, VecDeque};

use incipit::curation::{FoldDirection, FoldId, FoldRecord, FoldStandIn};
use kernel::geometry::PortablePoint;
use kernel::graph::{Graph, NodeKey};
use kernel::workspace::{self, ids as ws};
use mere::profile::core::ids as core;
use mere::profile::intern::TermId;

pub(crate) const FOLD_SUMMARY_RADIUS: f32 = 30.0;

pub const DEFAULT_COLLAPSE_FAMILY: TermId = core::FAMILY_CONTAINMENT;

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum FoldBoundaryDirection {
    Incoming,
    Outgoing,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FoldTraversalDirection {
    Outgoing,
    Incoming,
}

impl From<FoldTraversalDirection> for FoldDirection {
    fn from(direction: FoldTraversalDirection) -> Self {
        match direction {
            FoldTraversalDirection::Outgoing => Self::Outgoing,
            FoldTraversalDirection::Incoming => Self::Incoming,
        }
    }
}

impl From<FoldDirection> for FoldTraversalDirection {
    fn from(direction: FoldDirection) -> Self {
        match direction {
            FoldDirection::Outgoing => Self::Outgoing,
            FoldDirection::Incoming => Self::Incoming,
        }
    }
}

pub const EDGE_FAMILIES: [TermId; 6] = [
    core::FAMILY_CONTAINMENT,
    core::FAMILY_SEMANTIC,
    ws::FAMILY_TRAVERSAL,
    ws::FAMILY_ARRANGEMENT,
    core::FAMILY_IMPORTED,
    core::FAMILY_PROVENANCE,
];

pub fn edge_family_name(family: TermId) -> &'static str {
    workspace::family_name(family)
}

pub fn edge_family_from_name(name: &str) -> Option<TermId> {
    workspace::family_named(name).filter(|family| EDGE_FAMILIES.contains(family))
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct FoldBoundaryBundle {
    pub outside: NodeKey,
    pub direction: FoldBoundaryDirection,
    pub family: TermId,
    pub count: usize,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FoldProjection {
    pub fold_id: FoldId,
    pub members: BTreeSet<NodeKey>,
    pub stand_in: Option<NodeKey>,
    pub visible_members: Vec<NodeKey>,
    pub internal_relation_count: usize,
    pub boundary_bundles: Vec<FoldBoundaryBundle>,
    pub label: Option<String>,
}

impl FoldProjection {
    pub fn summary_center(
        &self,
        mut position_of: impl FnMut(NodeKey) -> Option<PortablePoint>,
    ) -> Option<PortablePoint> {
        let mut total = PortablePoint::zero();
        for &member in &self.members {
            let position = position_of(member)?;
            total.x += position.x;
            total.y += position.y;
        }
        let count = self.members.len() as f32;
        Some(PortablePoint::new(total.x / count, total.y / count))
    }

    pub fn hides(&self, key: NodeKey) -> bool {
        self.stand_in != Some(key) && self.members.contains(&key)
    }

    pub fn hidden(&self) -> impl Iterator<Item = NodeKey> + '_ {
        self.members.iter().copied().filter(|key| self.hides(*key))
    }

    pub fn hidden_count(&self) -> usize {
        self.members.len() - usize::from(self.stand_in.is_some())
    }

    pub fn badge(&self) -> String {
        format!("+{}", self.hidden_count())
    }
}

pub(crate) fn fold_keys(
    graph: &Graph,
    fold: &FoldRecord,
) -> Option<(BTreeSet<NodeKey>, Option<NodeKey>)> {
    fold.validate().ok()?;
    let key_of = |member: &str| {
        uuid::Uuid::parse_str(member)
            .ok()
            .and_then(|id| graph.get_node_key_by_id(id))
    };
    let members: BTreeSet<NodeKey> = fold
        .members
        .iter()
        .map(|member| key_of(member))
        .collect::<Option<_>>()?;
    if members.len() != fold.members.len() {
        return None;
    }
    let stand_in = match &fold.stand_in {
        FoldStandIn::Member(member) => Some(key_of(member)?),
        FoldStandIn::Summary { .. } => None,
    };
    Some((members, stand_in))
}

pub(crate) fn hierarchy_closure(
    graph: &Graph,
    root: NodeKey,
    hierarchy_family: TermId,
    direction: FoldTraversalDirection,
) -> BTreeSet<NodeKey> {
    let mut members = BTreeSet::from([root]);
    let mut pending = VecDeque::from([root]);
    while let Some(current) = pending.pop_front() {
        let incident: Box<dyn Iterator<Item = NodeKey>> = match direction {
            FoldTraversalDirection::Outgoing => Box::new(
                graph
                    .projected_outgoing_relations(current)
                    .filter(|(_, _, payload)| payload.families().contains(&hierarchy_family))
                    .map(|(neighbor, _, _)| neighbor),
            ),
            FoldTraversalDirection::Incoming => Box::new(
                graph
                    .projected_incoming_relations(current)
                    .filter(|(_, _, payload)| payload.families().contains(&hierarchy_family))
                    .map(|(neighbor, _, _)| neighbor),
            ),
        };
        for next in incident {
            if members.insert(next) {
                pending.push_back(next);
            }
        }
    }
    members
}

pub fn project_fold(graph: &Graph, fold: &FoldRecord) -> Option<FoldProjection> {
    let (members, stand_in) = fold_keys(graph, fold)?;

    let mut bundles: BTreeMap<(NodeKey, FoldBoundaryDirection, TermId), usize> = BTreeMap::new();
    let mut internal_relation_count = 0;
    for (_, relation) in graph.projected_relations() {
        let from_folded = members.contains(&relation.from);
        let to_folded = members.contains(&relation.to);
        match (from_folded, to_folded) {
            (true, true) => internal_relation_count += 1,
            (true, false) => {
                *bundles
                    .entry((
                        relation.to,
                        FoldBoundaryDirection::Outgoing,
                        relation.kind.family(),
                    ))
                    .or_default() += 1;
            },
            (false, true) => {
                *bundles
                    .entry((
                        relation.from,
                        FoldBoundaryDirection::Incoming,
                        relation.kind.family(),
                    ))
                    .or_default() += 1;
            },
            (false, false) => {},
        }
    }

    let visible_members = graph
        .nodes()
        .filter_map(|(key, _)| (!members.contains(&key)).then_some(key))
        .collect();
    Some(FoldProjection {
        fold_id: fold.id.clone(),
        members,
        stand_in,
        visible_members,
        internal_relation_count,
        boundary_bundles: bundles
            .into_iter()
            .map(|((outside, direction, family), count)| FoldBoundaryBundle {
                outside,
                direction,
                family,
                count,
            })
            .collect(),
        label: fold.label.clone(),
    })
}

#[cfg(test)]
#[path = "fold_projection/tests.rs"]
mod tests;
