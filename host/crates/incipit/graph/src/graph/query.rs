use std::collections::{HashMap, HashSet, VecDeque};

use petgraph::Direction;
use petgraph::algo::kosaraju_scc;
use petgraph::graph::DiGraph;
use petgraph::visit::{EdgeRef, IntoEdgeReferences};
use uuid::Uuid;

use super::identity::{EdgeKey, NodeKey, RelationKey};
use super::node::Node;
use super::snapshot::containment_parent_url;
use super::{
    ArrangementEdgeView, ContainmentEdgeView, Graph, RelationClaim, RelationTerm, RelationView,
    SemanticEdgeView, SurfaceEdge,
};
use crate::workspace::{self, ids};
use mere::model::RelationSelector;
use mere::model::edge_payload::EdgePayload;
use mere::profile::core::ids as core;

fn relation_rows(
    from: NodeKey,
    to: NodeKey,
    payload: &EdgePayload,
    traversal: bool,
) -> Vec<RelationView> {
    let mut out: Vec<RelationView> = payload
        .held_assertions()
        .map(|statement| RelationView {
            from,
            to,
            kind: RelationTerm::predicate(&statement.predicate),
        })
        .collect();
    if traversal {
        out.push(RelationView {
            from,
            to,
            kind: RelationTerm::traversal(),
        });
    }
    out
}

fn surface_rows(from: NodeKey, to: NodeKey, edge: &SurfaceEdge) -> Vec<RelationView> {
    relation_rows(from, to, &edge.payload, edge.traversal.is_some())
}

#[cfg(test)]
#[path = "query/projected_relation_tests.rs"]
mod projected_relation_tests;

impl Graph {
    pub fn get_node(&self, key: NodeKey) -> Option<&Node> {
        self.inner.node(key).map(|v| &**v)
    }

    pub(crate) fn get_node_mut(&mut self, key: NodeKey) -> Option<&mut Node> {
        self.inner.node_mut(key).map(|v| &mut **v)
    }

    pub fn find_node_by_address(
        &self,
        address: &crate::address::Address,
    ) -> Option<(NodeKey, &Node)> {
        let url = address.as_url_str();
        let key = self.url_to_nodes.get(url)?.last().copied()?;
        Some((key, self.inner.node(key)?))
    }

    pub fn get_node_by_url(&self, url: &str) -> Option<(NodeKey, &Node)> {
        let address = crate::address::address_from_url(url);
        self.find_node_by_address(&address)
    }

    pub fn get_nodes_by_url(&self, url: &str) -> Vec<NodeKey> {
        self.url_to_nodes
            .get(url)
            .map(|keys| keys.to_vec())
            .unwrap_or_default()
    }

    pub fn get_node_by_id(&self, id: Uuid) -> Option<(NodeKey, &Node)> {
        let key = self.inner.key_of(&id)?;
        Some((key, self.inner.node(key)?))
    }

    pub fn get_node_key_by_id(&self, id: Uuid) -> Option<NodeKey> {
        self.inner.key_of(&id)
    }

    pub fn nodes(&self) -> impl Iterator<Item = (NodeKey, &Node)> {
        self.inner.nodes().map(|(k, n)| (k, &**n))
    }

    pub fn relations(&self) -> impl Iterator<Item = RelationView> + '_ {
        self.inner
            .inner()
            .edge_references()
            .flat_map(|edge| surface_rows(edge.source(), edge.target(), edge.weight()))
    }

    pub fn surface_relation_buckets(
        &self,
    ) -> impl Iterator<Item = (EdgeKey, NodeKey, NodeKey, &SurfaceEdge)> + '_ {
        self.inner
            .inner()
            .edge_references()
            .map(|edge| (edge.id(), edge.source(), edge.target(), &**edge.weight()))
    }

    pub fn surface_outgoing_relation_buckets(
        &self,
        from: NodeKey,
    ) -> impl Iterator<Item = (EdgeKey, NodeKey, NodeKey, &SurfaceEdge)> + '_ {
        self.inner
            .inner()
            .edges_directed(from, Direction::Outgoing)
            .map(|edge| (edge.id(), edge.source(), edge.target(), &**edge.weight()))
    }

    pub(crate) fn surface_incoming_relation_buckets(
        &self,
        to: NodeKey,
    ) -> impl Iterator<Item = (EdgeKey, NodeKey, NodeKey, &SurfaceEdge)> + '_ {
        self.inner
            .inner()
            .edges_directed(to, Direction::Incoming)
            .map(|edge| (edge.id(), edge.source(), edge.target(), &**edge.weight()))
    }

    pub fn projected_relations(&self) -> impl Iterator<Item = (RelationKey, RelationView)> + '_ {
        let surfaces = self.inner.inner().edge_references().flat_map(|edge| {
            let key = RelationKey::Surface(edge.id());
            surface_rows(edge.source(), edge.target(), edge.weight())
                .into_iter()
                .map(move |row| (key, row))
        });
        let resources = self
            .resource_relations()
            .flat_map(|(key, from, to, payload)| {
                let sources = self.surface_ids_showing_resource(from);
                let targets = self.surface_ids_showing_resource(to);
                let mut rows = Vec::new();
                for source in sources {
                    let Some(source) = self.get_node_key_by_id(source) else {
                        continue;
                    };
                    for target in &targets {
                        let Some(target) = self.get_node_key_by_id(*target) else {
                            continue;
                        };
                        rows.extend(
                            relation_rows(source, target, payload, false)
                                .into_iter()
                                .map(|row| (RelationKey::Resource(key), row)),
                        );
                    }
                }
                rows
            });
        surfaces.chain(resources)
    }

    pub fn projected_assertions(
        &self,
    ) -> impl Iterator<Item = (RelationKey, NodeKey, NodeKey, &super::SemanticStatement)> + '_ {
        let surfaces = self.inner.inner().edge_references().flat_map(|edge| {
            let (key, from, to) = (
                RelationKey::Surface(edge.id()),
                edge.source(),
                edge.target(),
            );
            edge.weight()
                .held_assertions()
                .map(move |record| (key, from, to, record))
        });
        let resources =
            self.resource_relations()
                .flat_map(|(key, from, to, payload)| {
                    let mut rows = Vec::new();
                    for source in self.surface_ids_showing_resource(from) {
                        let Some(source) = self.get_node_key_by_id(source) else {
                            continue;
                        };
                        for target in self.surface_ids_showing_resource(to) {
                            let Some(target) = self.get_node_key_by_id(target) else {
                                continue;
                            };
                            rows.extend(payload.held_assertions().map(|record| {
                                (RelationKey::Resource(key), source, target, record)
                            }));
                        }
                    }
                    rows
                });
        surfaces.chain(resources)
    }

    pub fn outgoing_relations(&self, key: NodeKey) -> impl Iterator<Item = RelationView> + '_ {
        self.inner
            .inner()
            .edges_directed(key, Direction::Outgoing)
            .flat_map(|edge| surface_rows(edge.source(), edge.target(), edge.weight()))
    }

    pub fn incoming_relations(&self, key: NodeKey) -> impl Iterator<Item = RelationView> + '_ {
        self.inner
            .inner()
            .edges_directed(key, Direction::Incoming)
            .flat_map(|edge| surface_rows(edge.source(), edge.target(), edge.weight()))
    }

    pub fn semantic_edges(&self) -> impl Iterator<Item = SemanticEdgeView> + '_ {
        self.inner.inner().edge_references().flat_map(|edge| {
            let from = edge.source();
            let to = edge.target();
            let payload = edge.weight();
            payload
                .held_semantic_statements()
                .filter_map(|statement| {
                    workspace::id(&statement.predicate).map(|predicate| SemanticEdgeView {
                        from,
                        to,
                        predicate,
                        label: statement.label.clone(),
                    })
                })
                .collect::<Vec<_>>()
                .into_iter()
        })
    }

    pub fn arrangement_edges(&self) -> impl Iterator<Item = ArrangementEdgeView> + '_ {
        self.inner.inner().edge_references().flat_map(|e| {
            let from = e.source();
            let to = e.target();
            e.weight()
                .held_predicates(ids::FAMILY_ARRANGEMENT)
                .into_iter()
                .filter_map(workspace::id)
                .map(move |predicate| ArrangementEdgeView {
                    from,
                    to,
                    predicate,
                })
                .collect::<Vec<_>>()
        })
    }

    pub fn containment_edges(&self) -> impl Iterator<Item = ContainmentEdgeView> + '_ {
        self.inner.inner().edge_references().flat_map(|e| {
            let from = e.source();
            let to = e.target();
            e.weight()
                .held_predicates(core::FAMILY_CONTAINMENT)
                .into_iter()
                .filter_map(workspace::id)
                .map(move |predicate| ContainmentEdgeView {
                    from,
                    to,
                    predicate,
                })
                .collect::<Vec<_>>()
        })
    }

    pub fn derive_containment_for(&mut self, key: NodeKey) {
        let Some(node) = self.get_node(key) else {
            return;
        };
        let Ok(parsed) = url::Url::parse(node.url()) else {
            return;
        };
        let Some(parent_url) = containment_parent_url(&parsed) else {
            return;
        };
        let Some((parent_key, _)) = self.get_node_by_url(&parent_url) else {
            return;
        };
        if parent_key == key {
            return;
        }
        let _ = self.assert_relation(
            key,
            parent_key,
            RelationClaim::of(core::REL_CONTAINMENT_URL_PATH),
        );
    }

    pub(crate) fn rebuild_derived_containment_relations(&mut self) {
        let edge_ids: Vec<EdgeKey> = self.inner.inner().edge_indices().collect();
        let mut empty_edges = Vec::new();
        let mut changed = false;
        for edge_id in edge_ids {
            if let Some(payload) = self.get_edge_mut(edge_id) {
                let before = payload.assertions().len();
                payload.assertions.statements.retain(|statement| {
                    !(statement.is_held()
                        && is_derived_containment_record(statement)
                        && matches!(
                            workspace::id(&statement.predicate),
                            Some(core::REL_CONTAINMENT_URL_PATH | core::REL_CONTAINMENT_DOMAIN)
                        ))
                });
                let removed_any = payload.assertions().len() != before;
                if removed_any {
                    payload.assertions.rebuild_compat();
                    changed = true;
                }
                if removed_any && payload.is_empty() {
                    empty_edges.push(edge_id);
                }
            }
        }
        for edge_id in empty_edges {
            let _ = self.inner.disconnect(edge_id);
        }
        if changed {
            self.bump_revision();
        }

        let mut domain_anchor: HashMap<String, (NodeKey, usize, Uuid)> = HashMap::new();
        for (key, node) in self.nodes() {
            let Ok(parsed) = url::Url::parse(node.url()) else {
                continue;
            };
            let depth = parsed.path_segments().map_or(0, |segments| {
                segments.filter(|segment| !segment.is_empty()).count()
            });

            let Some(host) = parsed.host_str() else {
                continue;
            };
            let host = host.to_ascii_lowercase();
            let candidate = (key, depth, node.id);
            domain_anchor
                .entry(host)
                .and_modify(|current| {
                    if candidate.1 < current.1
                        || (candidate.1 == current.1 && candidate.2 < current.2)
                    {
                        *current = candidate;
                    }
                })
                .or_insert(candidate);
        }

        let mut url_parent_edges = Vec::new();
        let mut domain_edges = Vec::new();
        for (key, node) in self.nodes() {
            let Ok(parsed) = url::Url::parse(node.url()) else {
                continue;
            };

            if let Some(parent_url) = containment_parent_url(&parsed)
                && let Some((parent_key, _)) = self.get_node_by_url(&parent_url)
                && parent_key != key
            {
                url_parent_edges.push((key, parent_key));
            }

            if let Some(host) = parsed.host_str() {
                let host = host.to_ascii_lowercase();
                if let Some((anchor_key, _, _)) = domain_anchor.get(&host)
                    && *anchor_key != key
                {
                    domain_edges.push((key, *anchor_key));
                }
            }
        }

        for (from, to) in url_parent_edges {
            let _ = self.assert_surface_relation_as(
                from,
                to,
                RelationClaim::of(core::REL_CONTAINMENT_URL_PATH),
                self.write_author().asserter_iri(),
                None,
            );
        }
        for (from, to) in domain_edges {
            let _ = self.assert_surface_relation_as(
                from,
                to,
                RelationClaim::of(core::REL_CONTAINMENT_DOMAIN),
                self.write_author().asserter_iri(),
                None,
            );
        }
    }

    pub fn has_edge_between(&self, from: NodeKey, to: NodeKey) -> bool {
        self.inner
            .inner()
            .edges_connecting(from, to)
            .any(|edge| edge.weight().has_held_topology())
    }

    pub fn node_count(&self) -> usize {
        self.inner.node_count()
    }

    pub fn edge_count(&self) -> usize {
        self.inner.edge_count()
    }
}

pub(crate) fn is_derived_containment_record(statement: &super::SemanticStatement) -> bool {
    statement.basis.method.as_ref().is_some_and(|method| {
        method.iri == "urn:mere:method:derived-containment"
            && method.version.as_deref() == Some("1")
    })
}

#[cfg(test)]
#[path = "query/derivation_tests.rs"]
mod derivation_tests;

#[cfg(test)]
#[path = "query/row_family_parity_tests.rs"]
mod row_family_parity_tests;

#[path = "query/traversal.rs"]
mod traversal;
