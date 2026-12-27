use serde::{Deserialize, Serialize};
use serde_json::Value;
use uuid::Uuid;

use super::*;

/// A change's undo, worked out when it was made. It can be saved and used later
/// against the graph as it is then, without the graphs from before and after.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct KeptUndo {
    steps: Vec<Step>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
struct Step {
    edit: CapturedDelta,
    /// What the change left, which must still be there.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    left: Option<Value>,
    /// The links the change left on a page it added.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    links: Vec<(Uuid, Uuid, Value)>,
}

impl KeptUndo {
    /// `after` is the graph the change left.
    pub fn of(change: &[CapturedDelta], before: &Graph, after: &Graph) -> Self {
        let steps = revert_change(change, before, after, after)
            .edits
            .into_iter()
            .map(|edit| Step {
                left: held(after, &edit),
                links: removes(&edit).map_or_else(Vec::new, |id| links_of(after, id)),
                edit,
            })
            .collect();
        Self { steps }
    }

    pub fn is_empty(&self) -> bool {
        self.steps.is_empty()
    }

    /// The edits that still apply. Whatever changed since is kept, and a page
    /// that is kept is left whole.
    pub fn against(&self, live: &Graph) -> Revert {
        let mut whole = BTreeSet::new();
        for step in &self.steps {
            if let Some(id) = removes(&step.edit)
                && !step.unchanged(live)
            {
                whole.insert(id);
                whole.extend(shown_resource(live, id));
            }
        }
        let mut out = Revert::default();
        for step in &self.steps {
            let part = part_of(&step.edit);
            if removes(&step.edit).is_none()
                && part
                    .as_ref()
                    .is_some_and(|part| names(part).any(|id| whole.contains(&id)))
            {
                continue;
            }
            if step.unchanged(live) {
                out.edits.push(step.edit.clone());
            } else if let Some(part) = part
                && !out.kept.contains(&part)
            {
                out.kept.push(part);
            }
        }
        out
    }
}

impl Step {
    fn unchanged(&self, live: &Graph) -> bool {
        held(live, &self.edit) == self.left
            && removes(&self.edit).is_none_or(|id| links_of(live, id) == self.links)
    }
}

/// The pages and resources a part belongs to.
fn names(part: &Part) -> impl Iterator<Item = Uuid> {
    let pair = match part {
        Part::Edges(from, to) | Part::ResourceEdges(from, to) => [Some(*from), Some(*to)],
        Part::Resource(id) | Part::ResourceFacet(id, _) | Part::ShownResource(id) => {
            [Some(*id), None]
        },
        other => [part_node(other), None],
    };
    pair.into_iter().flatten()
}

/// The page this edit removes.
pub fn removes(edit: &CapturedDelta) -> Option<Uuid> {
    match edit {
        CapturedDelta::ReplayRemoveNodeById { node_id } => uuid(node_id),
        _ => None,
    }
}

/// A page to be removed is compared by what a person puts on it. Loading it
/// changes its title and history, and that is not a reason to keep it.
fn held(graph: &Graph, edit: &CapturedDelta) -> Option<Value> {
    let Some(id) = removes(edit) else {
        return part_of(edit).and_then(|part| part_value(graph, &part));
    };
    let state = node_state(graph, id)?;
    let (key, _) = graph.get_node_by_id(id)?;
    let tags: BTreeSet<_> = graph
        .node_content_tags(key)
        .unwrap_or_default()
        .into_iter()
        .collect();
    Some(serde_json::json!({
        "url": state.url,
        "tags": tags,
        "body": state.body,
        "nested": state.nested,
        "shows": shown_resource(graph, id),
    }))
}

fn links_of(graph: &Graph, id: Uuid) -> Vec<(Uuid, Uuid, Value)> {
    let pairs: BTreeSet<_> = incident_pairs(graph, id).into_iter().collect();
    pairs
        .into_iter()
        .filter_map(|(from, to)| Some((from, to, part_value(graph, &Part::Edges(from, to))?)))
        .collect()
}
