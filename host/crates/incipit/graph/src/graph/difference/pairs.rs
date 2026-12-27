use std::collections::{BTreeMap, BTreeSet};

use mere::model::PersistedSemanticStatement;

use crate::graph::{Traversal, TraversalData};
use crate::persistence::PersistedSurfaceEdge;

fn statements(edges: &[PersistedSurfaceEdge]) -> BTreeMap<&str, &PersistedSemanticStatement> {
    edges
        .iter()
        .flat_map(|edge| edge.retained_assertions())
        .map(|statement| (statement.statement_id.as_str(), statement))
        .collect()
}

fn traversals(edge: &PersistedSurfaceEdge) -> &[Traversal] {
    edge.traversal
        .as_ref()
        .map_or(&[], |data| data.traversals.as_slice())
}

fn chosen<'a>(
    shared: Option<&'a PersistedSemanticStatement>,
    ours: Option<&'a PersistedSemanticStatement>,
    theirs: Option<&'a PersistedSemanticStatement>,
) -> Option<&'a PersistedSemanticStatement> {
    if ours == theirs || theirs == shared {
        return ours;
    }
    if ours == shared {
        return theirs;
    }
    let rank = |statement: &PersistedSemanticStatement| {
        (
            statement.asserted_at_ms,
            serde_json::to_string(statement).unwrap_or_default(),
        )
    };
    match (ours, theirs) {
        (Some(x), Some(y)) if rank(y) > rank(x) => Some(y),
        (Some(x), _) => Some(x),
        (None, y) => y,
    }
}

pub(super) fn merge(
    shared: &[PersistedSurfaceEdge],
    ours: &[PersistedSurfaceEdge],
    theirs: &[PersistedSurfaceEdge],
) -> Option<Vec<PersistedSurfaceEdge>> {
    if [shared, ours, theirs]
        .into_iter()
        .flatten()
        .any(PersistedSurfaceEdge::has_legacy_assertion_data)
    {
        return None;
    }
    let (was, mine, other) = (statements(shared), statements(ours), statements(theirs));
    let pick = |id: &str| {
        chosen(
            was.get(id).copied(),
            mine.get(id).copied(),
            other.get(id).copied(),
        )
    };
    let steps = |edges: &[PersistedSurfaceEdge]| -> BTreeSet<uuid::Uuid> {
        edges
            .iter()
            .flat_map(traversals)
            .map(|step| step.id)
            .collect()
    };
    let (was_steps, my_steps, other_steps) = (steps(shared), steps(ours), steps(theirs));

    let mut rows = ours.to_vec();
    for row in &mut rows {
        let now = row
            .retained_assertions()
            .iter()
            .filter_map(|statement| pick(&statement.statement_id).cloned())
            .collect();
        row.edge.assertions = Some(now);
        if let Some(data) = &mut row.traversal {
            data.traversals
                .retain(|step| other_steps.contains(&step.id) || !was_steps.contains(&step.id));
        }
    }
    for row in theirs {
        let new: Vec<_> = row
            .retained_assertions()
            .iter()
            .filter(|statement| !mine.contains_key(statement.statement_id.as_str()))
            .filter_map(|statement| pick(&statement.statement_id).cloned())
            .collect();
        let new_steps: Vec<_> = traversals(row)
            .iter()
            .filter(|step| !my_steps.contains(&step.id) && !was_steps.contains(&step.id))
            .cloned()
            .collect();
        if new.is_empty() && new_steps.is_empty() {
            continue;
        }
        let same = |held: &PersistedSurfaceEdge| {
            held.retained_assertions().iter().any(|a| {
                row.retained_assertions()
                    .iter()
                    .any(|b| a.statement_id == b.statement_id)
            }) || traversals(held)
                .iter()
                .any(|a| traversals(row).iter().any(|b| a.id == b.id))
        };
        let at = ours
            .iter()
            .position(same)
            .or_else(|| {
                (!new_steps.is_empty())
                    .then(|| ours.iter().position(|held| held.traversal.is_some()))
                    .flatten()
            })
            .unwrap_or_else(|| {
                let mut blank = row.clone();
                blank.edge.assertions = Some(Vec::new());
                blank.traversal = None;
                rows.push(blank);
                rows.len() - 1
            });
        rows[at].edge.assertions.get_or_insert_default().extend(new);
        if !new_steps.is_empty() {
            let data = rows[at]
                .traversal
                .get_or_insert_with(TraversalData::default);
            let last = data.metrics.last_navigated_at;
            for step in new_steps {
                data.push(step);
            }
            data.metrics.last_navigated_at = data
                .traversals
                .iter()
                .map(|step| step.timestamp_ms)
                .max()
                .max(last);
        }
    }
    rows.retain(|row| !row.retained_assertions().is_empty() || !traversals(row).is_empty());
    for row in &mut rows {
        if let Some(statements) = &mut row.edge.assertions {
            statements.sort_by(|a, b| {
                (a.first_asserted_ms, &a.statement_id).cmp(&(b.first_asserted_ms, &b.statement_id))
            });
        }
        if let Some(data) = &mut row.traversal {
            data.traversals
                .sort_by_key(|step| (step.timestamp_ms, step.id));
        }
    }
    rows.sort_by_key(|row| {
        (
            row.retained_assertions()
                .iter()
                .map(|statement| (statement.first_asserted_ms, statement.statement_id.clone()))
                .min(),
            traversals(row).first().map(|step| step.id),
        )
    });
    Some(rows)
}
