pub use pandect::personal_sync::*;

use std::sync::Arc;

use kernel::geometry::PortablePoint;
use kernel::graph::Graph;
use kernel::graph::apply::{GraphDelta, add_node, apply_graph_delta};
use mere::model::{AssertionBasis, GraphScope};
use mere::model::{RelationSelector, SemanticStatement};
use muniment::Backend;
use pandect::SAVED_SCENE_FACET_V3;
use pandect::access::{ACCESS_HISTORY_FACET, AccessHistory};
use stickleback::{DataKeyring, MunimentStore};
use uuid::Uuid;

pub async fn materialize<B: Backend + Clone + Send + Sync + 'static>(
    store: &MunimentStore<B, PersonalGraphExt>,
    graph_id: [u8; 32],
    roster: &SyncRoster,
    keyring: Option<&Arc<DataKeyring>>,
    selection: &SyncSelection,
) -> Result<SyncProjection<Graph>, PersonalGraphError> {
    materialize_with(store, graph_id, roster, keyring, selection, &IncipitFold).await
}

#[derive(Clone, Copy, Debug, Default)]
pub struct IncipitFold;

impl PersonalFold<Graph> for IncipitFold {
    fn apply(
        &self,
        graph: &mut Graph,
        asserter_iri: &str,
        fallback_id: &str,
        event: &PersonalGraphEvent,
    ) -> Result<(), PersonalGraphError> {
        match event {
            PersonalGraphEvent::AddNode { id, address, title } => {
                if graph.get_node_key_by_id(*id).is_none() {
                    let key = add_node(
                        graph,
                        Some(*id),
                        address.clone(),
                        PortablePoint::new(0.0, 0.0),
                    );
                    if !title.is_empty() {
                        apply_graph_delta(
                            graph,
                            GraphDelta::SetNodeTitle {
                                key,
                                title: title.clone(),
                            },
                        );
                    }
                }
            },
            PersonalGraphEvent::RemoveNode { id } => {
                apply_graph_delta(graph, GraphDelta::ReplayRemoveNodeById { node_id: *id });
            },
            PersonalGraphEvent::SetTitle { node, title } => {
                apply_graph_delta(
                    graph,
                    GraphDelta::ReplaySetNodeTitleById {
                        node_id: *node,
                        title: title.clone(),
                    },
                );
            },
            PersonalGraphEvent::AddTag { node, tag } => {
                apply_graph_delta(
                    graph,
                    GraphDelta::ReplayInsertNodeTagById {
                        node_id: *node,
                        tag: tag.clone(),
                    },
                );
            },
            PersonalGraphEvent::RemoveTag { node, tag } => {
                apply_graph_delta(
                    graph,
                    GraphDelta::ReplayRemoveNodeTagById {
                        node_id: *node,
                        tag: tag.clone(),
                    },
                );
            },
            PersonalGraphEvent::AssertRelation {
                from,
                to,
                relation,
                assertion_version,
                statement_id,
                asserted_at_ms,
                basis,
            } => {
                let relation =
                    kernel::graph::RelationClaim::new(&relation.predicate, relation.label.clone());
                if matches!(assertion_version, Some(1)) || relation.is_semantic() {
                    assert_statement(
                        graph,
                        *from,
                        *to,
                        &relation,
                        asserter_iri,
                        statement_id.as_deref().unwrap_or(fallback_id),
                        *asserted_at_ms,
                        basis.clone(),
                    )?;
                } else {
                    apply_graph_delta(
                        graph,
                        GraphDelta::ReplayAssertRelationByIds {
                            from_id: *from,
                            to_id: *to,
                            relation,
                            asserter_iri: asserter_iri.to_owned(),
                        },
                    );
                }
            },
            PersonalGraphEvent::RetractRelation { from, to, selector } => {
                if names_semantic(selector) {
                    return Err(PersonalGraphWireError::OldForm {
                        operation: format!("relation/{from}/{to}"),
                        form: SEMANTIC_RETRACTION_BY_SELECTOR.into(),
                    }
                    .into());
                }
                if withdraw_by_selector(graph, *from, *to, selector, asserter_iri) {
                    return Ok(());
                }
                apply_graph_delta(
                    graph,
                    GraphDelta::ReplayRetractRelationsByIds {
                        from_id: *from,
                        to_id: *to,
                        selector: selector.clone(),
                    },
                );
            },
            PersonalGraphEvent::RetractAssertion {
                from: _,
                to: _,
                statement_id,
                withdrawn_at_ms,
            } => {
                graph.apply_imported_semantic_withdrawal(
                    statement_id,
                    *withdrawn_at_ms,
                    Some(asserter_iri.to_owned()),
                );
            },
            PersonalGraphEvent::SetFacet { node, facet, value } => {
                apply_graph_delta(
                    graph,
                    GraphDelta::ReplaySetNodeFacetById {
                        node_id: *node,
                        facet: facet.clone(),
                        value: value.clone(),
                    },
                );
            },
            PersonalGraphEvent::RemoveFacet { node, facet } => {
                apply_graph_delta(
                    graph,
                    GraphDelta::ReplayRemoveNodeFacetById {
                        node_id: *node,
                        facet: facet.clone(),
                    },
                );
            },
            PersonalGraphEvent::SaveScene { node, scene } => {
                apply_graph_delta(
                    graph,
                    GraphDelta::ReplaySetNodeFacetById {
                        node_id: *node,
                        facet: SAVED_SCENE_FACET_V3.to_string(),
                        value: serde_json::to_value(scene).expect("saved scene always serializes"),
                    },
                );
            },
            _ => {},
        }
        Ok(())
    }

    fn set_access_history(&self, graph: &mut Graph, node: Uuid, history: AccessHistory) {
        apply_graph_delta(
            graph,
            GraphDelta::ReplaySetNodeFacetById {
                node_id: node,
                facet: ACCESS_HISTORY_FACET.to_string(),
                value: serde_json::to_value(history).expect("access history always serializes"),
            },
        );
    }
}

fn assert_statement(
    graph: &mut Graph,
    from: Uuid,
    to: Uuid,
    relation: &kernel::graph::RelationClaim,
    asserter: &str,
    id: &str,
    at_ms: Option<u64>,
    basis: Option<AssertionBasis>,
) -> Result<(), PersonalGraphError> {
    let Some((from, to)) = graph
        .get_node_key_by_id(from)
        .zip(graph.get_node_key_by_id(to))
    else {
        return Err(PersonalGraphError::Excluded(
            "exact relation assertion references a missing endpoint".into(),
        ));
    };
    let label = relation
        .is_semantic()
        .then(|| relation.label.clone())
        .flatten();
    let basis = basis.unwrap_or_else(|| AssertionBasis {
        note: label.clone(),
        ..Default::default()
    });
    let label = basis.note.clone().or(label);
    let statement = SemanticStatement {
        statement_id: id.to_owned(),
        predicate: relation.predicate.clone(),
        label,
        basis,
        graph_scope: GraphScope::Default,
        provenance_iri: Some(asserter.to_owned()),
        asserted_at_ms: at_ms,
        first_asserted_ms: at_ms,
        withdrawn: None,
    };
    graph
        .try_assert_persisted_relation_statement(from, to, statement)
        .map_err(|error| PersonalGraphError::Excluded(error.to_string()))?;
    Ok(())
}

pub const SEMANTIC_RETRACTION_BY_SELECTOR: &str =
    "a semantic retraction by selector, before assertion ids";

fn names_semantic(selector: &RelationSelector) -> bool {
    use mere::profile::core::{self as core_pack, ids};
    match selector {
        RelationSelector::Family(family) => family == core_pack::iri(ids::FAMILY_SEMANTIC),
        RelationSelector::Predicate(predicate) => {
            core_pack::terms().family(predicate) == Some(ids::FAMILY_SEMANTIC)
        },
    }
}

fn withdraw_by_selector(
    graph: &mut Graph,
    from: Uuid,
    to: Uuid,
    selector: &RelationSelector,
    asserter: &str,
) -> bool {
    if kernel::graph::SurfaceEdge::is_traversal(selector) {
        return false;
    }
    if let Some((from, to)) = graph
        .get_node_key_by_id(from)
        .zip(graph.get_node_key_by_id(to))
    {
        let ids = graph
            .projected_relations_between(from, to)
            .flat_map(|(_, edge)| {
                edge.payload()
                    .held_assertions()
                    .filter(|s| {
                        s.provenance_iri.as_deref() == Some(asserter)
                            && selector.matches(&s.predicate, kernel::workspace::vocabulary())
                    })
                    .map(|s| s.statement_id.clone())
            })
            .collect::<Vec<_>>();
        for id in ids {
            graph.apply_imported_semantic_withdrawal_for_pair(
                from,
                to,
                &id,
                None,
                Some(asserter.to_owned()),
            );
        }
    }
    true
}

#[cfg(test)]
#[path = "personal_sync_tests.rs"]
mod tests;
