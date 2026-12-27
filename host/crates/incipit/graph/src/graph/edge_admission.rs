use super::Graph;
use super::resource_content::{ContentError, PendingWrite};
use crate::persistence::{PersistedEdge, PersistedSurfaceEdge};
use std::collections::BTreeSet;
use uuid::Uuid;

impl Graph {
    pub(super) fn admit_write(&self, write: PendingWrite<'_>) -> Result<(), ContentError> {
        if self.write_collides(write) {
            return self.validate_handles_after(Some(write));
        }
        Ok(())
    }

    pub(crate) fn admit_resource_edges(
        &self,
        from: Uuid,
        to: Uuid,
        edges: &[PersistedEdge],
    ) -> Result<(), ContentError> {
        let (Some(source), Some(target)) =
            (self.resources.key_of(&from), self.resources.key_of(&to))
        else {
            return Ok(());
        };
        if !resource_rows_wellformed(from, to, edges) {
            return Ok(());
        }
        let held = self
            .resources
            .inner()
            .edges_connecting(source, target)
            .flat_map(|edge| edge.weight().assertions())
            .map(|statement| statement.statement_id.as_str())
            .collect();
        let rows = row_handles(edges);
        if !claims_new_handle(&held, &rows) {
            return Ok(());
        }
        self.admit_write(PendingWrite::ResourceEdges(from, to, &rows))
    }

    pub(crate) fn admit_surface_edges(
        &self,
        from: Uuid,
        to: Uuid,
        edges: &[PersistedSurfaceEdge],
    ) -> Result<(), ContentError> {
        let (Some(source), Some(target)) =
            (self.get_node_key_by_id(from), self.get_node_key_by_id(to))
        else {
            return Ok(());
        };
        let held = self
            .inner
            .inner()
            .edges_connecting(source, target)
            .flat_map(|edge| edge.weight().assertions())
            .map(|statement| statement.statement_id.as_str())
            .collect();
        let rows = row_handles(edges.iter().map(|edge| &edge.edge));
        if !claims_new_handle(&held, &rows) {
            return Ok(());
        }
        self.admit_write(PendingWrite::SurfaceEdges(from, to, &rows))
    }
}

fn row_handles<'a>(edges: impl IntoIterator<Item = &'a PersistedEdge>) -> Vec<String> {
    edges
        .into_iter()
        .flat_map(|edge| {
            let mut seen = BTreeSet::new();
            edge.retained_assertions()
                .iter()
                .filter(move |statement| seen.insert(statement.statement_id.as_str()))
                .map(|statement| statement.statement_id.clone())
        })
        .collect()
}

fn claims_new_handle(held: &BTreeSet<&str>, rows: &[String]) -> bool {
    let mut seen = BTreeSet::new();
    rows.iter()
        .any(|id| !seen.insert(id.as_str()) || !held.contains(id.as_str()))
}

pub(super) fn resource_rows_wellformed(from: Uuid, to: Uuid, edges: &[PersistedEdge]) -> bool {
    edges
        .iter()
        .all(|edge| edge.from_node_id == from.to_string() && edge.to_node_id == to.to_string())
        && !edges
            .iter()
            .filter_map(|edge| edge.semantic.as_ref())
            .any(|semantic| {
                semantic.statements.is_empty()
                    && (!semantic.sub_kinds.is_empty() || semantic.predicate.is_some())
            })
}
